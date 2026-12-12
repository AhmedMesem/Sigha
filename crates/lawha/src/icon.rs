use super::tree::MARK_ARCS;

pub const MARK_INK: [u8; 3] = [0xA5, 0x99, 0xE9];

const MARK_SHIFT: f32 = 0.045;

pub fn mark_rgba(size: u32, rgb: [u8; 3]) -> Vec<u8> {
    let s = size as f32;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut hits = 0u32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = (x as f32 + (sx as f32 + 0.5) / 4.0) / s;
                    
                    let py = (y as f32 + (sy as f32 + 0.5) / 4.0) / s + MARK_SHIFT;
                    if inside(px, py) {
                        hits += 1;
                    }
                }
            }
            out.push(rgb[0]);
            out.push(rgb[1]);
            out.push(rgb[2]);
            out.push((hits * 255 / 16) as u8);
        }
    }
    out
}

fn inside(x: f32, y: f32) -> bool {
    for (cx, cy, r_outer, thickness, start, sweep) in MARK_ARCS {
        let dx = x - cx;
        let dy = y - cy;
        let d = (dx * dx + dy * dy).sqrt();
        if d > r_outer || d < r_outer - thickness {
            continue;
        }
        
        let ang = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
        if (ang - start).rem_euclid(360.0) <= sweep {
            sigha_guardmax::law!(limits, unclassified);
            return true;
        }
    }
    false
}
