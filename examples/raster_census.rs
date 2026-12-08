//! Dev harness: the raster census. Renders one page of every fixture in a
//! deterministic set at 96 dpi, once through our own page rasteriser and once
//! through an external reference renderer given on the command line, and
//! reports the difference per file and in total.
//!
//! usage: raster_census REFERENCE [--dpi 96] [--work DIR] [--limit N] [--quiet]
//!        raster_census - [--work DIR]          (ours only, no reference)
//!
//! The set is generated here rather than stored: the fixtures are a few hundred
//! bytes of page description each, and a generator that is read is a fixture
//! set that cannot drift away from the tree. 84 pages, page 1 only.
//!
//! Two pixel classes are reported apart, because they answer different
//! questions. A flat-interior pixel is one where the reference renderer's own
//! 3x3 neighbourhood is a single colour: there the two renderers should agree
//! exactly, and any error is a colour or coverage bug. An edge pixel is one
//! where the neighbourhood is not flat: there the two renderers can legitimately
//! differ in how they lay down a partial pixel, and the mean error over those
//! pixels is the number that moves when edge coverage changes.
//!
//! That edge mean is agreement with another engine, not accuracy, and the two
//! cannot be read as one. The reference enforces a minimum stroke width: it
//! reads a 2 pixel stroke 5.2% thicker than the geometry and a 0.4 pixel stroke
//! 74% thicker. A renderer that keeps the geometry is further from it on a thin
//! stroke the more correct it is, and this census cannot see that difference.
//! Every number below is agreement with the reference. For accuracy, compare a
//! stroke's measured mass with its geometry.

use std::collections::BTreeMap;
use std::io::Write;

const PAGE_W: f32 = 200.0;
const PAGE_H: f32 = 160.0;

/// One page description. The writer below emits the smallest well-formed PDF
/// that carries it, so the census measures the renderer and not a document
/// generator.
fn pdf_bytes(content: &str) -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] \
             /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            content.len(),
            content
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_string(),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut offs = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
    for o in &offs {
        out.push_str(&format!("{o:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objs.len() + 1
    ));
    out.into_bytes()
}

/// The 84 pages: twelve families of mark, seven variants each. Angles, widths
/// and positions are spread so that edges land on pixel boundaries, on pixel
/// centres, and everywhere between them.
fn fixtures() -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut push = |name: String, content: String| out.push((name, pdf_bytes(&content)));
    for k in 0..7 {
        let a = 6.0 + k as f32 * 13.5;
        let (s, c) = (a.to_radians().sin(), a.to_radians().cos());
        let (x1, y1) = (20.0 + 150.0 * c, 20.0 + 120.0 * s);
        push(
            format!("diag-{k}"),
            format!("2 w 0 0 0 RG 20 20 m {x1} {y1} l S"),
        );
        push(
            format!("diag-thick-{k}"),
            format!("9 w 0 0 0 RG 15 15 m {x1} {y1} l S"),
        );
        push(
            format!("diag-thin-{k}"),
            format!("0.4 w 0 0 0 RG 20 20 m {x1} {y1} l S"),
        );
        push(
            format!("axis-{k}"),
            format!(
                "0 0 1 rg {} 20 40 {} re f 0 0 0 RG 1 w 20 10 m 180 10 l S",
                10.0 + k as f32 * 0.5,
                30.0 + k as f32 * 0.25
            ),
        );
        push(
            format!("poly-{k}"),
            format!(
                "1 0 0 rg 30 20 m {x1} {y1} l {} 40 l h f",
                20.0 + k as f32 * 8.0
            ),
        );
        push(
            format!("curve-{k}"),
            format!(
                "3 w 0 0.4 0 RG 20 20 m {} {} {} {} {} {} c S",
                20.0 + k as f32 * 20.0,
                130.0,
                160.0,
                30.0,
                180.0,
                20.0 + k as f32 * 15.0
            ),
        );
        push(
            format!("text-{k}"),
            format!(
                "BT /F1 {} Tf {} {} Td (Sigha {} page) Tj ET",
                9 + k,
                20.0 + k as f32 * 0.5,
                120.0 - k as f32 * 12.0,
                k
            ),
        );
        push(
            format!("clip-{k}"),
            format!(
                "q {} 20 {} 100 re W n 1 0.5 0 rg 0 0 200 160 re f Q \
                 0 0 0 RG 1 w 0 0 m 200 160 l S",
                20.0 + k as f32 * 4.0,
                60.0 - k as f32 * 5.0
            ),
        );
        push(
            format!("shade-{k}"),
            format!(
                "q 20 20 160 120 re W n << /ShadingType 2 /ColorSpace /DeviceRGB \
                 /Coords [20 {} 180 {}] /Extend [true true] /Function << /FunctionType 2 \
                 /Domain [0 1] /C0 [0.1 0.2 0.6] /C1 [0.9 0.7 0.1] /N 1 >> >> sh Q",
                20.0 + k as f32 * 12.0,
                140.0 - k as f32 * 9.0
            ),
        );
        push(
            format!("dash-{k}"),
            format!(
                "[{} 4] 0 d 2 w 0 0 0 RG 10 20 m 190 20 l S",
                2 + k
            ),
        );
        // The reference renderer draws an axis-aligned dash with hard edges, so
        // the plain dash above cannot judge a soft edge: there is nothing in its
        // image for one to agree with. These two keep the dash pattern and move
        // the line off the axes - one slanted, one thinner than a pixel - so the
        // reference has to antialias it and the dash stays under judgement.
        push(
            format!("dash-slant-{k}"),
            format!(
                "[{} 4] 0 d 2 w 0 0 0 RG 20 20 m 150 110 l S",
                2 + k
            ),
        );
        push(
            format!("dash-fine-{k}"),
            format!(
                "[{} 4] 0 d 0.4 w 0 0 0 RG 20 20 m 190 20 l S",
                2 + k
            ),
        );
        push(
            format!("join-{k}"),
            format!(
                "6 w 1 j 0 0 0 RG 20 20 m 100 {} l 180 20 l S",
                40.0 + k as f32 * 14.0
            ),
        );
        push(
            format!("mix-{k}"),
            format!(
                "0.9 0.9 0.2 rg 10 10 180 140 re f 0.2 0.3 0.8 rg \
                 30 30 m 170 30 l 170 130 l h f 0 0 0 RG 2 w 20 150 m 180 10 l S \
                 BT /F1 11 Tf 24 80 Td (mix {k}) Tj ET"
            ),
        );
    }
    out
}

struct Img {
    w: u32,
    h: u32,
    rgb: Vec<u8>,
}

/// A binary PPM, which is what the reference renderer writes when asked for its
/// default raster format.
fn ppm_field(b: &[u8], i: &mut usize) -> Option<String> {
    loop {
        while *i < b.len() && b[*i].is_ascii_whitespace() {
            *i += 1;
        }
        if *i < b.len() && b[*i] == b'#' {
            while *i < b.len() && b[*i] != b'\n' {
                *i += 1;
            }
            continue;
        }
        let s = *i;
        while *i < b.len() && !b[*i].is_ascii_whitespace() {
            *i += 1;
        }
        if *i == s {
            return None;
        }
        return Some(String::from_utf8_lossy(&b[s..*i]).to_string());
    }
}

fn read_ppm(path: &std::path::Path) -> Option<Img> {
    let b = std::fs::read(path).ok()?;
    let mut i = 0usize;
    if ppm_field(&b, &mut i)? != "P6" {
        return None;
    }
    let w: u32 = ppm_field(&b, &mut i)?.parse().ok()?;
    let h: u32 = ppm_field(&b, &mut i)?.parse().ok()?;
    let max: u32 = ppm_field(&b, &mut i)?.parse().ok()?;
    if max != 255 {
        return None;
    }
    i += 1;
    let need = w as usize * h as usize * 3;
    if b.len() < i + need {
        return None;
    }
    Some(Img { w, h, rgb: b[i..i + need].to_vec() })
}

#[derive(Default, Clone, Copy)]
struct Tally {
    flat: u64,
    flat_err: u64,
    edge: u64,
    edge_err: u64,
    px: u64,
}

impl Tally {
    fn add(&mut self, o: Tally) {
        self.flat += o.flat;
        self.flat_err += o.flat_err;
        self.edge += o.edge;
        self.edge_err += o.edge_err;
        self.px += o.px;
    }
    fn flat_mean(&self) -> f64 {
        if self.flat == 0 {
            0.0
        } else {
            self.flat_err as f64 / self.flat as f64
        }
    }
    fn edge_mean(&self) -> f64 {
        if self.edge == 0 {
            0.0
        } else {
            self.edge_err as f64 / self.edge as f64
        }
    }
}

fn compare(a: &Img, b: &Img) -> Tally {
    let mut t = Tally::default();
    let (w, h) = (a.w.min(b.w), a.h.min(b.h));
    let at = |img: &Img, x: u32, y: u32| -> [u8; 3] {
        let i = ((y * img.w + x) * 3) as usize;
        [img.rgb[i], img.rgb[i + 1], img.rgb[i + 2]]
    };
    for y in 0..h {
        for x in 0..w {
            let pa = at(a, x, y);
            let pb = at(b, x, y);
            let mut flat = true;
            'n: for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= b.w as i32 || ny >= b.h as i32 {
                        continue;
                    }
                    if at(b, nx as u32, ny as u32) != pb {
                        flat = false;
                        break 'n;
                    }
                }
            }
            let err = (0..3)
                .map(|c| (pa[c] as i32 - pb[c] as i32).unsigned_abs() as u64)
                .sum::<u64>();
            t.px += 1;
            if flat {
                t.flat += 1;
                t.flat_err += err;
            } else {
                t.edge += 1;
                t.edge_err += err;
            }
        }
    }
    t
}

fn hex(b: &[u8; 32]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<String>()[..16].to_string()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: raster_census REFERENCE [--dpi 96] [--work DIR] [--limit N] [--quiet]");
        std::process::exit(2);
    }
    let reference = args[0].clone();
    let opt = |name: &str| -> Option<String> {
        args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
    };
    let dpi: u32 = opt("--dpi").and_then(|s| s.parse().ok()).unwrap_or(96);
    let limit: usize = opt("--limit").and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let quiet = args.iter().any(|a| a == "--quiet");
    let work = std::path::PathBuf::from(
        opt("--work").unwrap_or_else(|| "/tmp/raster-census".to_string()),
    );
    // Where to keep our own render of each fixture, so a fixture that moved can
    // be looked at pixel by pixel against the reference instead of argued about.
    let dump = opt("--dump").map(std::path::PathBuf::from);
    if std::fs::create_dir_all(&work).is_err() {
        eprintln!("cannot make {}", work.display());
        std::process::exit(2);
    }

    let mut compared = 0usize;
    let mut refused = 0usize;
    let mut ref_failed = 0usize;
    let mut total = Tally::default();
    let mut rows: BTreeMap<String, (Tally, String)> = BTreeMap::new();

    for (i, (name, bytes)) in fixtures().into_iter().take(limit).enumerate() {
        let pdf = work.join(format!("{name}.pdf"));
        if std::fs::write(&pdf, &bytes).is_err() {
            eprintln!("{name}: cannot write the fixture");
            continue;
        }
        let ours = std::panic::catch_unwind(|| {
            let path = pdf.to_str().unwrap_or("");
            std::fs::read(path)
                .map_err(|e| format!("{}: {}", path, e))
                .and_then(|bytes| {
                    let doc = fileconv::pdf_raster::Doc::open(path, &bytes)?;
                    doc.render(1, dpi, None)
                })
        });
        let ours = match ours {
            Ok(Ok((r, _))) => Img { w: r.w, h: r.h, rgb: r.rgb },
            Ok(Err(e)) => {
                refused += 1;
                if !quiet {
                    println!("{name:<18} refused by us: {e}");
                }
                continue;
            }
            Err(_) => {
                refused += 1;
                if !quiet {
                    println!("{name:<18} refused by us: panicked");
                }
                continue;
            }
        };
        if let Some(dir) = &dump {
            let _ = std::fs::create_dir_all(dir);
            let mut out = format!("P6\n{} {}\n255\n", ours.w, ours.h).into_bytes();
            out.extend_from_slice(&ours.rgb);
            let _ = std::fs::write(dir.join(format!("{name}.ppm")), out);
        }
        let hash = hex(&sigha_base::hash::sha2::sha256(&ours.rgb));
        if reference == "-" {
            compared += 1;
            rows.insert(name.clone(), (Tally::default(), hash.clone()));
            if !quiet {
                println!("{name:<18} {:>4}x{:<4} {hash}", ours.w, ours.h);
            }
            continue;
        }
        let prefix = work.join(format!("ref-{i:03}"));
        let out = std::process::Command::new(&reference)
            .args([
                "-r",
                &dpi.to_string(),
                "-f",
                "1",
                "-l",
                "1",
                "-singlefile",
            ])
            .arg(&pdf)
            .arg(&prefix)
            .output();
        let ppm = work.join(format!("ref-{i:03}.ppm"));
        let theirs = match out {
            Ok(o) if o.status.success() => read_ppm(&ppm),
            _ => None,
        };
        let theirs = match theirs {
            Some(t) => t,
            None => {
                ref_failed += 1;
                if !quiet {
                    println!("{name:<18} the reference renderer did not produce a page");
                }
                continue;
            }
        };
        let t = compare(&ours, &theirs);
        total.add(t);
        compared += 1;
        if !quiet {
            println!(
                "{name:<18} {:>4}x{:<4} vs {:>4}x{:<4} flat {:.3} edge {:.3} {hash}",
                ours.w,
                ours.h,
                theirs.w,
                theirs.h,
                t.flat_mean(),
                t.edge_mean()
            );
        }
        rows.insert(name, (t, hash));
    }

    println!(
        "files compared {} refused-by-us {} reference-failed {} of {}",
        compared,
        refused,
        ref_failed,
        fixtures().len().min(limit)
    );
    println!(
        "edge mean is agreement with the reference engine, not accuracy: it reads a 2 pixel \
         stroke 5.2% and a 0.4 pixel stroke 74% thicker than the geometry"
    );
    println!(
        "flat-interior pixels {} mean error {:.4}   edge pixels {} mean error {:.4}",
        total.flat,
        total.flat_mean(),
        total.edge,
        total.edge_mean()
    );
    let mut agg = String::new();
    for (name, (_, hash)) in &rows {
        agg.push_str(name);
        agg.push(' ');
        agg.push_str(hash);
        agg.push('\n');
    }
    println!("digest {}", hex(&sigha_base::hash::sha2::sha256(agg.as_bytes())));
    let _ = std::io::stdout().flush();
}
