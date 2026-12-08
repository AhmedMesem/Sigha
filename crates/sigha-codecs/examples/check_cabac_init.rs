// Check the CABAC context initialisation against the table the tree already
// carried: INIT_ALL's "I and SI" column and INIT_I are the same table from
// ITU-T Rec. H.264 (03/2009), Tables 9-12 to 9-33, transcribed independently.
// Exits non-zero on any context where they disagree.
use sigha_codecs::media::video::h264::cabac_init::{INIT_ALL, INIT_I};

fn ranges(v: &[usize]) -> String {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &x in v {
        match out.last_mut() {
            Some(last) if last.1 + 1 == x => last.1 = x,
            _ => out.push((x, x)),
        }
    }
    out.iter()
        .map(|(a, b)| if a == b { format!("{a}") } else { format!("{a}-{b}") })
        .collect::<Vec<_>>()
        .join(", ")
}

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
    let empty: Vec<usize> = INIT_I
        .iter()
        .enumerate()
        .filter(|(_, e)| e.is_none())
        .map(|(i, _)| i)
        .collect();
    println!("compared {compared} contexts, {} disagreements", bad.len());
    println!("{} of the 1024 contexts INIT_I leaves empty: {}", empty.len(), ranges(&empty));
    for (ctx, a, b) in bad.iter().take(20) {
        println!("  ctxIdx {ctx}: INIT_I {a:?} vs INIT_ALL {b:?}");
    }
    if !bad.is_empty() {
        std::process::exit(1);
    }
}
