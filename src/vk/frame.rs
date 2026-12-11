use std::ffi::{c_void, CStr};
use std::ptr::{null, null_mut};
use std::time::Instant;

use super::ffi::*;
use super::mem::{Alloc, Kind};
use super::{check, FrameStats, Vk, VkError, FRAMES_IN_FLIGHT};

pub const FORMAT_R8: u32 = 9;
pub const FORMAT_RGBA8: u32 = 37;
pub const FORMAT_RG32F: u32 = 103;
pub const FORMAT_R32F: u32 = 100;
pub const FORMAT_RGBA32F: u32 = 109;
pub const FORMAT_RGB32F: u32 = 106;

pub const DESC_SAMPLER: u32 = 0;
pub const DESC_SAMPLED_IMAGE: u32 = 2;
pub const DESC_UNIFORM_BUFFER: u32 = 6;
pub const STAGE_VERTEX: u32 = 1;
pub const STAGE_FRAGMENT: u32 = 0x10;

const USAGE_VERTEX_INDEX_UNIFORM: u32 = 0x80 | 0x40 | 0x10;

#[derive(Clone, Copy, Debug)]
pub struct Buffer {
    pub handle: Handle,
    pub alloc: Alloc,
    pub size: u64,
}
impl Buffer {
    
    pub fn ptr(&self) -> *mut u8 {
        self.alloc.mapped
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Texture {
    pub image: Handle,
    pub view: Handle,
    pub alloc: Alloc,
    pub width: u32,
    pub height: u32,
}

pub struct PipelineSpec<'a> {
    pub spv: &'a [u8],
    pub vs: &'a CStr,
    pub fs: &'a CStr,
    
    pub stride: u32,
    
    pub attrs: &'a [(u32, u32, u32)],
    pub set_layouts: &'a [Handle],
}

pub struct PipelineData {
    pipeline: Handle,
    layout: Handle,
}

pub type PipelineId = usize;

struct Upload {
    image: Handle,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    offset: u64,
}

#[derive(Default)]
pub struct Deferred {
    uploads: Vec<Upload>,
    arena: Vec<u8>,
    
    slot_staging: [Vec<Buffer>; 2],
    
    graveyard: Vec<(usize, Texture, Vec<Handle>)>,
    set_pool: std::collections::HashMap<Handle, Handle>,
}

pub struct Ring {
    chunks: Vec<Buffer>,
    off: u64,
}

impl Ring {
    pub(super) fn new(vk: &mut Vk, size: u64) -> Result<Ring, String> {
        let b = vk.create_host_buffer_raw(size)?;
        Ok(Ring { chunks: vec![b], off: 0 })
    }
}

pub struct Geo {
    vb: Handle,
    voff: u64,
    ib: Handle,
    ioff: u64,
}

pub struct Pass<'a> {
    f: &'a Fns,
    cmd: Ptr,
    ring: &'a mut Ring,
    vk_alloc: &'a mut super::mem::Allocator,
    device: Ptr,
    pipelines: &'a [PipelineData],
    cur: Option<PipelineId>,
    pub extent: (u32, u32),
    
    pub slot: usize,
    pub draws: u32,
}

impl Pass<'_> {
    pub fn bind_pipeline(&mut self, id: PipelineId) {
        unsafe { (self.f.vkCmdBindPipeline)(self.cmd, 0, self.pipelines[id].pipeline) };
        self.cur = Some(id);
    }

    pub fn bind_set(&mut self, set_index: u32, set: Handle) {
        let id = self.cur.expect("bind_pipeline first");
        unsafe {
            (self.f.vkCmdBindDescriptorSets)(self.cmd, 0, self.pipelines[id].layout, set_index, 1, &set, 0, null());
        }
    }

    pub fn set_scissor(&mut self, x: u32, y: u32, w: u32, h: u32) {
        let (ew, eh) = self.extent;
        let x = x.min(ew.saturating_sub(1));
        let y = y.min(eh.saturating_sub(1));
        let r = Rect2D { x: x as i32, y: y as i32, width: w.max(1).min(ew - x), height: h.max(1).min(eh - y) };
        unsafe { (self.f.vkCmdSetScissor)(self.cmd, 0, 1, &r) };
    }

    fn ring_bytes(&mut self, data: &[u8], align: u64) -> Result<(Handle, u64), String> {
        let n = data.len() as u64;
        let mut off = self.ring.off.div_ceil(align) * align;
        let last = *self.ring.chunks.last().unwrap();
        if off + n > last.size {
            
            let size = (last.size * 2).max(n.next_power_of_two());
            let req = unsafe { make_buffer(self.f, self.device, self.vk_alloc, size, USAGE_VERTEX_INDEX_UNIFORM, Kind::HostVisible)? };
            self.ring.chunks.push(req);
            off = 0;
        }
        let cur = *self.ring.chunks.last().unwrap();
        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), cur.ptr().add(off as usize), data.len()) };
        self.ring.off = off + n;
        Ok((cur.handle, off))
    }

    pub fn draw_indexed(&mut self, vertices: &[u8], indices: &[u16]) -> Result<(), String> {
        if indices.is_empty() {
            return Ok(());
        }
        let g = self.upload(vertices, indices)?;
        self.draw_geo(&g, 0, indices.len() as u32, 0);
        Ok(())
    }

    pub fn upload(&mut self, vertices: &[u8], indices: &[u16]) -> Result<Geo, String> {
        let idx_bytes = unsafe { std::slice::from_raw_parts(indices.as_ptr() as *const u8, indices.len() * 2) };
        let (vb, voff) = self.ring_bytes(vertices, 16)?;
        let (ib, ioff) = self.ring_bytes(idx_bytes, 16)?;
        Ok(Geo { vb, voff, ib, ioff })
    }

    pub fn draw_geo(&mut self, g: &Geo, first_index: u32, index_count: u32, vertex_offset: u32) {
        if index_count == 0 {
            return;
        }
        unsafe {
            (self.f.vkCmdBindVertexBuffers)(self.cmd, 0, 1, &g.vb, &g.voff);
            (self.f.vkCmdBindIndexBuffer)(self.cmd, g.ib, g.ioff, 0);
            (self.f.vkCmdDrawIndexed)(self.cmd, index_count, 1, first_index, vertex_offset as i32, 0);
        }
        self.draws += 1;
    }

    pub fn draw(&mut self, vertex_count: u32) {
        unsafe { (self.f.vkCmdDraw)(self.cmd, vertex_count, 1, 0, 0) };
        self.draws += 1;
    }
}

unsafe fn make_buffer(
    f: &Fns,
    device: Ptr,
    alloc: &mut super::mem::Allocator,
    size: u64,
    usage: u32,
    kind: Kind,
) -> Result<Buffer, String> { unsafe {
    let ci = BufferCreateInfo {
        sType: 12,
        pNext: null(),
        flags: 0,
        size,
        usage,
        sharingMode: 0,
        queueFamilyIndexCount: 0,
        pQueueFamilyIndices: null(),
    };
    let mut h: Handle = 0;
    check((f.vkCreateBuffer)(device, &ci, null(), &mut h), "vkCreateBuffer")?;
    let mut req = MemoryRequirements::default();
    (f.vkGetBufferMemoryRequirements)(device, h, &mut req);
    let a = match alloc.alloc(f, device, kind, false, req) {
        Ok(a) => a,
        Err(e) => {
            (f.vkDestroyBuffer)(device, h, null());
            return Err(e);
        }
    };
    check((f.vkBindBufferMemory)(device, h, a.memory, a.offset), "vkBindBufferMemory")?;
    Ok(Buffer { handle: h, alloc: a, size })
}}

unsafe fn free_buffer(f: &Fns, device: Ptr, alloc: &mut super::mem::Allocator, b: Buffer) { unsafe {
    (f.vkDestroyBuffer)(device, b.handle, null());
    alloc.free(f, device, b.alloc);
}}

impl Vk {
    fn create_host_buffer_raw(&mut self, size: u64) -> Result<Buffer, String> {
        unsafe { make_buffer(&self.f, self.device, &mut self.alloc, size, USAGE_VERTEX_INDEX_UNIFORM, Kind::HostVisible) }
    }

    pub fn create_host_buffer(&mut self, size: u64) -> Result<Buffer, String> {
        let b = self.create_host_buffer_raw(size)?;
        self.buffers.push(b);
        Ok(b)
    }

    pub fn memory_stats(&self) -> (usize, u64, u64) {
        self.alloc.stats()
    }

    pub fn create_pipeline(&mut self, spec: &PipelineSpec) -> Result<PipelineId, String> {
        unsafe {
            let f = &self.f;
            let d = self.device;
            if !spec.spv.len().is_multiple_of(4) {
                return Err("SPIR-V length is not a multiple of 4".into());
            }
            let words: Vec<u32> =
                spec.spv.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            let smci = ShaderModuleCreateInfo {
                sType: 16,
                pNext: null(),
                flags: 0,
                codeSize: spec.spv.len(),
                pCode: words.as_ptr(),
            };
            let mut module: Handle = 0;
            check((f.vkCreateShaderModule)(d, &smci, null(), &mut module), "shader module")?;
            let plci = PipelineLayoutCreateInfo {
                sType: 30,
                pNext: null(),
                flags: 0,
                setLayoutCount: spec.set_layouts.len() as u32,
                pSetLayouts: spec.set_layouts.as_ptr(),
                pushConstantRangeCount: 0,
                pPushConstantRanges: null(),
            };
            let mut layout: Handle = 0;
            check((f.vkCreatePipelineLayout)(d, &plci, null(), &mut layout), "pipeline layout")?;

            let stages = [
                PipelineShaderStageCreateInfo {
                    sType: 18, pNext: null(), flags: 0, stage: STAGE_VERTEX, module,
                    pName: spec.vs.as_ptr(), pSpecializationInfo: null(),
                },
                PipelineShaderStageCreateInfo {
                    sType: 18, pNext: null(), flags: 0, stage: STAGE_FRAGMENT, module,
                    pName: spec.fs.as_ptr(), pSpecializationInfo: null(),
                },
            ];
            let binding = VertexInputBindingDescription { binding: 0, stride: spec.stride, inputRate: 0 };
            let attrs: Vec<VertexInputAttributeDescription> = spec
                .attrs
                .iter()
                .map(|&(location, format, offset)| VertexInputAttributeDescription { location, binding: 0, format, offset })
                .collect();
            let has_vb = spec.stride != 0;
            let vin = PipelineVertexInputStateCreateInfo {
                sType: 19, pNext: null(), flags: 0,
                vertexBindingDescriptionCount: has_vb as u32,
                pVertexBindingDescriptions: &binding as *const _ as *const c_void,
                vertexAttributeDescriptionCount: attrs.len() as u32,
                pVertexAttributeDescriptions: attrs.as_ptr() as *const c_void,
            };
            let ia = PipelineInputAssemblyStateCreateInfo { sType: 20, pNext: null(), flags: 0, topology: 3, primitiveRestartEnable: 0 };
            let vp = PipelineViewportStateCreateInfo {
                sType: 22, pNext: null(), flags: 0, viewportCount: 1, pViewports: null(), scissorCount: 1, pScissors: null(),
            };
            let rs = PipelineRasterizationStateCreateInfo {
                sType: 23, pNext: null(), flags: 0, depthClampEnable: 0, rasterizerDiscardEnable: 0,
                polygonMode: 0, cullMode: 0, frontFace: 0, depthBiasEnable: 0,
                depthBiasConstantFactor: 0.0, depthBiasClamp: 0.0, depthBiasSlopeFactor: 0.0, lineWidth: 1.0,
            };
            let ms = PipelineMultisampleStateCreateInfo {
                sType: 24, pNext: null(), flags: 0, rasterizationSamples: 1, sampleShadingEnable: 0,
                minSampleShading: 0.0, pSampleMask: null(), alphaToCoverageEnable: 0, alphaToOneEnable: 0,
            };
            
            let blend_on = if std::env::var_os("SIGHA_VK_NOBLEND").is_some() { 0 } else { 1 };
            let cba = PipelineColorBlendAttachmentState {
                blendEnable: blend_on, srcColorBlendFactor: 1, dstColorBlendFactor: 7, colorBlendOp: 0,
                srcAlphaBlendFactor: 1, dstAlphaBlendFactor: 7, alphaBlendOp: 0, colorWriteMask: 0xf,
            };
            let cb = PipelineColorBlendStateCreateInfo {
                sType: 26, pNext: null(), flags: 0, logicOpEnable: 0, logicOp: 0,
                attachmentCount: 1, pAttachments: &cba, blendConstants: [0.0; 4],
            };
            let dyn_states = [0u32, 1u32];
            let dy = PipelineDynamicStateCreateInfo {
                sType: 27, pNext: null(), flags: 0, dynamicStateCount: 2, pDynamicStates: dyn_states.as_ptr(),
            };
            let gpci = GraphicsPipelineCreateInfo {
                sType: 28, pNext: null(), flags: 0, stageCount: 2, pStages: stages.as_ptr(),
                pVertexInputState: &vin, pInputAssemblyState: &ia, pTessellationState: null(),
                pViewportState: &vp, pRasterizationState: &rs, pMultisampleState: &ms,
                pDepthStencilState: null(), pColorBlendState: &cb, pDynamicState: &dy,
                layout, renderPass: self.render_pass, subpass: 0, basePipelineHandle: 0, basePipelineIndex: -1,
            };
            let mut pipeline: Handle = 0;
            let r = (f.vkCreateGraphicsPipelines)(d, 0, 1, &gpci, null(), &mut pipeline);
            (f.vkDestroyShaderModule)(d, module, null());
            check(r, "graphics pipeline")?;
            self.pipelines.push(PipelineData { pipeline, layout });
            Ok(self.pipelines.len() - 1)
        }
    }

    pub fn create_set_layout(&mut self, bindings: &[(u32, u32, u32)]) -> Result<Handle, String> {
        unsafe {
            let b: Vec<DescriptorSetLayoutBinding> = bindings
                .iter()
                .map(|&(binding, ty, stages)| DescriptorSetLayoutBinding {
                    binding, descriptorType: ty, descriptorCount: 1, stageFlags: stages, pImmutableSamplers: null(),
                })
                .collect();
            let ci = DescriptorSetLayoutCreateInfo { sType: 32, pNext: null(), flags: 0, bindingCount: b.len() as u32, pBindings: b.as_ptr() };
            let mut h: Handle = 0;
            check((self.f.vkCreateDescriptorSetLayout)(self.device, &ci, null(), &mut h), "set layout")?;
            self.set_layouts.push(h);
            Ok(h)
        }
    }

    pub fn create_set(&mut self, layout: Handle) -> Result<Handle, String> {
        // A test can make this allocation fail at a call of its choosing. The
        // seam exists only when the library is built for tests, and it returns
        // the same error the driver's own failure returns, so the caller takes
        // one path whether the failure is real or injected.
        #[cfg(test)]
        if fail::set_should_fail() {
            return Err("descriptor set allocation failed".into());
        }
        unsafe {
            for attempt in 0..2 {
                if self.desc_pools.is_empty() || attempt == 1 {
                    let sizes = [
                        DescriptorPoolSize { ty: DESC_SAMPLER, descriptorCount: 64 },
                        DescriptorPoolSize { ty: DESC_SAMPLED_IMAGE, descriptorCount: 64 },
                        DescriptorPoolSize { ty: DESC_UNIFORM_BUFFER, descriptorCount: 64 },
                    ];
                    let ci = DescriptorPoolCreateInfo { sType: 33, pNext: null(), flags: 1,  maxSets: 64, poolSizeCount: 3, pPoolSizes: sizes.as_ptr() };
                    let mut p: Handle = 0;
                    check((self.f.vkCreateDescriptorPool)(self.device, &ci, null(), &mut p), "descriptor pool")?;
                    self.desc_pools.push(p);
                }
                let ai = DescriptorSetAllocateInfo {
                    sType: 34, pNext: null(), descriptorPool: *self.desc_pools.last().unwrap(), descriptorSetCount: 1, pSetLayouts: &layout,
                };
                let mut set: Handle = 0;
                let r = (self.f.vkAllocateDescriptorSets)(self.device, &ai, &mut set);
                if r == SUCCESS {
                    self.def.set_pool.insert(set, ai.descriptorPool);
                    return Ok(set);
                }
            }
            Err("descriptor set allocation failed".into())
        }
    }

    pub fn create_sampler_linear(&mut self) -> Result<Handle, String> {
        unsafe {
            
            let filt = if std::env::var_os("SIGHA_VK_NEAREST").is_some() { 0 } else { 1 };
            let ci = SamplerCreateInfo {
                sType: 31, pNext: null(), flags: 0, magFilter: filt, minFilter: filt, mipmapMode: 0,
                addressModeU: 2, addressModeV: 2, addressModeW: 2, mipLodBias: 0.0, anisotropyEnable: 0,
                maxAnisotropy: 1.0, compareEnable: 0, compareOp: 0, minLod: 0.0, maxLod: 0.0,
                borderColor: 0, unnormalizedCoordinates: 0,
            };
            let mut h: Handle = 0;
            check((self.f.vkCreateSampler)(self.device, &ci, null(), &mut h), "sampler")?;
            self.samplers.push(h);
            Ok(h)
        }
    }

    pub fn write_uniform(&self, set: Handle, binding: u32, buf: &Buffer, range: u64) {
        unsafe {
            let info = DescriptorBufferInfo { buffer: buf.handle, offset: 0, range };
            let w = WriteDescriptorSet {
                sType: 35, pNext: null(), dstSet: set, dstBinding: binding, dstArrayElement: 0, descriptorCount: 1,
                descriptorType: DESC_UNIFORM_BUFFER, pImageInfo: null(), pBufferInfo: &info, pTexelBufferView: null(),
            };
            (self.f.vkUpdateDescriptorSets)(self.device, 1, &w, 0, null());
        }
    }

    pub fn write_texture(&self, set: Handle, binding: u32, tex: &Texture) {
        unsafe {
            let info = DescriptorImageInfo { sampler: 0, imageView: tex.view, imageLayout: 5 };
            let w = WriteDescriptorSet {
                sType: 35, pNext: null(), dstSet: set, dstBinding: binding, dstArrayElement: 0, descriptorCount: 1,
                descriptorType: DESC_SAMPLED_IMAGE, pImageInfo: &info, pBufferInfo: null(), pTexelBufferView: null(),
            };
            (self.f.vkUpdateDescriptorSets)(self.device, 1, &w, 0, null());
        }
    }

    pub fn write_sampler(&self, set: Handle, binding: u32, sampler: Handle) {
        unsafe {
            let info = DescriptorImageInfo { sampler, imageView: 0, imageLayout: 0 };
            let w = WriteDescriptorSet {
                sType: 35, pNext: null(), dstSet: set, dstBinding: binding, dstArrayElement: 0, descriptorCount: 1,
                descriptorType: DESC_SAMPLER, pImageInfo: &info, pBufferInfo: null(), pTexelBufferView: null(),
            };
            (self.f.vkUpdateDescriptorSets)(self.device, 1, &w, 0, null());
        }
    }

    pub fn create_texture(&mut self, w: u32, h: u32, format: u32, bpp: u32, data: &[u8]) -> Result<Texture, String> {
        unsafe {
            if data.len() as u64 != w as u64 * h as u64 * bpp as u64 {
                return Err(format!("texture data is {} bytes, expected {}", data.len(), w * h * bpp));
            }
            let f = &*(&self.f as *const Fns);
            let d = self.device;
            let staging = make_buffer(f, d, &mut self.alloc, data.len() as u64, 1, Kind::Staging)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), staging.ptr(), data.len());

            let ici = ImageCreateInfo {
                sType: 14, pNext: null(), flags: 0, imageType: 1, format, extent: [w, h, 1], mipLevels: 1,
                arrayLayers: 1, samples: 1, tiling: 0, usage: 2 | 4, sharingMode: 0, queueFamilyIndexCount: 0,
                pQueueFamilyIndices: null(), initialLayout: 0,
            };
            let mut image: Handle = 0;
            check((f.vkCreateImage)(d, &ici, null(), &mut image), "vkCreateImage")?;
            let mut req = MemoryRequirements::default();
            (f.vkGetImageMemoryRequirements)(d, image, &mut req);
            // A test can make this allocation fail. It is the first thing that
            // can fail after the staging buffer exists, and the one that fails
            // for real when the device is short of memory.
            #[cfg(test)]
            if fail::image_memory_should_fail() {
                return Err("image memory allocation failed".into());
            }
            let alloc = self.alloc.alloc(f, d, Kind::DeviceLocal, true, req)?;
            check((f.vkBindImageMemory)(d, image, alloc.memory, alloc.offset), "vkBindImageMemory")?;

            let ivci = ImageViewCreateInfo {
                sType: 15, pNext: null(), flags: 0, image, viewType: 1, format, components: [0; 4],
                subresourceRange: ImageSubresourceRange { aspectMask: 1, baseMipLevel: 0, levelCount: 1, baseArrayLayer: 0, layerCount: 1 },
            };
            let mut view: Handle = 0;
            check((f.vkCreateImageView)(d, &ivci, null(), &mut view), "texture view")?;

            let cai = CommandBufferAllocateInfo { sType: 40, pNext: null(), commandPool: self.pool, level: 0, commandBufferCount: 1 };
            let mut cmd: Ptr = null_mut();
            check((f.vkAllocateCommandBuffers)(d, &cai, &mut cmd), "upload cmd")?;
            let bi = CommandBufferBeginInfo { sType: 42, pNext: null(), flags: 1, pInheritanceInfo: null() };
            check((f.vkBeginCommandBuffer)(cmd, &bi), "upload begin")?;
            let range = ImageSubresourceRange { aspectMask: 1, baseMipLevel: 0, levelCount: 1, baseArrayLayer: 0, layerCount: 1 };
            let to_dst = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0, dstAccessMask: 0x1000, oldLayout: 0, newLayout: 7,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image,
                subresourceRange: ImageSubresourceRange { ..range },
            };
            (f.vkCmdPipelineBarrier)(cmd, 0x1, 0x1000, 0, 0, null(), 0, null(), 1, &to_dst);
            let copy = BufferImageCopy {
                bufferOffset: 0, bufferRowLength: 0, bufferImageHeight: 0, aspectMask: 1, mipLevel: 0,
                baseArrayLayer: 0, layerCount: 1, imageOffset: [0; 3], imageExtent: [w, h, 1],
            };
            (f.vkCmdCopyBufferToImage)(cmd, staging.handle, image, 7, 1, &copy);
            let to_read = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0x1000, dstAccessMask: 0x20, oldLayout: 7, newLayout: 5,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image, subresourceRange: range,
            };
            (f.vkCmdPipelineBarrier)(cmd, 0x1000, 0x80, 0, 0, null(), 0, null(), 1, &to_read);
            check((f.vkEndCommandBuffer)(cmd), "upload end")?;
            let si = SubmitInfo {
                sType: 4, pNext: null(), waitSemaphoreCount: 0, pWaitSemaphores: null(), pWaitDstStageMask: null(),
                commandBufferCount: 1, pCommandBuffers: &cmd, signalSemaphoreCount: 0, pSignalSemaphores: null(),
            };
            check((f.vkQueueSubmit)(self.queue, 1, &si, 0), "upload submit")?;
            check((f.vkQueueWaitIdle)(self.queue), "upload wait")?;
            (f.vkFreeCommandBuffers)(d, self.pool, 1, &cmd);
            free_buffer(f, d, &mut self.alloc, staging);

            let t = Texture { image, view, alloc, width: w, height: h };
            self.textures.push(t);
            Ok(t)
        }
    }

    pub fn queue_texture_update(&mut self, tex: &Texture, x: u32, y: u32, w: u32, h: u32, bpp: u32, data: &[u8]) -> Result<(), String> {
        if data.len() as u64 != w as u64 * h as u64 * bpp as u64 {
            return Err(format!("update data is {} bytes, expected {}", data.len(), w * h * bpp));
        }
        if x + w > tex.width || y + h > tex.height {
            return Err("texture update outside the texture".into());
        }
        let pad = (4 - self.def.arena.len() % 4) % 4; 
        self.def.arena.extend(std::iter::repeat_n(0u8, pad));
        let offset = self.def.arena.len() as u64;
        self.def.arena.extend_from_slice(data);
        self.def.uploads.push(Upload { image: tex.image, x, y, w, h, offset });
        Ok(())
    }

    pub fn retire_texture(&mut self, tex: Texture, sets: &[Handle]) {
        if let Some(i) = self.textures.iter().position(|t| t.image == tex.image) {
            self.textures.swap_remove(i);
        }
        self.def.graveyard.push((self.frame_no, tex, sets.to_vec()));
    }

    unsafe fn reap_graveyard(&mut self) { unsafe {
        let f = &*(&self.f as *const Fns);
        let d = self.device;
        let now = self.frame_no;
        let mut keep = Vec::new();
        for (at, t, sets) in std::mem::take(&mut self.def.graveyard) {
            if now >= at + FRAMES_IN_FLIGHT {
                for s in sets {
                    if let Some(pool) = self.def.set_pool.remove(&s) {
                        (f.vkFreeDescriptorSets)(d, pool, 1, &s);
                    }
                }
                (f.vkDestroyImageView)(d, t.view, null());
                (f.vkDestroyImage)(d, t.image, null());
                self.alloc.free(f, d, t.alloc);
            } else {
                keep.push((at, t, sets));
            }
        }
        self.def.graveyard = keep;
    }}

    unsafe fn record_uploads(&mut self, cmd: Ptr, slot: usize) -> Result<(), String> { unsafe {
        if self.def.uploads.is_empty() {
            return Ok(());
        }
        let f = &*(&self.f as *const Fns);
        let arena = std::mem::take(&mut self.def.arena);
        let uploads = std::mem::take(&mut self.def.uploads);
        let staging = make_buffer(f, self.device, &mut self.alloc, arena.len() as u64, 1, Kind::Staging)?;
        std::ptr::copy_nonoverlapping(arena.as_ptr(), staging.ptr(), arena.len());
        let range = || ImageSubresourceRange { aspectMask: 1, baseMipLevel: 0, levelCount: 1, baseArrayLayer: 0, layerCount: 1 };
        for u in &uploads {
            let to_dst = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0x20, dstAccessMask: 0x1000, oldLayout: 5, newLayout: 7,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image: u.image, subresourceRange: range(),
            };
            (f.vkCmdPipelineBarrier)(cmd, 0x80, 0x1000, 0, 0, null(), 0, null(), 1, &to_dst);
            let copy = BufferImageCopy {
                bufferOffset: u.offset, bufferRowLength: 0, bufferImageHeight: 0, aspectMask: 1, mipLevel: 0,
                baseArrayLayer: 0, layerCount: 1, imageOffset: [u.x as i32, u.y as i32, 0], imageExtent: [u.w, u.h, 1],
            };
            (f.vkCmdCopyBufferToImage)(cmd, staging.handle, u.image, 7, 1, &copy);
            let to_read = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0x1000, dstAccessMask: 0x20, oldLayout: 7, newLayout: 5,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image: u.image, subresourceRange: range(),
            };
            (f.vkCmdPipelineBarrier)(cmd, 0x1000, 0x80, 0, 0, null(), 0, null(), 1, &to_read);
        }
        self.def.slot_staging[slot].push(staging);
        Ok(())
    }}

    pub(super) unsafe fn teardown_resources(&mut self) { unsafe {
        let f = &*(&self.f as *const Fns);
        let d = self.device;
        for r in self.rings.drain(..) {
            for b in r.chunks {
                free_buffer(f, d, &mut self.alloc, b);
            }
        }
        for b in self.buffers.drain(..) {
            free_buffer(f, d, &mut self.alloc, b);
        }
        for (_, t, _) in std::mem::take(&mut self.def.graveyard) {
            (f.vkDestroyImageView)(d, t.view, null());
            (f.vkDestroyImage)(d, t.image, null());
            self.alloc.free(f, d, t.alloc);
        }
        for sl in 0..2 {
            for b in std::mem::take(&mut self.def.slot_staging[sl]) {
                free_buffer(f, d, &mut self.alloc, b);
            }
        }
        for t in self.textures.drain(..) {
            (f.vkDestroyImageView)(d, t.view, null());
            (f.vkDestroyImage)(d, t.image, null());
            self.alloc.free(f, d, t.alloc);
        }
        for s in self.samplers.drain(..) {
            (f.vkDestroySampler)(d, s, null());
        }
        for p in self.desc_pools.drain(..) {
            (f.vkDestroyDescriptorPool)(d, p, null());
        }
        for l in self.set_layouts.drain(..) {
            (f.vkDestroyDescriptorSetLayout)(d, l, null());
        }
        for p in self.pipelines.drain(..) {
            (f.vkDestroyPipeline)(d, p.pipeline, null());
            (f.vkDestroyPipelineLayout)(d, p.layout, null());
        }
    }}

    pub fn render_shot<F>(&mut self, clear: [f32; 4], record: F) -> Result<Vec<u8>, String>
    where
        F: FnOnce(&mut Pass) -> Result<(), String>,
    {
        unsafe {
            let (w, h) = (self.extent.width, self.extent.height);
            let f = &*(&self.f as *const Fns);
            let d = self.device;
            check((f.vkDeviceWaitIdle)(d), "shot wait idle")?;

            let ici = ImageCreateInfo {
                sType: 14, pNext: null(), flags: 0, imageType: 1, format: self.format, extent: [w, h, 1],
                mipLevels: 1, arrayLayers: 1, samples: 1, tiling: 0, usage: 0x10 | 0x1, 
                sharingMode: 0, queueFamilyIndexCount: 0, pQueueFamilyIndices: null(), initialLayout: 0,
            };
            let mut image: Handle = 0;
            check((f.vkCreateImage)(d, &ici, null(), &mut image), "shot image")?;
            let mut req = MemoryRequirements::default();
            (f.vkGetImageMemoryRequirements)(d, image, &mut req);
            let alloc = self.alloc.alloc(f, d, Kind::DeviceLocal, true, req)?;
            check((f.vkBindImageMemory)(d, image, alloc.memory, alloc.offset), "shot bind")?;
            let ivci = ImageViewCreateInfo {
                sType: 15, pNext: null(), flags: 0, image, viewType: 1, format: self.format, components: [0; 4],
                subresourceRange: ImageSubresourceRange { aspectMask: 1, baseMipLevel: 0, levelCount: 1, baseArrayLayer: 0, layerCount: 1 },
            };
            let mut view: Handle = 0;
            check((f.vkCreateImageView)(d, &ivci, null(), &mut view), "shot view")?;
            let fbci = FramebufferCreateInfo {
                sType: 37, pNext: null(), flags: 0, renderPass: self.render_pass,
                attachmentCount: 1, pAttachments: &view, width: w, height: h, layers: 1,
            };
            let mut fb: Handle = 0;
            check((f.vkCreateFramebuffer)(d, &fbci, null(), &mut fb), "shot framebuffer")?;
            let bytes = (w as u64) * (h as u64) * 4;
            let buf = make_buffer(f, d, &mut self.alloc, bytes, 0x2, Kind::HostVisible)?; 

            let cai = CommandBufferAllocateInfo { sType: 40, pNext: null(), commandPool: self.pool, level: 0, commandBufferCount: 1 };
            let mut cmd: Ptr = null_mut();
            check((f.vkAllocateCommandBuffers)(d, &cai, &mut cmd), "shot cmd")?;
            let bi = CommandBufferBeginInfo { sType: 42, pNext: null(), flags: 1, pInheritanceInfo: null() };
            check((f.vkBeginCommandBuffer)(cmd, &bi), "shot begin")?;
            // The glyphs and pictures uploaded since the last frame are queued in
            // the deferred list, and a shot that does not record them draws the
            // atlas as it was created: every glyph missing, which reads as a
            // rasterisation difference rather than the upload it is.
            if let Err(e) = self.record_uploads(cmd, 0) {
                (f.vkEndCommandBuffer)(cmd);
                (f.vkFreeCommandBuffers)(d, self.pool, 1, &cmd);
                (f.vkDestroyFramebuffer)(d, fb, null());
                (f.vkDestroyImageView)(d, view, null());
                (f.vkDestroyImage)(d, image, null());
                self.alloc.free(f, d, alloc);
                free_buffer(f, d, &mut self.alloc, buf);
                return Err(e);
            }
            let rpbi = RenderPassBeginInfo {
                sType: 43, pNext: null(), renderPass: self.render_pass, framebuffer: fb,
                renderArea: Rect2D { x: 0, y: 0, width: w, height: h }, clearValueCount: 1, pClearValues: &clear,
            };
            (f.vkCmdBeginRenderPass)(cmd, &rpbi, 0);
            let vp = Viewport { x: 0.0, y: 0.0, width: w as f32, height: h as f32, minDepth: 0.0, maxDepth: 1.0 };
            let sc = Rect2D { x: 0, y: 0, width: w, height: h };
            (f.vkCmdSetViewport)(cmd, 0, 1, &vp);
            (f.vkCmdSetScissor)(cmd, 0, 1, &sc);
            
            self.rings[0].off = 0;
            let rec = {
                let mut pass = Pass {
                    f, cmd, ring: &mut self.rings[0], vk_alloc: &mut self.alloc, device: d,
                    pipelines: &self.pipelines, cur: None, extent: (w, h), slot: 0, draws: 0,
                };
                record(&mut pass)
            };
            (f.vkCmdEndRenderPass)(cmd);
            if let Err(e) = rec {
                (f.vkEndCommandBuffer)(cmd);
                (f.vkFreeCommandBuffers)(d, self.pool, 1, &cmd);
                (f.vkDestroyFramebuffer)(d, fb, null());
                (f.vkDestroyImageView)(d, view, null());
                (f.vkDestroyImage)(d, image, null());
                self.alloc.free(f, d, alloc);
                free_buffer(f, d, &mut self.alloc, buf);
                return Err(e);
            }
            
            let range = ImageSubresourceRange { aspectMask: 1, baseMipLevel: 0, levelCount: 1, baseArrayLayer: 0, layerCount: 1 };
            let to_src = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0x100, dstAccessMask: 0x800, 
                oldLayout: 1000001002, newLayout: 6, srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0,
                image, subresourceRange: range,
            };
            (f.vkCmdPipelineBarrier)(cmd, 0x400, 0x1000, 0, 0, null(), 0, null(), 1, &to_src);
            let copy = BufferImageCopy {
                bufferOffset: 0, bufferRowLength: 0, bufferImageHeight: 0, aspectMask: 1, mipLevel: 0,
                baseArrayLayer: 0, layerCount: 1, imageOffset: [0; 3], imageExtent: [w, h, 1],
            };
            (f.vkCmdCopyImageToBuffer)(cmd, image, 6, buf.handle, 1, &copy);
            check((f.vkEndCommandBuffer)(cmd), "shot end")?;
            let si = SubmitInfo {
                sType: 4, pNext: null(), waitSemaphoreCount: 0, pWaitSemaphores: null(), pWaitDstStageMask: null(),
                commandBufferCount: 1, pCommandBuffers: &cmd, signalSemaphoreCount: 0, pSignalSemaphores: null(),
            };
            check((f.vkQueueSubmit)(self.queue, 1, &si, 0), "shot submit")?;
            check((f.vkQueueWaitIdle)(self.queue), "shot wait")?;
            for b in std::mem::take(&mut self.def.slot_staging[0]) {
                free_buffer(f, d, &mut self.alloc, b);
            }
            self.reap_graveyard();

            let src = std::slice::from_raw_parts(buf.ptr(), bytes as usize);
            let bgra = matches!(self.format, 44 | 50); 
            let mut out = vec![0u8; bytes as usize];
            if bgra {
                for px in 0..(w * h) as usize {
                    out[px * 4] = src[px * 4 + 2];
                    out[px * 4 + 1] = src[px * 4 + 1];
                    out[px * 4 + 2] = src[px * 4];
                    out[px * 4 + 3] = src[px * 4 + 3];
                }
            } else {
                out.copy_from_slice(src);
            }

            (f.vkFreeCommandBuffers)(d, self.pool, 1, &cmd);
            (f.vkDestroyFramebuffer)(d, fb, null());
            (f.vkDestroyImageView)(d, view, null());
            (f.vkDestroyImage)(d, image, null());
            self.alloc.free(f, d, alloc);
            free_buffer(f, d, &mut self.alloc, buf);
            Ok(out)
        }
    }

    pub fn render_triangle(&mut self, clear: [f32; 4]) -> Result<FrameStats, VkError> {
        self.frame(clear, |p| {
            p.bind_pipeline(0);
            p.draw(3);
            Ok(())
        })
    }

    pub fn frame<F>(&mut self, clear: [f32; 4], record: F) -> Result<FrameStats, VkError>
    where
        F: FnOnce(&mut Pass) -> Result<(), String>,
    {
        unsafe { self.frame_inner(clear, record) }
    }

    unsafe fn frame_inner<F>(&mut self, clear: [f32; 4], record: F) -> Result<FrameStats, VkError>
    where
        F: FnOnce(&mut Pass) -> Result<(), String>,
    { unsafe {
        let fail = |s: String| VkError::Fail(s);
        let mut st = FrameStats::default();
        if self.dirty || self.swapchain == 0 {
            self.build_swapchain().map_err(fail)?;
            if self.swapchain == 0 || self.dirty {
                return Err(VkError::Skip);
            }
        }
        let slot = self.frame_no % FRAMES_IN_FLIGHT;
        let (fence, acquire_sem, cmd) = {
            let fr = &self.frames[slot];
            (fr.fence, fr.acquire_sem, fr.cmd)
        };

        let t = Instant::now();
        check((self.f.vkWaitForFences)(self.device, 1, &fence, 1, u64::MAX), "wait fence").map_err(fail)?;
        st.fence_ms = t.elapsed().as_secs_f32() * 1000.0;

        {
            let f = &*(&self.f as *const Fns);
            let ring = &mut self.rings[slot];
            if ring.chunks.len() > 1 {
                let total: u64 = ring.chunks.iter().map(|c| c.size).sum();
                for c in ring.chunks.drain(..) {
                    free_buffer(f, self.device, &mut self.alloc, c);
                }
                let b = make_buffer(f, self.device, &mut self.alloc, total, USAGE_VERTEX_INDEX_UNIFORM, Kind::HostVisible)
                    .map_err(VkError::Fail)?;
                ring.chunks.push(b);
            }
            ring.off = 0;
        }
        for b in std::mem::take(&mut self.def.slot_staging[slot]) {
            free_buffer(&*(&self.f as *const Fns), self.device, &mut self.alloc, b);
        }
        self.reap_graveyard();

        let t = Instant::now();
        let mut idx = 0u32;
        let r = (self.f.vkAcquireNextImageKHR)(self.device, self.swapchain, u64::MAX, acquire_sem, 0, &mut idx);
        st.acquire_ms = t.elapsed().as_secs_f32() * 1000.0;
        match r {
            SUCCESS | SUBOPTIMAL => {}
            ERROR_OUT_OF_DATE => {
                self.dirty = true;
                return Err(VkError::Skip);
            }
            other => return Err(fail(format!("acquire: VkResult {other}"))),
        }
        check((self.f.vkResetFences)(self.device, 1, &fence), "reset fence").map_err(fail)?;

        let t = Instant::now();
        let f = &*(&self.f as *const Fns); 
        check((f.vkResetCommandBuffer)(cmd, 0), "reset cmd").map_err(fail)?;
        let bi = CommandBufferBeginInfo { sType: 42, pNext: null(), flags: 1, pInheritanceInfo: null() };
        check((f.vkBeginCommandBuffer)(cmd, &bi), "begin cmd").map_err(fail)?;
        if let Err(e) = self.record_uploads(cmd, slot) {
            
            let f = &self.f;
            (f.vkEndCommandBuffer)(cmd);
            let si = SubmitInfo {
                sType: 4, pNext: null(), waitSemaphoreCount: 0, pWaitSemaphores: null(), pWaitDstStageMask: null(),
                commandBufferCount: 0, pCommandBuffers: null(), signalSemaphoreCount: 0, pSignalSemaphores: null(),
            };
            (f.vkQueueSubmit)(self.queue, 1, &si, fence);
            return Err(VkError::Fail(e));
        }
        let f = &self.f;
        
        let scroll = self.pending_scroll.take();
        let front_ok = self.front != 0 && self.front_ready;
        let iidx = idx as usize;
        let initialized = self.images[iidx].initialized;
        let img = &self.images[iidx];
        let mut load = false;
        if front_ok {
            
            let layers = ImageSubresourceLayers { aspectMask: 1, mipLevel: 0, baseArrayLayer: 0, layerCount: 1 };
            let region = match scroll {
                Some(((x0, y0, x1, y1), dy)) if initialized => {
                    let d = dy.unsigned_abs();
                    if dy > 0 {
                        ImageCopy { srcSubresource: layers, srcOffset: [x0 as i32, y0 as i32, 0], dstSubresource: layers, dstOffset: [x0 as i32, (y0 + d) as i32, 0], extent: [x1 - x0, y1 - y0 - d, 1] }
                    } else {
                        ImageCopy { srcSubresource: layers, srcOffset: [x0 as i32, (y0 + d) as i32, 0], dstSubresource: layers, dstOffset: [x0 as i32, y0 as i32, 0], extent: [x1 - x0, y1 - y0 - d, 1] }
                    }
                }
                _ => ImageCopy { srcSubresource: layers, srcOffset: [0; 3], dstSubresource: layers, dstOffset: [0; 3], extent: [self.extent.width, self.extent.height, 1] },
            };
            let range = ImageSubresourceRange { aspectMask: 1, baseMipLevel: 0, levelCount: 1, baseArrayLayer: 0, layerCount: 1 };
            let to_dst = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0, dstAccessMask: 0x1000,
                oldLayout: if initialized { 1000001002 } else { 0 }, newLayout: 7,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image: img.image, subresourceRange: ImageSubresourceRange { ..range },
            };
            let to_src = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0, dstAccessMask: 0x800, oldLayout: 7, newLayout: 6,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image: self.front, subresourceRange: ImageSubresourceRange { ..range },
            };
            let both = [to_dst, to_src];
            (f.vkCmdPipelineBarrier)(cmd, 0x400, 0x1000, 0, 0, null(), 0, null(), 2, both.as_ptr());
            (f.vkCmdCopyImage)(cmd, self.front, 6, img.image, 7, 1, &region);
            load = true;
        }
        let rpbi = RenderPassBeginInfo {
            sType: 43, pNext: null(), renderPass: if load { self.render_pass_load } else { self.render_pass }, framebuffer: img.framebuffer,
            renderArea: Rect2D { x: 0, y: 0, width: self.extent.width, height: self.extent.height },
            clearValueCount: 1, pClearValues: &clear,
        };
        (f.vkCmdBeginRenderPass)(cmd, &rpbi, 0);
        let vp = Viewport { x: 0.0, y: 0.0, width: self.extent.width as f32, height: self.extent.height as f32, minDepth: 0.0, maxDepth: 1.0 };
        let sc = Rect2D { x: 0, y: 0, width: self.extent.width, height: self.extent.height };
        (f.vkCmdSetViewport)(cmd, 0, 1, &vp);
        (f.vkCmdSetScissor)(cmd, 0, 1, &sc);
        let rec = {
            let mut pass = Pass {
                f,
                cmd,
                ring: &mut self.rings[slot],
                vk_alloc: &mut self.alloc,
                device: self.device,
                pipelines: &self.pipelines,
                cur: None,
                extent: (self.extent.width, self.extent.height),
                slot,
                draws: 0,
            };
            record(&mut pass)
        };
        (f.vkCmdEndRenderPass)(cmd);
        
        if self.front != 0 {
            let range = ImageSubresourceRange { aspectMask: 1, baseMipLevel: 0, levelCount: 1, baseArrayLayer: 0, layerCount: 1 };
            let to_src = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0, dstAccessMask: 0x800, oldLayout: 1000001002, newLayout: 6,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image: img.image, subresourceRange: ImageSubresourceRange { ..range },
            };
            let to_dst = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0, dstAccessMask: 0x1000,
                oldLayout: if self.front_ready { 7 } else { 0 }, newLayout: 7,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image: self.front, subresourceRange: ImageSubresourceRange { ..range },
            };
            let both = [to_src, to_dst];
            (f.vkCmdPipelineBarrier)(cmd, 0x400, 0x1000, 0, 0, null(), 0, null(), 2, both.as_ptr());
            let layers = ImageSubresourceLayers { aspectMask: 1, mipLevel: 0, baseArrayLayer: 0, layerCount: 1 };
            let region = ImageCopy {
                srcSubresource: layers, srcOffset: [0; 3], dstSubresource: layers, dstOffset: [0; 3],
                extent: [self.extent.width, self.extent.height, 1],
            };
            (f.vkCmdCopyImage)(cmd, img.image, 6, self.front, 7, 1, &region);
            let back = ImageMemoryBarrier {
                sType: 45, pNext: null(), srcAccessMask: 0x800, dstAccessMask: 0, oldLayout: 6, newLayout: 1000001002,
                srcQueueFamilyIndex: !0, dstQueueFamilyIndex: !0, image: img.image, subresourceRange: ImageSubresourceRange { ..range },
            };
            (f.vkCmdPipelineBarrier)(cmd, 0x1000, 0x400, 0, 0, null(), 0, null(), 1, &back);
            self.front_ready = true;
        }
        check((f.vkEndCommandBuffer)(cmd), "end cmd").map_err(fail)?;
        st.encode_ms = t.elapsed().as_secs_f32() * 1000.0;
        if let Err(e) = rec {
            
            let si = SubmitInfo {
                sType: 4, pNext: null(), waitSemaphoreCount: 0, pWaitSemaphores: null(), pWaitDstStageMask: null(),
                commandBufferCount: 0, pCommandBuffers: null(), signalSemaphoreCount: 0, pSignalSemaphores: null(),
            };
            (f.vkQueueSubmit)(self.queue, 1, &si, fence);
            return Err(VkError::Fail(e));
        }

        let t = Instant::now();
        let wait_stage = 0x400u32;
        let si = SubmitInfo {
            sType: 4, pNext: null(), waitSemaphoreCount: 1, pWaitSemaphores: &acquire_sem, pWaitDstStageMask: &wait_stage,
            commandBufferCount: 1, pCommandBuffers: &cmd, signalSemaphoreCount: 1, pSignalSemaphores: &img.render_done,
        };
        check((f.vkQueueSubmit)(self.queue, 1, &si, fence), "submit").map_err(fail)?;
        st.submit_ms = t.elapsed().as_secs_f32() * 1000.0;

        let t = Instant::now();
        let pi = PresentInfo {
            sType: 1000001001, pNext: null(), waitSemaphoreCount: 1, pWaitSemaphores: &img.render_done,
            swapchainCount: 1, pSwapchains: &self.swapchain, pImageIndices: &idx, pResults: null_mut(),
        };
        let r = (f.vkQueuePresentKHR)(self.queue, &pi);
        st.present_ms = t.elapsed().as_secs_f32() * 1000.0;
        self.frame_no += 1;
        match r {
            SUCCESS => {}
            SUBOPTIMAL | ERROR_OUT_OF_DATE => self.dirty = true,
            other => return Err(fail(format!("present: VkResult {other}"))),
        }
        
        self.images[iidx].initialized = true;
        Ok(st)
    }}
}

/// Test seams for the failure paths of this module.
///
/// Nothing here is compiled into a library built for anything but tests, so the
/// shipped binary has no way to reach it: there is no flag, no environment
/// variable and no branch in the release code. A failure injected here is
/// counted per thread, so tests running side by side cannot arm each other's.
#[cfg(test)]
pub mod fail {
    use std::cell::Cell;

    thread_local! {
        static AT: Cell<Option<usize>> = const { Cell::new(None) };
        static SEEN: Cell<usize> = const { Cell::new(0) };
        static IMAGE_AT: Cell<Option<usize>> = const { Cell::new(None) };
        static IMAGE_SEEN: Cell<usize> = const { Cell::new(0) };
    }

    /// Make the `at`th descriptor set allocation after this call fail, counting
    /// from zero. Every other allocation in the run succeeds.
    pub fn arm_set_failure(at: usize) {
        AT.with(|c| c.set(Some(at)));
        SEEN.with(|c| c.set(0));
    }

    /// Let every later allocation succeed again, both kinds.
    pub fn disarm() {
        AT.with(|c| c.set(None));
        IMAGE_AT.with(|c| c.set(None));
    }

    /// Make the `at`th image memory allocation after this call fail, counting
    /// from zero. That is the allocation create_texture makes once its staging
    /// buffer exists, and the first thing that can fail after it.
    pub fn arm_image_memory_failure(at: usize) {
        IMAGE_AT.with(|c| c.set(Some(at)));
        IMAGE_SEEN.with(|c| c.set(0));
    }

    fn fires(at: &Cell<Option<usize>>, seen: &Cell<usize>) -> bool {
        match at.get() {
            None => false,
            Some(want) => {
                let n = seen.get();
                seen.set(n + 1);
                n == want
            }
        }
    }

    /// True for the one descriptor set allocation the test armed, and for no
    /// other.
    pub(crate) fn set_should_fail() -> bool {
        AT.with(|a| SEEN.with(|s| fires(a, s)))
    }

    /// True for the one image memory allocation the test armed, and for no
    /// other.
    pub(crate) fn image_memory_should_fail() -> bool {
        IMAGE_AT.with(|a| IMAGE_SEEN.with(|s| fires(a, s)))
    }

    mod tests {
        use super::{
            arm_image_memory_failure, arm_set_failure, disarm, image_memory_should_fail, set_should_fail,
        };

        /// The seam fails at the call the test chose and at no other. A seam
        /// that failed at every call would let a test pass by failing
        /// somewhere the code under test does not look, and one that never
        /// failed would report green without running the failure path at all.
        #[test]
        fn the_seam_fails_at_the_call_the_test_chose() {
            arm_set_failure(2);
            let got: Vec<bool> = (0..5).map(|_| set_should_fail()).collect();
            assert_eq!(got, vec![false, false, true, false, false], "the seam fired at the wrong call");
            disarm();
            assert!(!set_should_fail(), "a disarmed seam still fails");
        }

        /// The same property for the second seam: it fires at the call the test
        /// armed and at no other, so a test built on it exercises the failure
        /// path it means to.
        #[test]
        fn the_image_memory_seam_fails_at_the_call_the_test_chose() {
            arm_image_memory_failure(1);
            let got: Vec<bool> = (0..3).map(|_| image_memory_should_fail()).collect();
            assert_eq!(got, vec![false, true, false], "the seam fired at the wrong call");
            disarm();
            assert!(!image_memory_should_fail(), "a disarmed seam still fails");
        }
    }
}
