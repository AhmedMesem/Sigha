//! Our jpeg, png and gif writers against the installed external tool, on size,
//! encode time and quality.
//!
//! A measurement harness, not a test: it prints numbers and asserts nothing, so
//! it lives here and not in tests/.
//!
//! The method, and the reason for each part of it:
//!
//!  * One decode, before any timer starts. The pictures are decoded once and
//!    both sides encode those same pixels. A time that includes reading and
//!    decoding the corpus is not an encode, and a ratio between an encode and a
//!    decode-plus-encode is not a ratio.
//!  * The external side reads raw frames from a pipe, so its timer is an encode
//!    too. It writes its own output files, the way it always would.
//!  * The process is not paid for. One spawn of the external tool costs more
//!    than encoding one small picture, so it is differenced out rather than
//!    estimated: the same process encodes the corpus once and then twice, and
//!    the difference between those two walls is exactly one corpus encode. Both
//!    passes spawn the same number of processes, so the spawn cancels. The spawn
//!    cost is printed anyway, so a reader can see how large the term that was
//!    removed is.
//!  * Every pass is timed three times and the fastest is reported.
//!  * Quality is PSNR in dB between the source pixels and the decoded output.
//!    Both sides' output is decoded by the same decoder, so the number measures
//!    the encoder and not the decoder. PSNR is a proxy: it does not model
//!    perception, and banding in a smooth gradient can hide inside a good PSNR.
//!    A row is a size, a time and a PSNR, and nothing more than that. Where the
//!    decoded output is identical to the source the column says so; where it
//!    could not be read it says unmeasured, which is not the same thing.
//!
//! Two corpora, and why both are recorded
//!
//! With no argument the corpus is built in: ten pictures, 1,367,040 pixels, a
//! gradient, an edge, noise, flat blocks and stripes, generated deterministically
//! so two runs at one head print the same bytes. That is the default because a
//! command that needs data the tree does not carry is not re-runnable, and a
//! number nobody can re-run becomes folklore.
//!
//! The same table was also taken on sixty photographs, which this tree does not
//! carry. That run is a recorded measurement and not a supported mode: pass a
//! directory holding `webp/` and `webp_lossy/` to reproduce it.
//!
//!   cargo run --release --example image_pareto
//!   cargo run --release --example image_pareto -- <corpus-dir>
//!
//! Recorded at bf29f33, and again at a3e258d where every byte total and every
//! PSNR came out identical, release build, one core, ffmpeg 8.1.3:
//!
//!   sixty photographs, 2,125,798 pixels, 19 sizes
//!     jpeg  ours q80         455,930 B    59.0 ms   34.53 dB
//!           ffmpeg -q:v 4    386,311 B    19.7 ms   33.76 dB
//!     png   ours default   1,540,313 B   369.8 ms   identical
//!           ffmpeg default 1,575,297 B   217.4 ms   identical
//!     gif   ours plain       772,423 B   490.0 ms   42.11 dB
//!           ffmpeg adaptive  559,501 B   410.8 ms   33.90 dB
//!
//!   built-in corpus, 1,367,040 pixels, 10 pictures
//!     jpeg  ours q80         347,258 B    27.3 ms   20.06 dB
//!           ffmpeg -q:v 4    312,661 B    16.0 ms   19.87 dB
//!     png   ours default     139,296 B    56.3 ms   identical
//!           ffmpeg default   139,764 B    28.6 ms   identical
//!     gif   ours plain       312,757 B   158.0 ms   33.79 dB
//!           ffmpeg adaptive  321,388 B   168.2 ms   26.13 dB
//!
//! The ladders are not at matched quality points, so a row from one encoder and a
//! row from the other are not a comparison: ours at quality 90 against theirs at
//! `-q:v 8` is 35.41 dB against 31.32 dB, and reading that as a size difference
//! would be comparing two operating points and calling it a difference between
//! encoders. Compare at matched PSNR, which is what the sentences under the tables
//! do; a single row says only what one setting costs in bytes, time and quality.
//!
//! The jpeg column sits near 20 dB on the built-in corpus because one of its
//! pictures is pure noise, which no jpeg encodes at any setting; the ladder is
//! still ordered and both sides are measured on the same pixels.
//!
//! A measurement on one corpus is a measurement of that corpus. jpeg and png held
//! across both: parity on size and behind on the clock, and a smaller png at a
//! slower clock. gif did not hold. On the photographs ours is 38% larger and
//! 8.2 dB better; on the built-in corpus it is 2.7% smaller, 7.7 dB better and
//! level on time. What moves is the palette: flat content suits a median cut and
//! photographs do not. A gif row read off one corpus would be wrong in whichever
//! direction the reader happens to care about, which is why both are here.
//!
//! A picture with alpha is composited over white once, before any timer, because
//! none of these three writers carries alpha here.

use fileconv::pix::{Pix, Rgb8};
use fileconv::{gif_write, jpeg_write, png_write, webp};
use fileconv::base::deflate::enc::Effort;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

const EXTERNAL: &str = "ffmpeg";

/// The head the table in the commit message was recorded at. The line the
/// harness prints carries both this and the commit the binary was built from, so
/// a re-run on a different head shows the two disagreeing instead of quietly
/// re-labelling old numbers.
const MEASURED_AT: &str = "a3e258d";

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().and_then(|x| x.to_str()) == Some("webp") {
            out.push(path);
        }
    }
}

/// The corpus, decoded once: width, height, and three bytes a pixel.
fn decode_corpus(root: &Path) -> Vec<(u32, u32, Vec<u8>)> {
    let mut paths = Vec::new();
    collect(&root.join("webp"), &mut paths);
    collect(&root.join("webp_lossy"), &mut paths);
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let data = std::fs::read(&path).unwrap();
        let pic = match webp::pixels(&data) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipped {}: {e}", path.display());
                continue;
            }
        };
        let mut rgb = Vec::with_capacity((pic.width * pic.height * 3) as usize);
        for px in pic.rgba.as_chunks::<4>().0 {
            let a = px[3] as u32;
            for &c in &px[..3] {
                rgb.push(((c as u32 * a + 255 * (255 - a)) / 255) as u8);
            }
        }
        out.push((pic.width, pic.height, rgb));
    }
    out
}

/// One process, `frames` raw frames in, one file a frame out.
///
/// The frames all share one size, because a raw stream carries one size. Returns
/// the bytes written and the wall time of the process.
fn external_batch(
    w: u32,
    h: u32,
    frames: &[&[u8]],
    args: &[&str],
    dir: &Path,
    stem: &str,
    ext: &str,
) -> Option<(usize, f64)> {
    let pattern = dir.join(format!("{stem}%04d.{ext}"));
    let mut child = Command::new(EXTERNAL)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-threads",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            &format!("{w}x{h}"),
            "-i",
            "-",
        ])
        .args(args)
        .arg(pattern.to_string_lossy().to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let start = Instant::now();
    {
        let mut sink = child.stdin.take()?;
        for frame in frames {
            sink.write_all(frame).ok()?;
        }
    }
    let status = child.wait().ok()?;
    let wall = start.elapsed().as_secs_f64() * 1000.0;
    if !status.success() {
        return None;
    }
    let mut bytes = 0;
    for i in 1..=frames.len() {
        bytes += std::fs::metadata(dir.join(format!("{stem}{i:04}.{ext}"))).ok()?.len() as usize;
    }
    Some((bytes, wall))
}

/// The same decoder for both sides' output.
fn decode(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let out = Command::new(EXTERNAL)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() != (w * h * 3) as usize {
        return None;
    }
    Some(out.stdout)
}

fn db(mse: f64) -> f64 {
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * (255.0 * 255.0 / mse).log10()
    }
}

/// Mean squared error over the whole corpus, weighted by bytes so one big
/// picture counts for what it is.
#[derive(Default)]
struct Quality {
    sse: f64,
    counted: usize,
    missed: usize,
    identical: usize,
}

impl Quality {
    fn add(&mut self, source: &[u8], back: Option<Vec<u8>>) {
        match back {
            Some(b) => {
                let mut sse = 0u64;
                for i in 0..source.len() {
                    let d = source[i] as i64 - b[i] as i64;
                    sse += (d * d) as u64;
                }
                if sse == 0 {
                    self.identical += 1;
                }
                self.sse += sse as f64;
                self.counted += source.len();
            }
            None => self.missed += 1,
        }
    }

    fn text(&self, files: usize) -> String {
        if self.missed > 0 {
            return format!("unmeasured ({} of {files} unreadable)", self.missed);
        }
        if self.identical == files {
            return "identical".to_string();
        }
        format!("{:.2} dB", db(self.sse / self.counted as f64))
    }
}

fn row(name: &str, bytes: usize, ms: f64, quality: &str) {
    println!("{name:<32} {bytes:>10}  {ms:>9.1} ms  {quality:>14}");
}

/// Sizes with more than one picture are encoded together, because a raw stream
/// carries one size.
fn groups(corpus: &[(u32, u32, Vec<u8>)]) -> Vec<((u32, u32), Vec<usize>)> {
    let mut by: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (i, (w, h, _)) in corpus.iter().enumerate() {
        by.entry((*w, *h)).or_default().push(i);
    }
    by.into_iter().collect()
}

/// Best of three walls for one pass over every group, with each group's frames
/// repeated `copies` times inside its own process.
fn external_pass(
    corpus: &[(u32, u32, Vec<u8>)],
    args: &[&str],
    dir: &Path,
    copies: usize,
    ext: &str,
) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for _ in 0..3 {
        let mut bytes = 0;
        let mut ms = 0.0;
        for ((w, h), idx) in groups(corpus) {
            let mut frames: Vec<&[u8]> = Vec::with_capacity(idx.len() * copies);
            for _ in 0..copies {
                for &i in &idx {
                    frames.push(&corpus[i].2);
                }
            }
            let (b, wall) = external_batch(w, h, &frames, args, dir, "x", ext)?;
            if copies == 1 {
                bytes += b;
            }
            ms += wall;
        }
        best = Some(match best {
            Some((bb, tt)) if tt <= ms => (bb, tt),
            _ => (bytes, ms),
        });
    }
    best
}

fn main() {
    let root = match std::env::args().nth(1) {
        Some(dir) => PathBuf::from(dir),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"),
    };
    let mut corpus = decode_corpus(&root);
    if corpus.is_empty() {
        corpus = synthetic();
        println!("no pictures under {}: using the built-in synthetic corpus", root.display());
    }
    let pixels: usize = corpus.iter().map(|(w, h, _)| (w * h) as usize).sum();
    let dir = std::env::temp_dir().join("sigha-image-pareto");
    std::fs::create_dir_all(&dir).unwrap();
    println!(
        "corpus: {} pictures, {} pixels, {} sizes, decoded once before any timer",
        corpus.len(),
        pixels,
        groups(&corpus).len()
    );
    println!("measured at: {MEASURED_AT}");
    println!("built from:  {}", fileconv::build_stamp());
    println!("{:<32} {:>10}  {:>12}  {:>14}", "encoder / setting", "bytes", "encode time", "quality");

    for (format, ext) in [("jpeg", "jpg"), ("png", "png"), ("gif", "gif")] {
        println!("\n== {format} ==");
        match format {
            "jpeg" => {
                println!(
                    "one process: {:.1} ms (60 spawns of a 16x16 frame)",
                    spawn_cost(&["-c:v", "mjpeg", "-q:v", "4", "-pix_fmt", "yuvj420p", "-f", "image2"], &dir, ext)
                );
                for q in [70u8, 80, 90] {
                    let (bytes, ms) = our_pass(&corpus, |pix| {
                        let img = match pix {
                            Pix::Rgb8(b) => b,
                            _ => unreachable!(),
                        };
                        jpeg_write::encode(img, q, true).len()
                    });
                    let quality = our_quality(&corpus, &dir, ext, |pix| match pix {
                        Pix::Rgb8(b) => jpeg_write::encode(b, q, true),
                        _ => unreachable!(),
                    });
                    row(&format!("ours q={q} 4:2:0"), bytes, ms, &quality);
                }
                for qv in [2u8, 4, 6, 8] {
                    let args = ["-c:v", "mjpeg", "-q:v", &qv.to_string(), "-pix_fmt", "yuvj420p", "-f", "image2"];
                    let (bytes, ms) = external_setting(&corpus, &args, &dir, ext);
                    let quality = external_quality(&corpus, &args, &dir, ext);
                    row(&format!("external -q:v {qv} 4:2:0"), bytes, ms, &quality);
                }
            }
            "png" => {
                println!(
                    "one process: {:.1} ms (60 spawns of a 16x16 frame)",
                    spawn_cost(&["-c:v", "png", "-f", "image2"], &dir, ext)
                );
                for (name, effort) in [("ours default", Effort::Default), ("ours best", Effort::Best)] {
                    let (bytes, ms) = our_pass(&corpus, |pix| png_write::encode_with_effort(pix, None, effort).len());
                    let quality = our_quality(&corpus, &dir, ext, |pix| png_write::encode_with_effort(pix, None, effort));
                    row(name, bytes, ms, &quality);
                }
                for (name, args) in [
                    ("external default", vec!["-c:v", "png", "-f", "image2"]),
                    ("external pred mixed", vec!["-c:v", "png", "-pred", "mixed", "-f", "image2"]),
                ] {
                    let (bytes, ms) = external_setting(&corpus, &args, &dir, ext);
                    let quality = external_quality(&corpus, &args, &dir, ext);
                    row(name, bytes, ms, &quality);
                }
            }
            _ => {
                println!(
                    "one process: {:.1} ms (60 spawns of a 16x16 frame)",
                    spawn_cost(&["-c:v", "gif", "-f", "image2"], &dir, ext)
                );
                let cases: [(&str, fn(&Pix) -> Vec<u8>); 2] = [
                    ("ours plain", |pix| gif_write::encode(pix).unwrap()),
                    ("ours dithered", |pix| {
                        gif_write::encode_frames_dithered(std::slice::from_ref(pix), 0).unwrap()
                    }),
                ];
                for (name, encode) in cases {
                    let (bytes, ms) = our_pass(&corpus, |pix| encode(pix).len());
                    let quality = our_quality(&corpus, &dir, ext, encode);
                    row(name, bytes, ms, &quality);
                }
                let args = ["-c:v", "gif", "-f", "image2"];
                let (bytes, ms) = external_setting(&corpus, &args, &dir, ext);
                let quality = external_quality(&corpus, &args, &dir, ext);
                row("external default palette", bytes, ms, &quality);
                let args = [
                    "-filter_complex",
                    "[0:v]split[a][b];[a]palettegen=stats_mode=single[p];[b][p]paletteuse",
                    "-f",
                    "image2",
                ];
                let (bytes, ms) = external_setting(&corpus, &args, &dir, ext);
                let quality = external_quality(&corpus, &args, &dir, ext);
                row("external adaptive palette", bytes, ms, &quality);
            }
        }
    }
}

/// What one process of this command costs here: sixty spawns of a 16x16 flat
/// frame, divided by sixty. Recorded, not subtracted - the timer differences the
/// process out - because a reader needs to know how large the term that was
/// removed actually is.
fn spawn_cost(args: &[&str], dir: &Path, ext: &str) -> f64 {
    let probe = [0u8; 16 * 16 * 3];
    let start = Instant::now();
    for _ in 0..60 {
        external_batch(16, 16, &[&probe], args, dir, "probe", ext).unwrap();
    }
    start.elapsed().as_secs_f64() * 1000.0 / 60.0
}

/// A corpus the tree can always produce, so the command runs on a fresh clone
/// with no fixtures at all. It is not a photograph and does not claim to be: it
/// is a gradient, an edge, noise, flat blocks and stripes, which is where the
/// three writers behave most differently. Deterministic, so two runs at one head
/// print the same bytes.
fn synthetic() -> Vec<(u32, u32, Vec<u8>)> {
    let mut out = Vec::new();
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as u8
    };
    for &(w, h) in &[(512u32, 384u32), (320, 240)] {
        let mut push = |f: &dyn Fn(u32, u32) -> [u8; 3]| {
            let mut rgb = Vec::with_capacity((w * h * 3) as usize);
            for y in 0..h {
                for x in 0..w {
                    rgb.extend_from_slice(&f(x, y));
                }
            }
            out.push((w, h, rgb));
        };
        push(&|x, _y| {
            let v = (x * 255 / w.max(1)) as u8;
            [v, v, v]
        });
        push(&|x, y| {
            let r = (x * 255 / w.max(1)) as u8;
            let g = (y * 255 / h.max(1)) as u8;
            let b = if (x / 32 + y / 32) % 2 == 0 { 40 } else { 200 };
            [r, g, b]
        });
        let mut noise = Vec::with_capacity(64 * 64 * 3);
        for _ in 0..64 * 64 {
            noise.push(next());
            noise.push(next());
            noise.push(next());
        }
        push(&move |x, y| {
            let i = (((y % 64) * 64 + (x % 64)) * 3) as usize;
            [noise[i], noise[i + 1], noise[i + 2]]
        });
        push(&|x, y| {
            let c = ((x / 64 + y / 64) % 4) as u8;
            match c {
                0 => [230, 40, 40],
                1 => [40, 180, 60],
                2 => [50, 70, 220],
                _ => [240, 240, 240],
            }
        });
        push(&|x, _y| {
            let band = ((x + _y) / 4) % 2 == 0;
            let v = if band { 20 } else { 235 };
            [v, v, v]
        });
    }
    out
}

fn pixes(corpus: &[(u32, u32, Vec<u8>)]) -> impl Iterator<Item = Pix> + '_ {
    corpus.iter().map(|(w, h, rgb)| Pix::Rgb8(Rgb8::from_raw(*w, *h, rgb.clone()).unwrap()))
}

/// Three timed passes over the corpus with our own writer; the fastest is kept.
fn our_pass(corpus: &[(u32, u32, Vec<u8>)], mut encode: impl FnMut(&Pix) -> usize) -> (usize, f64) {
    let mut best: Option<(usize, f64)> = None;
    for _ in 0..3 {
        let start = Instant::now();
        let mut bytes = 0;
        for pix in pixes(corpus) {
            bytes += encode(&pix);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        best = Some(match best {
            Some((bb, tt)) if tt <= ms => (bb, tt),
            _ => (bytes, ms),
        });
    }
    best.unwrap()
}

fn our_quality(
    corpus: &[(u32, u32, Vec<u8>)],
    dir: &Path,
    ext: &str,
    encode: impl Fn(&Pix) -> Vec<u8>,
) -> String {
    let path = dir.join(format!("ours.{ext}"));
    let mut q = Quality::default();
    for ((w, h, rgb), pix) in corpus.iter().zip(pixes(corpus)) {
        std::fs::write(&path, encode(&pix)).unwrap();
        q.add(rgb, decode(&path, *w, *h));
    }
    q.text(corpus.len())
}

/// The external side's time is the difference between the same processes
/// encoding the corpus twice and encoding it once: the spawn is in both walls
/// the same number of times, so it cancels instead of being subtracted.
fn external_setting(corpus: &[(u32, u32, Vec<u8>)], args: &[&str], dir: &Path, ext: &str) -> (usize, f64) {
    let (bytes, once) = external_pass(corpus, args, dir, 1, ext).expect("an external encode failed");
    let (_, twice) = external_pass(corpus, args, dir, 2, ext).expect("an external encode failed");
    (bytes, (twice - once).max(0.0))
}

fn external_quality(corpus: &[(u32, u32, Vec<u8>)], args: &[&str], dir: &Path, ext: &str) -> String {
    // One picture a process here, so a frame the encoder would fold into the one
    // before it cannot leave an empty file behind. The timer is not taken from
    // this pass.
    let mut q = Quality::default();
    for (w, h, rgb) in corpus {
        external_batch(*w, *h, &[rgb.as_slice()], args, dir, "q", ext).unwrap();
        let path = dir.join(format!("q0001.{ext}"));
        q.add(rgb, decode(&path, *w, *h));
    }
    q.text(corpus.len())
}
