//! The block free list behind the GPU allocator, checked against a bitmap
//! model. It needs no device and no driver: allocation and freeing are
//! arithmetic on a range list, and arithmetic that overlaps two live
//! allocations hands one of them another's memory.
//!
//! The model is a byte map of the block. Every allocation the list hands out
//! must be inside the block, aligned to what was asked, and entirely unused in
//! the map; the list's own count of free bytes must equal the map's after every
//! operation. A list that leaks space fails the count; a list that overlaps
//! fails the map.

use fileconv::vk::mem::FreeList;

const BLOCK: u64 = 4096;

struct Model {
    used: Vec<bool>,
}

impl Model {
    fn new() -> Model {
        Model { used: vec![false; BLOCK as usize] }
    }
    fn is_free(&self, at: u64, size: u64) -> bool {
        (at..at + size).all(|i| !self.used[i as usize])
    }
    fn mark(&mut self, at: u64, size: u64, value: bool) {
        for i in at..at + size {
            self.used[i as usize] = value;
        }
    }
    /// Whether any single free run, aligned up, could hold the request. A
    /// refusal is only wrong when this is true; total free space is the wrong
    /// question, because a list that refuses a request it could serve and one
    /// that refuses because the space is in pieces look the same from the total.
    fn could_hold(&self, size: u64, align: u64) -> bool {
        let mut i = 0usize;
        while i < self.used.len() {
            if self.used[i] {
                i += 1;
                continue;
            }
            let start = i as u64;
            while i < self.used.len() && !self.used[i] {
                i += 1;
            }
            let end = i as u64;
            let aligned = start.div_ceil(align) * align;
            if aligned + size <= end {
                return true;
            }
        }
        false
    }
    fn free_bytes(&self) -> u64 {
        self.used.iter().filter(|u| !**u).count() as u64
    }
}

#[test]
fn the_free_list_never_hands_out_memory_it_has_given_away() {
    let mut list = FreeList::new(BLOCK);
    let mut model = Model::new();
    let mut live: Vec<(u64, u64)> = Vec::new();
    let mut seed = 0x1234_5678_9abc_def0u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut allocations = 0usize;
    let mut refusals = 0usize;
    let mut frees = 0usize;
    for step in 0..20_000 {
        let op = next();
        let take = !live.is_empty() && op % 3 == 0;
        if take {
            let at = (op >> 8) as usize % live.len();
            let (off, size) = live.swap_remove(at);
            list.free(off, size);
            model.mark(off, size, false);
            frees += 1;
        } else {
            let size = 1 + (op >> 3) % 64;
            let align = [1u64, 2, 4, 8, 16, 64, 256][(op >> 16) as usize % 7];
            match list.alloc(size, align) {
                Some(off) => {
                    allocations += 1;
                    assert_eq!(off % align, 0, "step {step}: {off} is not aligned to {align}");
                    assert!(off + size <= BLOCK, "step {step}: {off}+{size} runs past the block");
                    assert!(
                        model.is_free(off, size),
                        "step {step}: {off}..{} overlaps memory already handed out",
                        off + size
                    );
                    model.mark(off, size, true);
                    live.push((off, size));
                }
                None => {
                    refusals += 1;
                    assert!(
                        !model.could_hold(size, align),
                        "step {step}: refused {size} bytes at alignment {align} while the map has a run that holds it"
                    );
                }
            }
        }
        assert_eq!(
            list.free_bytes(),
            model.free_bytes(),
            "step {step}: the list and the map disagree about free space"
        );
    }
    while let Some((off, size)) = live.pop() {
        list.free(off, size);
        model.mark(off, size, false);
        frees += 1;
    }
    assert!(list.is_all_free(), "the list did not come back to one whole range");
    assert_eq!(list.free_bytes(), BLOCK);
    eprintln!(
        "{} allocations, {refusals} refusals, {frees} frees, {} bytes free at the end",
        allocations,
        list.free_bytes()
    );
    assert!(allocations > 5_000, "the run lost its content: {allocations} allocations");
}

#[test]
fn a_freed_range_joins_the_ranges_beside_it() {
    let mut list = FreeList::new(BLOCK);
    let a = list.alloc(100, 1).expect("first");
    let b = list.alloc(100, 1).expect("second");
    let c = list.alloc(100, 1).expect("third");
    assert_eq!((a, b, c), (0, 100, 200));
    list.free(b, 100);
    list.free(c, 100);
    assert_eq!(list.free_bytes(), BLOCK - 100);
    list.free(a, 100);
    assert!(list.is_all_free(), "three adjacent ranges did not join into one");
    // The whole block again, which is the only reading of that state that
    // matters: the next request of the full size must succeed.
    assert_eq!(list.alloc(BLOCK, 1), Some(0));
}
