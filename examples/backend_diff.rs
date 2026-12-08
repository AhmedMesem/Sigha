//! The two rasterisers on the same frame, counted.
//!
//! usage: backend_diff OUT_DIR [WxH]
//!
//! The window draws through one of two backends and the same command list goes
//! to both: the CPU backend sweeps each shape for coverage, and the Vulkan
//! backend draws the same triangles with the GPU's own rasteriser. What they
//! disagree about is therefore the rasteriser and nothing else, but only if
//! they are given the same frame - so this runs the real binary twice on the
//! `geom` scene, once pinned to each backend, and compares the two pictures it
//! writes.
//!
//! The scene is white shapes on the clear colour with no text and no image, so
//! every pixel of a frame is either the clear colour, the shape colour, or a
//! blend of the two. A blend is a pixel the shape covers part of, which is what
//! antialiasing means, and the count of them is the number this is for: a
//! rasteriser with no coverage at all has none.
//!
//! It needs a display, because the Vulkan backend needs a window to make a
//! surface. With no display it starts one itself, the same way the shot tool
//! does, and takes it down again.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = PathBuf::from(
        args.first()
            .cloned()
            .unwrap_or_else(|| "/tmp/backend-diff".to_string()),
    );
    let (w, h) = match args.get(1).and_then(|s| s.split_once('x')) {
        Some((a, b)) => (a.parse().unwrap_or(900u32), b.parse().unwrap_or(600u32)),
        None => (900, 600),
    };
    if let Err(e) = run(&dir, w, h) {
        eprintln!("backend_diff: {e}");
        std::process::exit(1);
    }
}

fn run(dir: &Path, w: u32, h: u32) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let bin = exe
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("sigha"))
        .ok_or_else(|| "no build directory above this program".to_string())?;
    if !bin.is_file() {
        return Err(format!(
            "no binary at {} - build it with `cargo build --bin sigha` first",
            bin.display()
        ));
    }
    let mut xvfb: Option<std::process::Child> = None;
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        match Command::new("Xvfb")
            .args([":99", "-screen", "0", "1280x900x24"])
            .spawn()
        {
            Ok(child) => {
                xvfb = Some(child);
                std::thread::sleep(std::time::Duration::from_secs(2));
                // SAFETY: this process sets it once, before it starts anything.
                unsafe { std::env::set_var("DISPLAY", ":99") };
            }
            Err(e) => return Err(format!("no display and Xvfb will not start: {e}")),
        }
    }
    let mut shots: Vec<(&str, PathBuf)> = Vec::new();
    let mut failed: Option<String> = None;
    for backend in ["cpu", "vulkan"] {
        let out = dir.join(format!("geom-{backend}.png"));
        let run = Command::new(&bin)
            .env("SIGHA_BACKEND", backend)
            .env("SIGHA_SCENE", "geom")
            .arg("--shot")
            .arg(&out)
            .arg("--size")
            .arg(format!("{w}x{h}"))
            .status();
        match run {
            Ok(s) if s.success() => shots.push((backend, out)),
            Ok(s) => {
                failed = Some(format!("{backend}: the binary exited {s}"));
                break;
            }
            Err(e) => {
                failed = Some(format!("cannot run {}: {e}", bin.display()));
                break;
            }
        }
    }
    if let Some(mut child) = xvfb {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(why) = failed {
        return Err(why);
    }

    let mut frames = Vec::new();
    for (name, path) in &shots {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let pix = fileconv::png_read::decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        frames.push((*name, pix.to_rgba8(), path.clone()));
    }
    let (an, a, apath) = &frames[0];
    let (bn, b, bpath) = &frames[1];
    if a.dimensions() != b.dimensions() {
        return Err(format!(
            "{} is {:?} and {} is {:?}",
            apath.display(),
            a.dimensions(),
            bpath.display(),
            b.dimensions()
        ));
    }
    let (fw, fh) = a.dimensions();
    println!("scene geom, {fw}x{fh}, white shapes on the clear colour");
    println!("  {an}:   {}", apath.display());
    println!("  {bn}: {}", bpath.display());

    // The clear colour, taken from the corner of the frame: the same in both,
    // and the value every blend on an edge sits between.
    let clear = a.get_pixel(0, 0)[0];
    let partial = |p: &fileconv::pix::Rgba8| -> (usize, Vec<u8>) {
        let mut n = 0;
        let mut seen = Vec::new();
        for y in 0..fh {
            for x in 0..fw {
                let v = p.get_pixel(x, y)[0];
                if v > clear && v < 255 {
                    n += 1;
                    seen.push(v);
                }
            }
        }
        seen.sort_unstable();
        seen.dedup();
        (n, seen)
    };
    let (pa, la) = partial(a);
    let (pb, lb) = partial(b);
    println!("clear {clear}, shape 255");
    println!("  partial pixels  {an} {pa:>7}  in {} levels, {}..{}", la.len(), la.first().copied().unwrap_or(0), la.last().copied().unwrap_or(0));
    println!("  partial pixels  {bn} {pb:>7}  in {} levels, {}..{}", lb.len(), lb.first().copied().unwrap_or(0), lb.last().copied().unwrap_or(0));

    // An optional fourth argument, `x0,y0,x1,y1`, counts the pixels inside that
    // box where the two frames differ at all and says where their mean sits.
    if let Some(r) = std::env::args().nth(3) {
        let v: Vec<u32> = r.split(',').filter_map(|s| s.parse().ok()).collect();
        if let [x0, y0, x1, y1] = v[..] {
            let (mut n, mut sx, mut sy) = (0u32, 0u64, 0u64);
            for y in y0..y1.min(fh) {
                for x in x0..x1.min(fw) {
                    let (p, q) = (a.get_pixel(x, y), b.get_pixel(x, y));
                    if (0..3).any(|i| p[i] != q[i]) {
                        n += 1;
                        sx += x as u64;
                        sy += y as u64;
                    }
                }
            }
            let m = n.max(1) as f64;
            println!("  box {r}: {n} differing, mean at ({:.1}, {:.1})", sx as f64 / m, sy as f64 / m);
        }
    }
    let (mut diff, mut gt8, mut gt32, mut gt128, mut worst) = (0usize, 0usize, 0usize, 0usize, 0i32);
    let mut rows: Vec<(u32, usize, u32)> = (0..fh).map(|y| (y, 0usize, 0u32)).collect();
    for y in 0..fh {
        for x in 0..fw {
            let (p, q) = (a.get_pixel(x, y), b.get_pixel(x, y));
            let d = (0..3).map(|i| (p[i] as i32 - q[i] as i32).abs()).max().unwrap_or(0);
            if d > 0 {
                diff += 1;
                rows[y as usize].1 += 1;
                if rows[y as usize].2 == 0 {
                    rows[y as usize].2 = x + 1;
                }
            }
            if d > 8 {
                gt8 += 1;
            }
            if d > 32 {
                gt32 += 1;
            }
            if d > 128 {
                gt128 += 1;
            }
            worst = worst.max(d);
        }
    }
    println!("  pixels differing {diff} of {}", fw * fh);
    println!("  by more than 8 {gt8}, 32 {gt32}, 128 {gt128}; worst {worst}");
    // The rows that disagree most, with the values across the edge in each
    // frame: a covered edge is a run of values between the two colours, and an
    // edge with no coverage steps straight from one to the other.
    rows.sort_by_key(|r| std::cmp::Reverse(r.1));
    for (y, n, first) in rows.iter().filter(|r| r.1 > 0).take(3) {
        let x0 = first.saturating_sub(1).min(fw.saturating_sub(7));
        let run = |p: &fileconv::pix::Rgba8| -> Vec<u8> {
            (x0..(x0 + 7).min(fw)).map(|x| p.get_pixel(x, *y)[0]).collect()
        };
        println!("  row {y}, {n} pixels differ, from x={x0}:");
        println!("    {an:<7} {:?}", run(a));
        println!("    {bn:<7} {:?}", run(b));
    }
    Ok(())
}
