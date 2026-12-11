use std::path::PathBuf;

use sigha_codecs::media::video::source::Source;

fn probe(name: &str, bytes: &[u8]) -> String {
    let path: PathBuf = harness::tempdir::unique(&format!("annex-b-dispatch-{name}")).with_extension("bin");
    std::fs::write(&path, bytes).expect("write the sample");
    let out = match Source::open(path.to_str().expect("path")) {
        Ok(src) => format!("opened as {} {}x{}", src.codec(), src.width(), src.height()),
        Err(e) => format!("refused: {e}"),
    };
    let _ = std::fs::remove_file(&path);
    out
}

fn main() {
    let container_refusal = "not an MP4 or MKV container";
    let mut failures = 0usize;

    let mut check = |name: &str, bytes: &[u8], want_claimed: bool, why: &str| {
        let got = probe(name, bytes);
        let claimed = !got.contains(container_refusal);
        let ok = claimed == want_claimed;
        if !ok {
            failures += 1;
        }
        println!(
            "{} {name}: {} (claimed by the H.264 reader: {}) - {why}",
            if ok { "ok  " } else { "FAIL" },
            got,
            claimed
        );
    };

    // An H.264 sequence parameter set at the head of a raw stream.
    check(
        "h264-sps",
        &[0, 0, 0, 1, 0x67, 0x42, 0x00, 0x0a, 0xf8, 0x41, 0xa2],
        true,
        "a raw Annex B stream must reach the H.264 reader",
    );
    // HEVC layer-0 parameter sets: VPS 0x40, SPS 0x42, PPS 0x44, each with a
    // second byte of 0x01, which read as H.264 land inside the accepted types.
    check("hevc-vps", &[0, 0, 0, 1, 0x40, 0x01, 0x0c, 0x01], false, "an HEVC VPS is not H.264");
    check("hevc-sps", &[0, 0, 0, 1, 0x42, 0x01, 0x01, 0x60], false, "an HEVC SPS is not H.264");
    check("hevc-pps", &[0, 0, 0, 1, 0x44, 0x01, 0xc1, 0x72], false, "an HEVC PPS is not H.264");
    // H.264 SEI with a nonzero nal_ref_idc, which a stream cut at an SEI
    // boundary starts with. The guard must not refuse it.
    check("h264-sei", &[0, 0, 0, 1, 0x46, 0x01, 0x05, 0x08], true, "0x46 0x01 is H.264 SEI, not HEVC");
    // An HEVC slice unit still passes is_annex_b today. This is the case the
    // dispatch order has to cover: the raw HEVC reader must sit above
    // is_annex_b in Source::open. If this line ever reports FAIL the ordering
    // moved and the case needs deciding again, not silently.
    check(
        "hevc-slice",
        &[0, 0, 0, 1, 0x02, 0x01, 0xd0, 0x09],
        true,
        "an HEVC TRAIL_R unit is claimed as H.264 until the HEVC branch sits above this check",
    );

    if failures == 0 {
        println!("RESULT: all {} dispatch cases behaved as specified", 6);
    } else {
        println!("RESULT: {failures} dispatch cases did not behave as specified");
        std::process::exit(1);
    }
}
