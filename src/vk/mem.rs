





use std::ffi::c_void;
use std::ptr::{null, null_mut};

use super::ffi::*;

const BLOCK_SIZE: u64 = 16 << 20;
const DEDICATED_ABOVE: u64 = 4 << 20;

const DEVICE_LOCAL: u32 = 1;
const HOST_VISIBLE: u32 = 2;
const HOST_COHERENT: u32 = 4;


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    
    DeviceLocal,
    
    HostVisible,
    
    Staging,
}


#[derive(Debug)]
pub struct FreeList {
    pub size: u64,
    ranges: Vec<(u64, u64)>, 
}

impl FreeList {
    pub fn new(size: u64) -> Self {
        FreeList { size, ranges: vec![(0, size)] }
    }
    
    pub fn alloc(&mut self, size: u64, align: u64) -> Option<u64> {
        let align = align.max(1);
        for i in 0..self.ranges.len() {
            let (off, len) = self.ranges[i];
            let start = off.div_ceil(align) * align;
            let pad = start - off;
            if len >= pad + size {
                let tail = len - pad - size;
                
                self.ranges.remove(i);
                let mut at = i;
                if pad > 0 {
                    self.ranges.insert(at, (off, pad));
                    at += 1;
                }
                if tail > 0 {
                    self.ranges.insert(at, (start + size, tail));
                }
                return Some(start);
            }
        }
        None
    }
    pub fn free(&mut self, offset: u64, size: u64) {
        let pos = self.ranges.partition_point(|r| r.0 < offset);
        self.ranges.insert(pos, (offset, size));
        
        if pos + 1 < self.ranges.len() && self.ranges[pos].0 + self.ranges[pos].1 == self.ranges[pos + 1].0 {
            self.ranges[pos].1 += self.ranges[pos + 1].1;
            self.ranges.remove(pos + 1);
        }
        if pos > 0 && self.ranges[pos - 1].0 + self.ranges[pos - 1].1 == self.ranges[pos].0 {
            self.ranges[pos - 1].1 += self.ranges[pos].1;
            self.ranges.remove(pos);
        }
    }
    pub fn is_all_free(&self) -> bool {
        self.ranges.len() == 1 && self.ranges[0] == (0, self.size)
    }
    pub fn free_bytes(&self) -> u64 {
        self.ranges.iter().map(|r| r.1).sum()
    }
}

struct Block {
    mem: Handle,
    kind: Kind,
    type_index: u32,
    optimal: bool,
    dedicated: bool,
    mapped: *mut u8,
    free: FreeList,
    live: bool,
}


#[derive(Clone, Copy, Debug)]
pub struct Alloc {
    pub memory: Handle,
    pub offset: u64,
    pub size: u64,
    pub mapped: *mut u8,
    block: usize,
}

pub struct Allocator {
    props: PhysicalDeviceMemoryProperties,
    blocks: Vec<Block>,
}

impl Allocator {
    pub fn new(props: PhysicalDeviceMemoryProperties) -> Self {
        Allocator { props, blocks: Vec::new() }
    }

    
    
    pub fn pick_type(&self, kind: Kind, bits: u32) -> Option<u32> {
        let (need, avoid) = match kind {
            Kind::DeviceLocal => (DEVICE_LOCAL, HOST_VISIBLE),
            Kind::HostVisible | Kind::Staging => (HOST_VISIBLE | HOST_COHERENT, DEVICE_LOCAL),
        };
        let mut best: Option<(u32, u32)> = None; 
        for i in 0..self.props.memoryTypeCount {
            if bits & (1 << i) == 0 {
                continue;
            }
            let f = self.props.memoryTypes[i as usize].propertyFlags;
            if f & need != need {
                continue;
            }
            let penalty = (f & avoid != 0) as u32 * 100 + (f & !need).count_ones();
            if best.map_or(true, |b| penalty < b.1) {
                best = Some((i, penalty));
            }
        }
        if best.is_none() && kind != Kind::DeviceLocal {
            
            return None;
        }
        if best.is_none() {
            
            return (0..self.props.memoryTypeCount).find(|i| bits & (1 << i) != 0);
        }
        best.map(|b| b.0)
    }

    
    
    
    
    
    
    pub unsafe fn alloc(
        &mut self,
        f: &Fns,
        device: Ptr,
        kind: Kind,
        optimal: bool,
        req: MemoryRequirements,
    ) -> Result<Alloc, String> {
        let ti = self
            .pick_type(kind, req.memoryTypeBits)
            .ok_or_else(|| format!("no memory type for {kind:?} (bits {:#x})", req.memoryTypeBits))?;
        let dedicated = req.size > DEDICATED_ABOVE;
        if !dedicated {
            for (bi, b) in self.blocks.iter_mut().enumerate() {
                if b.live && !b.dedicated && b.kind == kind && b.type_index == ti && b.optimal == optimal {
                    if let Some(off) = b.free.alloc(req.size, req.alignment) {
                        return Ok(Alloc {
                            memory: b.mem,
                            offset: off,
                            size: req.size,
                            mapped: if b.mapped.is_null() { null_mut() } else { b.mapped.add(off as usize) },
                            block: bi,
                        });
                    }
                }
            }
        }
        let bsize = if dedicated { req.size } else { BLOCK_SIZE };
        let ai = MemoryAllocateInfo { sType: 5, pNext: null(), allocationSize: bsize, memoryTypeIndex: ti };
        let mut mem: Handle = 0;
        let r = (f.vkAllocateMemory)(device, &ai, null(), &mut mem);
        if r != SUCCESS {
            return Err(format!("vkAllocateMemory({bsize} bytes, {kind:?}): VkResult {r}"));
        }
        let mut mapped: *mut u8 = null_mut();
        if kind != Kind::DeviceLocal {
            let mut p: *mut c_void = null_mut();
            let r = (f.vkMapMemory)(device, mem, 0, bsize, 0, &mut p);
            if r != SUCCESS {
                (f.vkFreeMemory)(device, mem, null());
                return Err(format!("vkMapMemory: VkResult {r}"));
            }
            mapped = p as *mut u8;
        }
        let mut free = FreeList::new(bsize);
        let off = free.alloc(req.size, req.alignment).ok_or("fresh block cannot hold the request")?;
        let blk = Block { mem, kind, type_index: ti, optimal, dedicated, mapped, free, live: true };
        
        let bi = match self.blocks.iter().position(|b| !b.live) {
            Some(i) => {
                self.blocks[i] = blk;
                i
            }
            None => {
                self.blocks.push(blk);
                self.blocks.len() - 1
            }
        };
        Ok(Alloc {
            memory: mem,
            offset: off,
            size: req.size,
            mapped: if mapped.is_null() { null_mut() } else { mapped.add(off as usize) },
            block: bi,
        })
    }

    
    
    
    
    
    
    
    
    pub unsafe fn free(&mut self, f: &Fns, device: Ptr, a: Alloc) {
        let b = &mut self.blocks[a.block];
        b.free.free(a.offset, a.size);
        if b.dedicated && b.free.is_all_free() {
            (f.vkFreeMemory)(device, b.mem, null());
            b.live = false;
        }
    }

    
    pub fn stats(&self) -> (usize, u64, u64) {
        let live: Vec<&Block> = self.blocks.iter().filter(|b| b.live).collect();
        let total: u64 = live.iter().map(|b| b.free.size).sum();
        let free: u64 = live.iter().map(|b| b.free.free_bytes()).sum();
        (live.len(), total, total - free)
    }

    
    
    
    
    pub unsafe fn destroy(&mut self, f: &Fns, device: Ptr) {
        for b in self.blocks.drain(..) {
            if b.live {
                (f.vkFreeMemory)(device, b.mem, null());
            }
        }
    }
}

