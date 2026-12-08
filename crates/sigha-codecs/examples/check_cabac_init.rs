// Check the CABAC context initialisation against the table the tree already
// carried: INIT_ALL's "I and SI" column and INIT_I are the same table from
// ITU-T Rec. H.264 (03/2009), Tables 9-12 to 9-33, transcribed independently.
// Exits non-zero on any context where they disagree.
use sigha_codecs::media::video::h264::cabac_init::{INIT_ALL, INIT_I};

fn main() {
    let mut compared = 0usize;
    let mut bad = Vec::new();
    for (ctx, entry) in INIT_I.iter().enumerate() {
        let Some((m, n)) = entry else { continue };
        compared += 1;
        if INIT_ALL[0][ctx] != (*m, *n) {
            bad.push((ctx, (*m, *n), INIT_ALL[0][ctx]));
        }
    }
    println!("compared {compared} contexts, {} disagreements", bad.len());
    for (ctx, a, b) in bad.iter().take(20) {
        println!("  ctxIdx {ctx}: INIT_I {a:?} vs INIT_ALL {b:?}");
    }
    if !bad.is_empty() {
        std::process::exit(1);
    }
}
