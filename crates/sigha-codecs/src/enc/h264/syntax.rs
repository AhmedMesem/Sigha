use super::bits::Rbsp;

pub struct Params {
    pub width: usize,
    pub height: usize,
    pub width_mbs: usize,
    pub height_mbs: usize,
}

const LEVELS: &[(u8, u64, u64)] = &[
    (10, 99, 1_485),
    (11, 396, 3_000),
    (12, 396, 6_000),
    (13, 396, 11_880),
    (20, 396, 11_880),
    (21, 792, 19_800),
    (22, 1_620, 20_250),
    (30, 1_620, 40_500),
    (31, 3_600, 108_000),
    (32, 5_120, 216_000),
    (40, 8_192, 245_760),
    (41, 8_192, 245_760),
    (42, 8_704, 522_240),
    (50, 22_080, 589_824),
    (51, 36_864, 983_040),
];

pub fn level_for(width_mbs: usize, height_mbs: usize, fps: u32) -> Option<u8> {
    let frame_mbs = (width_mbs * height_mbs) as u64;
    let per_second = frame_mbs * fps as u64;
    LEVELS
        .iter()
        .find(|&&(_, fs, mbps)| frame_mbs <= fs && per_second <= mbps)
        .map(|&(idc, _, _)| idc)
}

pub fn sps(p: &Params, level_idc: u8, num_ref_frames: u32) -> Vec<u8> {
    let mut w = Rbsp::new();
    w.put(66, 8); 
    
    w.put(0xC0, 8);
    w.put(level_idc as u64, 8);
    w.ue(0); 
    
    w.ue(0); 
    w.ue(0); 
    w.ue(0); 
    w.ue(num_ref_frames); 
    w.flag(false); 
    w.ue((p.width_mbs - 1) as u32);
    w.ue((p.height_mbs - 1) as u32);
    w.flag(true); 
    w.flag(true); 
    
    let crop_right = (p.width_mbs * 16 - p.width) / 2;
    let crop_bottom = (p.height_mbs * 16 - p.height) / 2;
    let cropped = crop_right > 0 || crop_bottom > 0;
    w.flag(cropped);
    if cropped {
        w.ue(0); 
        w.ue(crop_right as u32);
        w.ue(0); 
        w.ue(crop_bottom as u32);
    }
    w.flag(false); 
    super::bits::nal(3, 7, &w.finish())
}

pub fn pps() -> Vec<u8> {
    let mut w = Rbsp::new();
    w.ue(0); 
    w.ue(0); 
    w.flag(false); 
    w.flag(false); 
    w.ue(0); 
    w.ue(0); 
    w.ue(0); 
    w.flag(false); 
    w.put(0, 2); 
    w.se(0); 
    w.se(0); 
    w.se(0); 
    w.flag(true); 
    w.flag(false); 
    w.flag(false); 
    super::bits::nal(3, 8, &w.finish())
}

pub fn slice_header(w: &mut Rbsp, qp: i32, deblock: bool, idr_pic_id: u32, first_mb: u32) {
    w.ue(first_mb);
    w.ue(7); 
    w.ue(0); 
    w.put(0, 4); 
    w.ue(idr_pic_id); 
    w.put(0, 4); 
    
    w.flag(false);
    w.flag(false);
    w.se(qp - 26); 
    if deblock {
        w.ue(0); 
        w.se(0); 
        w.se(0); 
    } else {
        w.ue(1); 
    }
}

pub fn p_slice_header(
    w: &mut Rbsp,
    qp: i32,
    deblock: bool,
    frame_num: u32,
    poc_lsb: u32,
    first_mb: u32,
) {
    w.ue(first_mb);
    w.ue(0); 
    w.ue(0); 
    w.put(frame_num as u64, 4); 
    
    w.put(poc_lsb as u64, 4); 
    w.flag(false); 
    w.flag(false); 
    w.flag(false); 
    w.se(qp - 26); 
    if deblock {
        w.ue(0); 
        w.se(0); 
        w.se(0); 
    } else {
        w.ue(1); 
    }
}
