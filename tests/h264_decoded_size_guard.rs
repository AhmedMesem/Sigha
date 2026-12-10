//! The decoded-stream ceiling is asked from two header numbers, before a
//! picture is allocated.
//!
//! The H.264 route decodes the whole stream at open and keeps every picture, so
//! what it holds is the picture count times the bytes one picture takes.
//! `decoded_size_guard` at `crates/sigha-codecs/src/media/video/source.rs:64`
//! takes that product and refuses past `MAX_DECODED_BYTES`, and it runs before
//! the decoder session is built.
//!
//! The fixture is an Annex B stream of one sequence parameter set: 656 by 496,
//! and `max_num_ref_frames` 1099, so the window is 1101 pictures.
//!
//! The odd-sided case that `picture_bytes` was corrected for cannot be reached
//! from a file: this reader accepts 4:2:0 only, and a 4:2:0 crop unit of two
//! leaves both sides even, where `(3*w*h)/2` and the luma-plus-chroma form agree
//! exactly. So this file witnesses the ceiling, and the arithmetic difference is
//! measured on the function itself.
//!
//! Call path: `fileconv clip.h264 out.gif` -> `video::to_gif` -> `Source::open`
//! -> `H264Track::from_annex_b` -> `picture_guard`, `decoded_size_guard`.
//!
//! The observable here is not `VmPeak`: the red state allocates nothing, because
//! the stream carries no slices, so the peak has nothing to see. The claim is
//! about order - the guard is asked before anything is allocated - and a
//! counting global allocator is what measures it: the bytes allocated during the
//! call, and the largest single allocation in it, both against a named bound. A
//! guard that ran after a picture buffer existed would show that buffer here.
//!
//! `VmPeak` is still read, and it still needs its own process: it is per process
//! and never comes back down. This file holds one test.

#![cfg(target_os = "linux")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};


const BOUND: u64 = 100 * 1024 * 1024;

/// The whole call from `to_gif` to the refusal: reading a twenty six byte file,
/// splitting it into NALs, parsing one sequence parameter set and refusing.
const MAX_BYTES_BEFORE_THE_REFUSAL: usize = 1024 * 1024;

/// `picture_bytes(656, 496)`. Nothing this large may be allocated before the
/// guard answers, and a quarter of it is the bound the largest single allocation
/// in the call is held to.
const ONE_PICTURE: usize = 488_064;

static TOTAL: AtomicUsize = AtomicUsize::new(0);
static LARGEST: AtomicUsize = AtomicUsize::new(0);

/// Counts what is allocated, so a refusal can be checked against what it would
/// have allocated rather than against what the peak happened to be.
struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            TOTAL.fetch_add(l.size(), Ordering::Relaxed);
            LARGEST.fetch_max(l.size(), Ordering::Relaxed);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            TOTAL.fetch_add(l.size(), Ordering::Relaxed);
            LARGEST.fetch_max(l.size(), Ordering::Relaxed);
        }
        p
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            TOTAL.fetch_add(new, Ordering::Relaxed);
            LARGEST.fetch_max(new, Ordering::Relaxed);
        }
        q
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn peak_vm_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

/// Bits, most significant first, with the variable-length code the sequence
/// parameter set needs.
struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn new() -> Bits {
        Bits { out: Vec::new(), acc: 0, n: 0 }
    }
    fn put(&mut self, v: u64, bits: u32) {
        for i in (0..bits).rev() {
            self.acc = (self.acc << 1) | ((v >> i) & 1);
            self.n += 1;
            if self.n == 8 {
                self.out.push(self.acc as u8);
                self.acc = 0;
                self.n = 0;
            }
        }
    }
    fn flag(&mut self, b: bool) {
        self.put(b as u64, 1);
    }
    fn ue(&mut self, v: u32) {
        let n = 32 - (v + 1).leading_zeros();
        self.put(0, n - 1);
        self.put((v + 1) as u64, n);
    }
    fn finish(mut self) -> Vec<u8> {
        self.flag(true);
        while self.n != 0 {
            self.flag(false);
        }
        self.out
    }
}

/// One sequence parameter set, in Annex B framing, and nothing else.
///
/// Baseline profile, so 4:2:0, forty one by thirty one macroblocks and no crop:
/// 656 by 496, and `max_num_ref_frames` 1099 puts the window at 1101 pictures.
/// `picture_bytes(656, 496)` is 488,064, and 1100 of those is 536,870,400 - 512
/// bytes under the 536,870,912 byte ceiling - so the eleventh hundredth picture
/// is what crosses it.
fn stream() -> Vec<u8> {
    let mut b = Bits::new();
    b.put(66, 8); // profile_idc: baseline, so chroma_format_idc is 1
    b.put(0, 8); // constraint flags
    b.put(51, 8); // level_idc
    b.ue(0); // seq_parameter_set_id
    b.ue(0); // log2_max_frame_num_minus4
    b.ue(0); // pic_order_cnt_type
    b.ue(0); // log2_max_pic_order_cnt_lsb_minus4
    b.ue(1099); // max_num_ref_frames
    b.flag(false); // gaps_in_frame_num_value_allowed_flag
    b.ue(40); // pic_width_in_mbs_minus1: 41 * 16 = 656
    b.ue(30); // pic_height_in_map_units_minus1: 31 * 16 = 496
    b.flag(true); // frame_mbs_only_flag
    b.flag(true); // direct_8x8_inference_flag
    b.flag(false); // frame_cropping_flag
    b.flag(false); // vui_parameters_present_flag
    let rbsp = b.finish();

    let mut out = vec![0u8, 0, 0, 1];
    out.push(0x67); // nal_ref_idc 3, type 7: a sequence parameter set
    out.extend_from_slice(&rbsp);
    out
}

#[test]
fn a_window_past_the_decoded_ceiling_is_refused_before_the_session_exists() {
    let dir = std::env::temp_dir().join(format!("sigha-h264-ceiling-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("wide.h264");
    let out = dir.join("out.gif");
    let doc = stream();
    std::fs::write(&input, &doc).expect("the stream");

    let before = peak_vm_bytes();
    let allocated_before = TOTAL.load(Ordering::Relaxed);
    LARGEST.store(0, Ordering::Relaxed);
    let r = fileconv::video::to_gif(
        &input.to_string_lossy(),
        &out.to_string_lossy(),
        50,
        480,
        None,
        None,
    );
    let grew = peak_vm_bytes().saturating_sub(before);
    let allocated = TOTAL.load(Ordering::Relaxed).saturating_sub(allocated_before);
    let largest = LARGEST.load(Ordering::Relaxed);
    let wrote = out.exists();
    let _ = std::fs::remove_dir_all(&dir);

    let why = match r {
        Ok(line) => panic!(
            "a {} byte stream with no pictures in it was converted: {line}",
            doc.len()
        ),
        Err(e) => format!("{e}"),
    };
    assert!(!wrote, "the refusal left a file behind");
    assert!(
        why.contains("1101 pictures of 656x496 need 537358464 bytes"),
        "the refusal is not the decoded-stream ceiling: {why}"
    );
    assert!(why.contains("the limit is 536870912 bytes"), "{why}");
    assert!(
        allocated < MAX_BYTES_BEFORE_THE_REFUSAL,
        "the refusal allocated {allocated} bytes before refusing"
    );
    assert!(
        largest < ONE_PICTURE / 4,
        "something {largest} bytes large was allocated before the guard answered, and one picture is {ONE_PICTURE}"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
