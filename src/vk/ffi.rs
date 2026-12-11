#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_void};

pub type Handle = u64; 
pub type Ptr = *mut c_void; 
pub type VkResult = i32;

pub const SUCCESS: VkResult = 0;
pub const NOT_READY: VkResult = 1;
pub const TIMEOUT: VkResult = 2;
pub const SUBOPTIMAL: VkResult = 1000001003;
pub const ERROR_OUT_OF_DATE: VkResult = -1000001004;
pub const ERROR_SURFACE_LOST: VkResult = -1000000000;

pub const PRESENT_IMMEDIATE: u32 = 0;
pub const PRESENT_MAILBOX: u32 = 1;
pub const PRESENT_FIFO: u32 = 2;
pub const PRESENT_FIFO_RELAXED: u32 = 3;

pub fn present_mode_name(m: u32) -> &'static str {
    match m {
        PRESENT_IMMEDIATE => "IMMEDIATE",
        PRESENT_MAILBOX => "MAILBOX",
        PRESENT_FIFO => "FIFO",
        PRESENT_FIFO_RELAXED => "FIFO_RELAXED",
        _ => "UNKNOWN",
    }
}

#[repr(C)]
pub struct ApplicationInfo {
    pub sType: u32,
    pub pNext: *const c_void,
    pub pApplicationName: *const c_char,
    pub applicationVersion: u32,
    pub pEngineName: *const c_char,
    pub engineVersion: u32,
    pub apiVersion: u32,
}
#[repr(C)]
pub struct InstanceCreateInfo {
    pub sType: u32,
    pub pNext: *const c_void,
    pub flags: u32,
    pub pApplicationInfo: *const ApplicationInfo,
    pub enabledLayerCount: u32,
    pub ppEnabledLayerNames: *const *const c_char,
    pub enabledExtensionCount: u32,
    pub ppEnabledExtensionNames: *const *const c_char,
}
#[repr(C)]
pub struct ExtensionProperties {
    pub extensionName: [c_char; 256],
    pub specVersion: u32,
}

#[repr(C, align(8))]
pub struct PhysicalDeviceProperties {
    pub raw: [u8; 824],
}
impl PhysicalDeviceProperties {
    pub fn zeroed() -> Self {
        PhysicalDeviceProperties { raw: [0; 824] }
    }
    pub fn api_version(&self) -> u32 {
        u32::from_le_bytes(self.raw[0..4].try_into().unwrap())
    }
    pub fn driver_version(&self) -> u32 {
        u32::from_le_bytes(self.raw[4..8].try_into().unwrap())
    }
    pub fn vendor_id(&self) -> u32 {
        u32::from_le_bytes(self.raw[8..12].try_into().unwrap())
    }
    pub fn device_id(&self) -> u32 {
        u32::from_le_bytes(self.raw[12..16].try_into().unwrap())
    }
    pub fn device_type(&self) -> u32 {
        u32::from_le_bytes(self.raw[16..20].try_into().unwrap())
    }
    pub fn device_name(&self) -> String {
        cstr_field(&self.raw[20..276])
    }
}
#[repr(C)]
pub struct PhysicalDeviceProperties2 {
    pub sType: u32, 
    pub pNext: *mut c_void,
    pub properties: PhysicalDeviceProperties,
}
#[repr(C)]
pub struct PhysicalDeviceDriverProperties {
    pub sType: u32, 
    pub pNext: *mut c_void,
    pub driverID: u32,
    pub driverName: [u8; 256],
    pub driverInfo: [u8; 256],
    pub conformanceVersion: [u8; 4],
}
pub fn cstr_field(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}
#[repr(C)]
pub struct QueueFamilyProperties {
    pub queueFlags: u32,
    pub queueCount: u32,
    pub timestampValidBits: u32,
    pub minImageTransferGranularity: [u32; 3],
}
#[repr(C)]
pub struct DeviceQueueCreateInfo {
    pub sType: u32,
    pub pNext: *const c_void,
    pub flags: u32,
    pub queueFamilyIndex: u32,
    pub queueCount: u32,
    pub pQueuePriorities: *const f32,
}
#[repr(C)]
pub struct DeviceCreateInfo {
    pub sType: u32,
    pub pNext: *const c_void,
    pub flags: u32,
    pub queueCreateInfoCount: u32,
    pub pQueueCreateInfos: *const DeviceQueueCreateInfo,
    pub enabledLayerCount: u32,
    pub ppEnabledLayerNames: *const *const c_char,
    pub enabledExtensionCount: u32,
    pub ppEnabledExtensionNames: *const *const c_char,
    pub pEnabledFeatures: *const c_void,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Extent2D {
    pub width: u32,
    pub height: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SurfaceCapabilities {
    pub minImageCount: u32,
    pub maxImageCount: u32,
    pub currentExtent: Extent2D,
    pub minImageExtent: Extent2D,
    pub maxImageExtent: Extent2D,
    pub maxImageArrayLayers: u32,
    pub supportedTransforms: u32,
    pub currentTransform: u32,
    pub supportedCompositeAlpha: u32,
    pub supportedUsageFlags: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SurfaceFormat {
    pub format: u32,
    pub colorSpace: u32,
}
#[repr(C)]
pub struct XlibSurfaceCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub dpy: *mut c_void,
    // `unsigned long` in Xlib's own header, and `c_ulong` here for the same
    // reason the field is not `u64`: the two are the same type on Linux and not
    // on Windows, where `c_ulong` is 32 bits. `XlibWindowHandle.window` is a
    // `c_ulong` too, so this is the type that takes it without a cast - and a
    // cast was what this was, until `clippy::unnecessary_cast` removed it as a
    // no-op on the one platform it was read on and broke the build on the other.
    pub window: std::ffi::c_ulong,
}
#[repr(C)]
pub struct XcbSurfaceCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub connection: *mut c_void,
    pub window: u32,
}

#[repr(C)]
pub struct Win32SurfaceCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub hinstance: *mut c_void,
    pub hwnd: *mut c_void,
}
#[repr(C)]
pub struct WaylandSurfaceCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub display: *mut c_void,
    pub surface: *mut c_void,
}
#[repr(C)]
pub struct SwapchainCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub surface: Handle,
    pub minImageCount: u32,
    pub imageFormat: u32,
    pub imageColorSpace: u32,
    pub imageExtent: Extent2D,
    pub imageArrayLayers: u32,
    pub imageUsage: u32,
    pub imageSharingMode: u32,
    pub queueFamilyIndexCount: u32,
    pub pQueueFamilyIndices: *const u32,
    pub preTransform: u32,
    pub compositeAlpha: u32,
    pub presentMode: u32,
    pub clipped: u32,
    pub oldSwapchain: Handle,
}
#[repr(C)]
pub struct ImageSubresourceRange {
    pub aspectMask: u32,
    pub baseMipLevel: u32,
    pub levelCount: u32,
    pub baseArrayLayer: u32,
    pub layerCount: u32,
}
#[repr(C)]
pub struct ImageViewCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub image: Handle,
    pub viewType: u32,
    pub format: u32,
    pub components: [u32; 4],
    pub subresourceRange: ImageSubresourceRange,
}
#[repr(C)]
pub struct ShaderModuleCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub codeSize: usize,
    pub pCode: *const u32,
}
#[repr(C)]
pub struct PipelineShaderStageCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub stage: u32,
    pub module: Handle,
    pub pName: *const c_char,
    pub pSpecializationInfo: *const c_void,
}
#[repr(C)]
pub struct PipelineVertexInputStateCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub vertexBindingDescriptionCount: u32,
    pub pVertexBindingDescriptions: *const c_void,
    pub vertexAttributeDescriptionCount: u32,
    pub pVertexAttributeDescriptions: *const c_void,
}
#[repr(C)]
pub struct PipelineInputAssemblyStateCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub topology: u32,
    pub primitiveRestartEnable: u32,
}
#[repr(C)]
pub struct PipelineViewportStateCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub viewportCount: u32,
    pub pViewports: *const c_void,
    pub scissorCount: u32,
    pub pScissors: *const c_void,
}
#[repr(C)]
pub struct PipelineRasterizationStateCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub depthClampEnable: u32,
    pub rasterizerDiscardEnable: u32,
    pub polygonMode: u32,
    pub cullMode: u32,
    pub frontFace: u32,
    pub depthBiasEnable: u32,
    pub depthBiasConstantFactor: f32,
    pub depthBiasClamp: f32,
    pub depthBiasSlopeFactor: f32,
    pub lineWidth: f32,
}
#[repr(C)]
pub struct PipelineMultisampleStateCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub rasterizationSamples: u32,
    pub sampleShadingEnable: u32,
    pub minSampleShading: f32,
    pub pSampleMask: *const u32,
    pub alphaToCoverageEnable: u32,
    pub alphaToOneEnable: u32,
}
#[repr(C)]
pub struct PipelineColorBlendAttachmentState {
    pub blendEnable: u32,
    pub srcColorBlendFactor: u32,
    pub dstColorBlendFactor: u32,
    pub colorBlendOp: u32,
    pub srcAlphaBlendFactor: u32,
    pub dstAlphaBlendFactor: u32,
    pub alphaBlendOp: u32,
    pub colorWriteMask: u32,
}
#[repr(C)]
pub struct PipelineColorBlendStateCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub logicOpEnable: u32,
    pub logicOp: u32,
    pub attachmentCount: u32,
    pub pAttachments: *const PipelineColorBlendAttachmentState,
    pub blendConstants: [f32; 4],
}
#[repr(C)]
pub struct PipelineDynamicStateCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub dynamicStateCount: u32,
    pub pDynamicStates: *const u32,
}
#[repr(C)]
pub struct PipelineLayoutCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub setLayoutCount: u32,
    pub pSetLayouts: *const Handle,
    pub pushConstantRangeCount: u32,
    pub pPushConstantRanges: *const c_void,
}
#[repr(C)]
pub struct GraphicsPipelineCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub stageCount: u32,
    pub pStages: *const PipelineShaderStageCreateInfo,
    pub pVertexInputState: *const PipelineVertexInputStateCreateInfo,
    pub pInputAssemblyState: *const PipelineInputAssemblyStateCreateInfo,
    pub pTessellationState: *const c_void,
    pub pViewportState: *const PipelineViewportStateCreateInfo,
    pub pRasterizationState: *const PipelineRasterizationStateCreateInfo,
    pub pMultisampleState: *const PipelineMultisampleStateCreateInfo,
    pub pDepthStencilState: *const c_void,
    pub pColorBlendState: *const PipelineColorBlendStateCreateInfo,
    pub pDynamicState: *const PipelineDynamicStateCreateInfo,
    pub layout: Handle,
    pub renderPass: Handle,
    pub subpass: u32,
    pub basePipelineHandle: Handle,
    pub basePipelineIndex: i32,
}
#[repr(C)]
pub struct AttachmentDescription {
    pub flags: u32,
    pub format: u32,
    pub samples: u32,
    pub loadOp: u32,
    pub storeOp: u32,
    pub stencilLoadOp: u32,
    pub stencilStoreOp: u32,
    pub initialLayout: u32,
    pub finalLayout: u32,
}
#[repr(C)]
pub struct AttachmentReference {
    pub attachment: u32,
    pub layout: u32,
}
#[repr(C)]
pub struct SubpassDescription {
    pub flags: u32,
    pub pipelineBindPoint: u32,
    pub inputAttachmentCount: u32,
    pub pInputAttachments: *const AttachmentReference,
    pub colorAttachmentCount: u32,
    pub pColorAttachments: *const AttachmentReference,
    pub pResolveAttachments: *const AttachmentReference,
    pub pDepthStencilAttachment: *const AttachmentReference,
    pub preserveAttachmentCount: u32,
    pub pPreserveAttachments: *const u32,
}
#[repr(C)]
pub struct SubpassDependency {
    pub srcSubpass: u32,
    pub dstSubpass: u32,
    pub srcStageMask: u32,
    pub dstStageMask: u32,
    pub srcAccessMask: u32,
    pub dstAccessMask: u32,
    pub dependencyFlags: u32,
}
#[repr(C)]
pub struct RenderPassCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub attachmentCount: u32,
    pub pAttachments: *const AttachmentDescription,
    pub subpassCount: u32,
    pub pSubpasses: *const SubpassDescription,
    pub dependencyCount: u32,
    pub pDependencies: *const SubpassDependency,
}
#[repr(C)]
pub struct FramebufferCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub renderPass: Handle,
    pub attachmentCount: u32,
    pub pAttachments: *const Handle,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}
#[repr(C)]
pub struct CommandPoolCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub queueFamilyIndex: u32,
}
#[repr(C)]
pub struct CommandBufferAllocateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub commandPool: Handle,
    pub level: u32,
    pub commandBufferCount: u32,
}
#[repr(C)]
pub struct CommandBufferBeginInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub pInheritanceInfo: *const c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Rect2D {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub minDepth: f32,
    pub maxDepth: f32,
}
#[repr(C)]
pub struct RenderPassBeginInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub renderPass: Handle,
    pub framebuffer: Handle,
    pub renderArea: Rect2D,
    pub clearValueCount: u32,
    pub pClearValues: *const [f32; 4],
}
#[repr(C)]
pub struct SemaphoreCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
}
#[repr(C)]
pub struct FenceCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
}
#[repr(C)]
pub struct SubmitInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub waitSemaphoreCount: u32,
    pub pWaitSemaphores: *const Handle,
    pub pWaitDstStageMask: *const u32,
    pub commandBufferCount: u32,
    pub pCommandBuffers: *const Ptr,
    pub signalSemaphoreCount: u32,
    pub pSignalSemaphores: *const Handle,
}
#[repr(C)]
pub struct PresentInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub waitSemaphoreCount: u32,
    pub pWaitSemaphores: *const Handle,
    pub swapchainCount: u32,
    pub pSwapchains: *const Handle,
    pub pImageIndices: *const u32,
    pub pResults: *mut VkResult,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MemoryType {
    pub propertyFlags: u32,
    pub heapIndex: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MemoryHeap {
    pub size: u64,
    pub flags: u32,
}
#[repr(C)]
pub struct PhysicalDeviceMemoryProperties {
    pub memoryTypeCount: u32,
    pub memoryTypes: [MemoryType; 32],
    pub memoryHeapCount: u32,
    pub memoryHeaps: [MemoryHeap; 16],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MemoryRequirements {
    pub size: u64,
    pub alignment: u64,
    pub memoryTypeBits: u32,
}
#[repr(C)]
pub struct MemoryAllocateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub allocationSize: u64,
    pub memoryTypeIndex: u32,
}
#[repr(C)]
pub struct BufferCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub size: u64,
    pub usage: u32,
    pub sharingMode: u32,
    pub queueFamilyIndexCount: u32,
    pub pQueueFamilyIndices: *const u32,
}
#[repr(C)]
pub struct ImageCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub imageType: u32,
    pub format: u32,
    pub extent: [u32; 3],
    pub mipLevels: u32,
    pub arrayLayers: u32,
    pub samples: u32,
    pub tiling: u32,
    pub usage: u32,
    pub sharingMode: u32,
    pub queueFamilyIndexCount: u32,
    pub pQueueFamilyIndices: *const u32,
    pub initialLayout: u32,
}
#[repr(C)]
pub struct ImageMemoryBarrier {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub srcAccessMask: u32,
    pub dstAccessMask: u32,
    pub oldLayout: u32,
    pub newLayout: u32,
    pub srcQueueFamilyIndex: u32,
    pub dstQueueFamilyIndex: u32,
    pub image: Handle,
    pub subresourceRange: ImageSubresourceRange,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ImageSubresourceLayers {
    pub aspectMask: u32,
    pub mipLevel: u32,
    pub baseArrayLayer: u32,
    pub layerCount: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ImageCopy {
    pub srcSubresource: ImageSubresourceLayers,
    pub srcOffset: [i32; 3],
    pub dstSubresource: ImageSubresourceLayers,
    pub dstOffset: [i32; 3],
    pub extent: [u32; 3],
}

pub struct BufferImageCopy {
    pub bufferOffset: u64,
    pub bufferRowLength: u32,
    pub bufferImageHeight: u32,
    pub aspectMask: u32,
    pub mipLevel: u32,
    pub baseArrayLayer: u32,
    pub layerCount: u32,
    pub imageOffset: [i32; 3],
    pub imageExtent: [u32; 3],
}
#[repr(C)]
pub struct SamplerCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub magFilter: u32,
    pub minFilter: u32,
    pub mipmapMode: u32,
    pub addressModeU: u32,
    pub addressModeV: u32,
    pub addressModeW: u32,
    pub mipLodBias: f32,
    pub anisotropyEnable: u32,
    pub maxAnisotropy: f32,
    pub compareEnable: u32,
    pub compareOp: u32,
    pub minLod: f32,
    pub maxLod: f32,
    pub borderColor: u32,
    pub unnormalizedCoordinates: u32,
}
#[repr(C)]
pub struct DescriptorSetLayoutBinding {
    pub binding: u32,
    pub descriptorType: u32,
    pub descriptorCount: u32,
    pub stageFlags: u32,
    pub pImmutableSamplers: *const Handle,
}
#[repr(C)]
pub struct DescriptorSetLayoutCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub bindingCount: u32,
    pub pBindings: *const DescriptorSetLayoutBinding,
}
#[repr(C)]
pub struct DescriptorPoolSize {
    pub ty: u32,
    pub descriptorCount: u32,
}
#[repr(C)]
pub struct DescriptorPoolCreateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub flags: u32,
    pub maxSets: u32,
    pub poolSizeCount: u32,
    pub pPoolSizes: *const DescriptorPoolSize,
}
#[repr(C)]
pub struct DescriptorSetAllocateInfo {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub descriptorPool: Handle,
    pub descriptorSetCount: u32,
    pub pSetLayouts: *const Handle,
}
#[repr(C)]
pub struct DescriptorImageInfo {
    pub sampler: Handle,
    pub imageView: Handle,
    pub imageLayout: u32,
}
#[repr(C)]
pub struct DescriptorBufferInfo {
    pub buffer: Handle,
    pub offset: u64,
    pub range: u64,
}
#[repr(C)]
pub struct WriteDescriptorSet {
    pub sType: u32, 
    pub pNext: *const c_void,
    pub dstSet: Handle,
    pub dstBinding: u32,
    pub dstArrayElement: u32,
    pub descriptorCount: u32,
    pub descriptorType: u32,
    pub pImageInfo: *const DescriptorImageInfo,
    pub pBufferInfo: *const DescriptorBufferInfo,
    pub pTexelBufferView: *const Handle,
}
#[repr(C)]
pub struct VertexInputBindingDescription {
    pub binding: u32,
    pub stride: u32,
    pub inputRate: u32,
}
#[repr(C)]
pub struct VertexInputAttributeDescription {
    pub location: u32,
    pub binding: u32,
    pub format: u32,
    pub offset: u32,
}

#[cfg(not(windows))]
#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(file: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    fn GetLastError() -> u32;
}


// VK_EXT_debug_utils. The callback is the instrument: without it the driver
// answers a broken pipeline with a number, and a number is not something a
// person can act on. These two entry points are loaded on their own rather than
// with the rest, because a driver without the extension must still start.
pub const DEBUG_UTILS_EXTENSION: &std::ffi::CStr = c"VK_EXT_debug_utils";

#[repr(C)]
pub struct DebugUtilsMessengerCallbackDataEXT {
    pub sType: u32,
    pub pNext: *const c_void,
    pub flags: u32,
    pub pMessageIdName: *const c_char,
    pub messageIdNumber: i32,
    pub pMessage: *const c_char,
    pub queueLabelCount: u32,
    pub pQueueLabels: *const c_void,
    pub cmdBufLabelCount: u32,
    pub pCmdBufLabels: *const c_void,
    pub objectCount: u32,
    pub pObjects: *const c_void,
}

pub type DebugCallback = unsafe extern "system" fn(u32, u32, *const DebugUtilsMessengerCallbackDataEXT, *mut c_void) -> u32;

#[repr(C)]
pub struct DebugUtilsMessengerCreateInfoEXT {
    pub sType: u32,
    pub pNext: *const c_void,
    pub flags: u32,
    pub messageSeverity: u32,
    pub messageType: u32,
    pub pfnUserCallback: Option<DebugCallback>,
    pub pUserData: *mut c_void,
}

pub struct DebugFns {
    pub vkCreateDebugUtilsMessengerEXT:
        unsafe extern "system" fn(Ptr, *const DebugUtilsMessengerCreateInfoEXT, *const c_void, *mut Handle) -> VkResult,
    pub vkDestroyDebugUtilsMessengerEXT: unsafe extern "system" fn(Ptr, Handle, *const c_void),
}

impl DebugFns {
    /// None when the driver does not offer the extension, which is not an
    /// error: the messenger is an instrument and the product runs without it.
    pub unsafe fn load(gipa: GetInstanceProcAddr, inst: Ptr) -> Option<DebugFns> { unsafe {
        let create = gipa(inst, c"vkCreateDebugUtilsMessengerEXT".as_ptr());
        let destroy = gipa(inst, c"vkDestroyDebugUtilsMessengerEXT".as_ptr());
        if create.is_null() || destroy.is_null() {
            return None;
        }
        Some(DebugFns {
            vkCreateDebugUtilsMessengerEXT: std::mem::transmute(create),
            vkDestroyDebugUtilsMessengerEXT: std::mem::transmute(destroy),
        })
    }}
}

pub type GetInstanceProcAddr = unsafe extern "system" fn(Ptr, *const c_char) -> *mut c_void;

pub fn open_loader() -> Result<GetInstanceProcAddr, String> {
    #[cfg(windows)]
    unsafe {
        let mut name: Vec<u16> = "vulkan-1.dll".encode_utf16().collect();
        name.push(0);
        let h = LoadLibraryW(name.as_ptr());
        if h.is_null() {
            return Err(format!("cannot load vulkan-1.dll (error {})", GetLastError()));
        }
        let p = GetProcAddress(h, c"vkGetInstanceProcAddr".as_ptr());
        if p.is_null() {
            return Err("vulkan-1.dll has no vkGetInstanceProcAddr".into());
        }
        return Ok(std::mem::transmute::<*mut c_void, GetInstanceProcAddr>(p));
    }
    #[cfg(not(windows))]
    unsafe {
        for name in [c"libvulkan.so.1", c"libvulkan.so"] {
            let h = dlopen(name.as_ptr(), 2);
            if !h.is_null() {
                let p = dlsym(h, c"vkGetInstanceProcAddr".as_ptr());
                if p.is_null() {
                    return Err("libvulkan has no vkGetInstanceProcAddr".into());
                }
                return Ok(std::mem::transmute::<*mut c_void, GetInstanceProcAddr>(p));
            }
        }
        let e = dlerror();
        let why = if e.is_null() { String::new() } else { std::ffi::CStr::from_ptr(e).to_string_lossy().into_owned() };
        Err(format!("cannot load libvulkan.so.1: {why}"))
    }
}

macro_rules! fns {
    ($($name:ident($($a:ty),*) $(-> $r:ty)?;)*) => {
        
        pub struct Fns { $(pub $name: unsafe extern "system" fn($($a),*) $(-> $r)?,)* }
        impl Fns {
            
            pub unsafe fn load(gipa: GetInstanceProcAddr, inst: Ptr) -> Result<Fns, String> { unsafe {
                Ok(Fns { $($name: {
                    let p = gipa(inst, concat!(stringify!($name), "\0").as_ptr() as *const c_char);
                    if p.is_null() { return Err(format!("missing {}", stringify!($name))); }
                    std::mem::transmute::<*mut c_void, unsafe extern "system" fn($($a),*) $(-> $r)?>(p)
                },)* })
            }}
        }
    };
}

fns! {
    vkDestroyInstance(Ptr, *const c_void);
    vkEnumeratePhysicalDevices(Ptr, *mut u32, *mut Ptr) -> VkResult;
    vkGetPhysicalDeviceProperties(Ptr, *mut PhysicalDeviceProperties);
    vkGetPhysicalDeviceProperties2(Ptr, *mut PhysicalDeviceProperties2);
    vkGetPhysicalDeviceQueueFamilyProperties(Ptr, *mut u32, *mut QueueFamilyProperties);
    vkGetPhysicalDeviceSurfaceSupportKHR(Ptr, u32, Handle, *mut u32) -> VkResult;
    vkGetPhysicalDeviceSurfaceCapabilitiesKHR(Ptr, Handle, *mut SurfaceCapabilities) -> VkResult;
    vkGetPhysicalDeviceSurfaceFormatsKHR(Ptr, Handle, *mut u32, *mut SurfaceFormat) -> VkResult;
    vkGetPhysicalDeviceSurfacePresentModesKHR(Ptr, Handle, *mut u32, *mut u32) -> VkResult;
    vkDestroySurfaceKHR(Ptr, Handle, *const c_void);
    vkCreateDevice(Ptr, *const DeviceCreateInfo, *const c_void, *mut Ptr) -> VkResult;
    vkDestroyDevice(Ptr, *const c_void);
    vkGetDeviceQueue(Ptr, u32, u32, *mut Ptr);
    vkCreateSwapchainKHR(Ptr, *const SwapchainCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroySwapchainKHR(Ptr, Handle, *const c_void);
    vkGetSwapchainImagesKHR(Ptr, Handle, *mut u32, *mut Handle) -> VkResult;
    vkCreateImageView(Ptr, *const ImageViewCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyImageView(Ptr, Handle, *const c_void);
    vkCreateShaderModule(Ptr, *const ShaderModuleCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyShaderModule(Ptr, Handle, *const c_void);
    vkCreatePipelineLayout(Ptr, *const PipelineLayoutCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyPipelineLayout(Ptr, Handle, *const c_void);
    vkCreateRenderPass(Ptr, *const RenderPassCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyRenderPass(Ptr, Handle, *const c_void);
    vkCreateFramebuffer(Ptr, *const FramebufferCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyFramebuffer(Ptr, Handle, *const c_void);
    vkCreateGraphicsPipelines(Ptr, Handle, u32, *const GraphicsPipelineCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyPipeline(Ptr, Handle, *const c_void);
    vkCreateCommandPool(Ptr, *const CommandPoolCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyCommandPool(Ptr, Handle, *const c_void);
    vkAllocateCommandBuffers(Ptr, *const CommandBufferAllocateInfo, *mut Ptr) -> VkResult;
    vkBeginCommandBuffer(Ptr, *const CommandBufferBeginInfo) -> VkResult;
    vkEndCommandBuffer(Ptr) -> VkResult;
    vkResetCommandBuffer(Ptr, u32) -> VkResult;
    vkCmdBeginRenderPass(Ptr, *const RenderPassBeginInfo, u32);
    vkCmdEndRenderPass(Ptr);
    vkCmdBindPipeline(Ptr, u32, Handle);
    vkCmdSetViewport(Ptr, u32, u32, *const Viewport);
    vkCmdSetScissor(Ptr, u32, u32, *const Rect2D);
    vkCmdDraw(Ptr, u32, u32, u32, u32);
    vkCreateSemaphore(Ptr, *const SemaphoreCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroySemaphore(Ptr, Handle, *const c_void);
    vkCreateFence(Ptr, *const FenceCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyFence(Ptr, Handle, *const c_void);
    vkWaitForFences(Ptr, u32, *const Handle, u32, u64) -> VkResult;
    vkResetFences(Ptr, u32, *const Handle) -> VkResult;
    vkAcquireNextImageKHR(Ptr, Handle, u64, Handle, Handle, *mut u32) -> VkResult;
    vkQueueSubmit(Ptr, u32, *const SubmitInfo, Handle) -> VkResult;
    vkQueuePresentKHR(Ptr, *const PresentInfo) -> VkResult;
    vkGetPhysicalDeviceMemoryProperties(Ptr, *mut PhysicalDeviceMemoryProperties);
    vkAllocateMemory(Ptr, *const MemoryAllocateInfo, *const c_void, *mut Handle) -> VkResult;
    vkFreeMemory(Ptr, Handle, *const c_void);
    vkMapMemory(Ptr, Handle, u64, u64, u32, *mut *mut c_void) -> VkResult;
    vkCreateBuffer(Ptr, *const BufferCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyBuffer(Ptr, Handle, *const c_void);
    vkGetBufferMemoryRequirements(Ptr, Handle, *mut MemoryRequirements);
    vkBindBufferMemory(Ptr, Handle, Handle, u64) -> VkResult;
    vkCreateImage(Ptr, *const ImageCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyImage(Ptr, Handle, *const c_void);
    vkGetImageMemoryRequirements(Ptr, Handle, *mut MemoryRequirements);
    vkBindImageMemory(Ptr, Handle, Handle, u64) -> VkResult;
    vkCreateSampler(Ptr, *const SamplerCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroySampler(Ptr, Handle, *const c_void);
    vkCreateDescriptorSetLayout(Ptr, *const DescriptorSetLayoutCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyDescriptorSetLayout(Ptr, Handle, *const c_void);
    vkCreateDescriptorPool(Ptr, *const DescriptorPoolCreateInfo, *const c_void, *mut Handle) -> VkResult;
    vkDestroyDescriptorPool(Ptr, Handle, *const c_void);
    vkAllocateDescriptorSets(Ptr, *const DescriptorSetAllocateInfo, *mut Handle) -> VkResult;
    vkFreeDescriptorSets(Ptr, Handle, u32, *const Handle) -> VkResult;
    vkUpdateDescriptorSets(Ptr, u32, *const WriteDescriptorSet, u32, *const c_void);
    vkCmdBindVertexBuffers(Ptr, u32, u32, *const Handle, *const u64);
    vkCmdBindIndexBuffer(Ptr, Handle, u64, u32);
    vkCmdDrawIndexed(Ptr, u32, u32, u32, i32, u32);
    vkCmdBindDescriptorSets(Ptr, u32, Handle, u32, u32, *const Handle, u32, *const u32);
    vkCmdPipelineBarrier(Ptr, u32, u32, u32, u32, *const c_void, u32, *const c_void, u32, *const ImageMemoryBarrier);
    vkCmdCopyBufferToImage(Ptr, Handle, Handle, u32, u32, *const BufferImageCopy);
    vkCmdCopyImage(Ptr, Handle, u32, Handle, u32, u32, *const ImageCopy);
    vkCmdCopyImageToBuffer(Ptr, Handle, u32, Handle, u32, *const BufferImageCopy);
    vkQueueWaitIdle(Ptr) -> VkResult;
    vkFreeCommandBuffers(Ptr, Handle, u32, *const Ptr);
    vkDeviceWaitIdle(Ptr) -> VkResult;
}

pub struct Global {
    pub vkCreateInstance: unsafe extern "system" fn(*const InstanceCreateInfo, *const c_void, *mut Ptr) -> VkResult,
    pub vkEnumerateInstanceExtensionProperties:
        unsafe extern "system" fn(*const c_char, *mut u32, *mut ExtensionProperties) -> VkResult,
}
impl Global {
    pub unsafe fn load(gipa: GetInstanceProcAddr) -> Result<Global, String> { unsafe {
        let a = gipa(std::ptr::null_mut(), c"vkCreateInstance".as_ptr());
        let b = gipa(std::ptr::null_mut(), c"vkEnumerateInstanceExtensionProperties".as_ptr());
        if a.is_null() || b.is_null() {
            return Err("loader lacks global entry points".into());
        }
        Ok(Global {
            vkCreateInstance: std::mem::transmute(a),
            vkEnumerateInstanceExtensionProperties: std::mem::transmute(b),
        })
    }}
}
