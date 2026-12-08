use sigha_codecs::media::video::h264::{cabac_i, nal, pps, slice, sps};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: cabac_i_slice <annex-b stream> [mb_type reference]");
    let data = std::fs::read(&path).expect("read the stream");
    let units = nal::split_annex_b(&data);
    let sps_unit = units.iter().find(|n| n.kind == 7).expect("a sequence parameter set");
    let pps_unit = units.iter().find(|n| n.kind == 8).expect("a picture parameter set");


    let s = sps::parse(&sps_unit.rbsp()).expect("parse the sequence parameter set");
    let p = pps::parse(&pps_unit.rbsp()).expect("parse the picture parameter set");
    if !p.cabac {
        panic!("this check is about a CABAC stream, and this one is not");
    }
    // The reference trace covers one specific slice, and taking the first IDR
    // NAL in the file is not the same thing: a stream can carry an IDR picture
    // and then a non-IDR I picture, and the two initialise the context model
    // with different QP values. Every slice NAL is listed so the one under test
    // can be named, and --slice <n> picks it by index into that list.
    let mut slices = Vec::new();
    for unit in units.iter() {
        if unit.kind != 1 && unit.kind != 5 {
            continue;
        }
        let bytes = unit.rbsp();
        if let Ok(parsed) = slice::parse(&bytes, &s, &p, unit.kind, 1) {
            slices.push((unit.kind, bytes, parsed));
        }
    }
    for (i, (kind, _, hh)) in slices.iter().enumerate() {
        println!(
            "slice {i}: nal type {kind} first_mb {} frame_num {} poc_lsb {} qp_delta {} qp {}",
            hh.first_mb_in_slice,
            hh.frame_num,
            hh.pic_order_cnt_lsb,
            hh.slice_qp_delta,
            p.pic_init_qp + hh.slice_qp_delta
        );
    }
    // The slice under test has to be named. A default here silently selects a
    // different picture than the reference trace describes, and two correct
    // decoders of two different inputs look exactly like a decoder bug. So
    // there is no default: refuse to run rather than guess.
    let want: usize = match std::env::var("SLICE_INDEX").ok().and_then(|v| v.parse().ok()) {
        Some(i) => i,
        None => {
            eprintln!("cabac_i_slice: set SLICE_INDEX to the slice under test; there is no default");
            std::process::exit(2);
        }
    };
    let (_slice_kind, rbsp_bytes, h) = slices.swap_remove(want);
    println!("first bytes: {:02x?}", &rbsp_bytes[..4.min(rbsp_bytes.len())]);
    println!("header_bits {} (reference header ends at 276, byte boundary 280)", h.header_bits);
    // The comparison is meaningless unless the slice under test is the one the
    // reference trace describes: the same picture, the same QP, the same first
    // macroblock. Set EXPECT_FRAME_NUM, EXPECT_POC_LSB and EXPECT_QP from the
    // trace's own header dump and this refuses to run against anything else.
    for (name, got) in [
        ("EXPECT_FRAME_NUM", h.frame_num as i64),
        ("EXPECT_POC_LSB", h.pic_order_cnt_lsb as i64),
        ("EXPECT_QP", (p.pic_init_qp + h.slice_qp_delta) as i64),
    ] {
        if let Some(want) = std::env::var(name).ok().and_then(|v| v.parse::<i64>().ok()) {
            assert_eq!(
                got, want,
                "{name}: the slice under test has {got}, the reference describes {want}, so these are two different pictures"
            );
        }
    }
    let mut data = nal::Rbsp::new(&rbsp_bytes);
    let start_bits: usize = std::env::var("START_BIT").ok().and_then(|v| v.parse().ok()).unwrap_or(h.header_bits);
    println!("rbsp[0..12] = {:02x?}", &rbsp_bytes[..12.min(rbsp_bytes.len())]);
    println!("starting the engine at bit {start_bits} of the rbsp ({} bytes)", rbsp_bytes.len());
    for _ in 0..start_bits {
        let _ = data.u(1).expect("skip the slice header");
    }
    println!("qp {} (pic_init_qp {} + slice_qp_delta {}) cabac_init_idc {}", p.pic_init_qp + h.slice_qp_delta, p.pic_init_qp, h.slice_qp_delta, h.cabac_init_idc);
    let mut reader = cabac_i::CabacI::new(data, &s, &p, &h).expect("open the reader");
    reader.set_tuning(sigha_codecs::media::video::h264::cabac_res::Tuning {
        mb_bits: true,
        dc: true,
        trace: true,
        ..Default::default()
    });
    let mbs = reader.decode_slice(h.first_mb_in_slice as usize).expect("read the slice");
    println!("macroblocks read: {}", mbs.len());
    println!("bits: {}", reader.tell());
    let shown: Vec<String> = mbs.iter().take(8).map(|m| m.mb_type.to_string()).collect();
    println!("first eight mb_type: {}", shown.join(" "));

    if let Some(ref_path) = args.next() {
        let text = std::fs::read_to_string(&ref_path).expect("read the reference");
        let rows: Vec<Vec<&str>> = text
            .lines()
            .map(|l| l.split_whitespace().collect())
            .filter(|r: &Vec<&str>| r.len() == 4)
            .collect();
        let mut bad = 0usize;
        for (i, r) in rows.iter().enumerate() {
            let want_type: u32 = r[0].parse().expect("mb_type");
            let Some(m) = mbs.get(i) else {
                if bad < 5 {
                    println!("mb {i}: reference {want_type}, nothing read");
                }
                bad += 1;
                continue;
            };
            let mut why: Vec<String> = Vec::new();
            if m.mb_type != want_type {
                why.push(format!("mb_type {} vs {}", m.mb_type, want_type));
            }
            if let Ok(cp) = r[1].parse::<u32>() {
                if m.chroma_pred != cp {
                    why.push(format!("chroma_pred {} vs {}", m.chroma_pred, cp));
                }
            }
            if let Ok(cbp) = r[2].parse::<u32>() {
                let luma = cbp & 15;
                let chroma = cbp >> 4;
                if m.luma_cbp != luma || m.chroma_cbp != chroma {
                    why.push(format!("cbp luma/chroma {}/{} vs {}/{}", m.luma_cbp, m.chroma_cbp, luma, chroma));
                }
            }
            if let Ok(qp) = r[3].parse::<i32>() {
                if m.qp_delta != qp {
                    why.push(format!("qp_delta {} vs {}", m.qp_delta, qp));
                }
            }
            if !why.is_empty() {
                if bad < 5 {
                    println!("mb {i}: {}", why.join(", "));
                }
                bad += 1;
            }
        }
        println!("mismatches: {bad} of {}", rows.len());
        if bad != 0 || mbs.len() != rows.len() {
            std::process::exit(1);
        }
    }
}
