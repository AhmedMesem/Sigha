// What the size guard decides, against decoded sizes an outside tool measured.
//
// No decoder takes part in this check. The ceiling is arithmetic on a picture
// count and two dimensions, and both are known before a picture is decoded, so
// reaching the refusal must not need one. If this ever has to open a file to
// prove the guard works, the guard has moved back behind the decode.
//
// The expected number is not computed here. Every row of
// fixtures/decoded-size/decoded-size.tsv is a byte count ffmpeg wrote to stdout
// for a raw yuv420p stream at that size and picture count, and PROVENANCE beside
// that file carries the commands and the version. So a row says two things: the
// guard must accept when the measured size is at or under the ceiling and refuse
// when it is over, and the refusal must state the measured size as the bytes it
// needs. This fails because the guard's answer is wrong, not because a copy of
// its arithmetic went stale, and a wrong picture size in the guard is caught by
// the number in the message even where the accept-or-refuse answer is unchanged.
//
// The odd dimensions are covered for the same reason: ffmpeg writes
// ceil(w/2) x ceil(h/2) chroma for an odd picture, which is the size the guard
// counts, and those are the rows the guard used to get wrong.

use std::path::PathBuf;

use sigha_codecs::media::video::source::{decoded_size_guard, MAX_DECODED_BYTES};

struct Case {
    pictures: usize,
    width: usize,
    height: usize,
    bytes: usize,
    note: String,
}

fn cases() -> Vec<Case> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/decoded-size/decoded-size.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let at = format!("{}:{}", path.display(), n + 1);
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 6, "{at}: a row has six fields and this one has {}", f.len());
        let pictures: usize = f[0].parse().unwrap_or_else(|e| panic!("{at}: pictures: {e}"));
        let width: usize = f[1].parse().unwrap_or_else(|e| panic!("{at}: width: {e}"));
        let height: usize = f[2].parse().unwrap_or_else(|e| panic!("{at}: height: {e}"));
        let measured: usize = f[4].parse().unwrap_or_else(|e| panic!("{at}: bytes: {e}"));
        let bytes = match f[3] {
            "total" => measured,
            "per_picture" => pictures * measured,
            other => panic!("{at}: unit {other} is neither total nor per_picture"),
        };
        out.push(Case { pictures, width, height, bytes, note: f[5].to_string() });
    }
    // A fixture that lost rows would otherwise pass quietly, which is the
    // failure this whole file exists to avoid.
    assert!(
        out.len() >= 12,
        "the fixture holds {} cases and it had 12; a shrunken fixture fails here",
        out.len()
    );
    out
}

fn main() {
    let mut failures = 0usize;
    let cases = cases();
    for c in &cases {
        let (pictures, width, height, bytes, note) = (c.pictures, c.width, c.height, c.bytes, &c.note);
        match decoded_size_guard(pictures, width, height) {
            Ok(()) => {
                if bytes > MAX_DECODED_BYTES {
                    failures += 1;
                    println!(
                        "{note}: {pictures} pictures of {width}x{height} measured {bytes} bytes, over the ceiling of {MAX_DECODED_BYTES}, and the guard accepted it"
                    );
                }
            }
            Err(m) => {
                if bytes <= MAX_DECODED_BYTES {
                    failures += 1;
                    println!(
                        "{note}: {pictures} pictures of {width}x{height} measured {bytes} bytes, at or under the ceiling, and the guard refused it: {m}"
                    );
                    continue;
                }
                for (want, what) in [
                    (pictures.to_string(), "the picture count"),
                    (format!("{width}x{height}"), "the dimensions"),
                    (format!("{MAX_DECODED_BYTES} bytes"), "the ceiling in bytes"),
                ] {
                    if !m.contains(want.as_str()) {
                        failures += 1;
                        println!("{note}: the refusal does not quote {what} ({want}), and it said: {m}");
                    }
                }
                // The message must state the bytes it needs, and that number is
                // the one ffmpeg measured. This is the half that catches a wrong
                // picture size where the accept-or-refuse answer is the same.
                let need = m
                    .split(" need ")
                    .nth(1)
                    .and_then(|rest| rest.split(" bytes").next())
                    .and_then(|n| n.parse::<usize>().ok());
                match need {
                    Some(n) if n == bytes => {}
                    Some(n) => {
                        failures += 1;
                        println!(
                            "{note}: the refusal states {n} bytes needed and the measured size is {bytes}, and it said: {m}"
                        );
                    }
                    None => {
                        failures += 1;
                        println!("{note}: the refusal states no byte count it needs, and it said: {m}");
                    }
                }
            }
        }
    }
    println!(
        "decoded_size_guard: {} cases measured outside this tree, {failures} failed",
        cases.len()
    );
    if failures != 0 {
        std::process::exit(1);
    }
}
