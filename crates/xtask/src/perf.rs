//! The perf sweep: one command that runs a fixed corpus through a built
//! binary, writes what it measured as a baseline, and fails a later run when
//! an output changed or a row went over its budget.
//!
//! What a row pins, and why each one is here:
//!
//! - `exit` and `out_md5` are correctness. A run that got faster by writing
//!   different bytes is not a faster run.
//! - `say_md5` is the sentence the command prints on stdout, warnings and all.
//!   A conversion that starts dropping content usually keeps exiting 0 and
//!   changes only those words, so the words are pinned like the bytes are.
//! - `work_ms` and `peak_rss_kb` are the cost. A row over baseline by more
//!   than the tolerance fails.
//!
//! The numbers mean nothing on an unknown machine, so the baseline records the
//! machine: toolchain, core count, profile, and a calibration figure measured
//! by the same program on the same run. A check on a box whose calibration is
//! off by more than a quarter compares correctness only and says so out loud
//! instead of pretending the timings are comparable.
//!
//! `--self-test` is the part that has to pass before any number is believed:
//! fixed digests, the budget arithmetic on hand numbers, a corpus that
//! resolves, and a clock whose own spread is small enough to record.
//!
//! usage:
//!   cargo xtask perf --self-test
//!   cargo xtask perf --write-baseline [--profile dev|release] [--bin PATH]
//!   cargo xtask perf --check [--tolerance 0.35] [--profile dev|release] [--bin PATH]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How far over baseline a row may go before it fails.
const TOLERANCE: f64 = 0.35;
/// How far the calibration may drift before timings stop being comparable.
const CALIBRATION_SLACK: f64 = 0.25;
const POLL: Duration = Duration::from_millis(2);
/// Floors under which a ratio is noise, not a measurement. A 2 ms row that
/// becomes 4 ms is the scheduler, not a regression, and a row flagged by
/// noise teaches people to ignore the sweep.
const MS_FLOOR: f64 = 20.0;
const RSS_FLOOR_KB: f64 = 4096.0;
const BASELINE: &str = "crates/xtask/data/baseline.txt";
const CORPUS: &str = "crates/xtask/data/corpus.txt";

#[derive(Clone, PartialEq, Eq)]
struct Spec {
    input: String,
    target: String,
}

impl Spec {
    fn key(&self) -> String {
        format!("{}\t{}", self.input, self.target)
    }
}

struct Row {
    spec: Spec,
    /// (stage, microseconds) in the order the clock printed them.
    stages: Vec<(String, u64)>,
    exit: i32,
    work_ms: u64,
    peak_rss_kb: u64,
    out_bytes: u64,
    out_md5: String,
    say_md5: String,
    say: String,
}

struct Baseline {
    rows: Vec<Row>,
    calibration: f64,
    tree: String,
    profile: String,
    rustc: String,
    cpus: usize,
}

pub fn run(args: &[String]) -> i32 {
    let mut run_self_test = false;
    let mut write = false;
    let mut check = false;
    let mut tolerance = TOLERANCE;
    let mut profile = "dev".to_string();
    let mut bin: Option<PathBuf> = None;
    let mut corpus = CORPUS.to_string();

    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--self-test" => run_self_test = true,
            "--write-baseline" => write = true,
            "--check" => check = true,
            "--tolerance" => match it.next().and_then(|v| v.parse::<f64>().ok()) {
                Some(t) if (0.0..=10.0).contains(&t) => tolerance = t,
                _ => {
                    eprintln!("xtask perf: --tolerance wants a number like 0.35");
                    return 2;
                }
            },
            "--profile" => match it.next() {
                Some(p) if p == "dev" || p == "release" => profile = p.clone(),
                _ => {
                    eprintln!("xtask perf: --profile wants dev or release");
                    return 2;
                }
            },
            "--bin" => match it.next() {
                Some(p) => bin = Some(PathBuf::from(p)),
                None => {
                    eprintln!("xtask perf: --bin wants a path");
                    return 2;
                }
            },
            "--corpus" => match it.next() {
                Some(p) => corpus = p.clone(),
                None => {
                    eprintln!("xtask perf: --corpus wants a path");
                    return 2;
                }
            },
            other => {
                eprintln!("xtask perf: unknown argument `{other}`");
                return 2;
            }
        }
    }

    if !run_self_test && !write && !check {
        eprintln!("usage: cargo xtask perf --self-test");
        eprintln!("       cargo xtask perf --write-baseline [--profile dev|release] [--bin PATH]");
        eprintln!("       cargo xtask perf --check [--tolerance 0.35]");
        return 2;
    }

    let root = match crate::repo_root() {
        Some(r) => r,
        None => {
            eprintln!("xtask perf: not inside a git checkout");
            return 2;
        }
    };
    let bin = bin.unwrap_or_else(|| {
        let dir = if profile == "release" { "release" } else { "debug" };
        root.join("target").join(dir).join("sigha")
    });

    if run_self_test {
        return self_test(&root, &bin, &corpus);
    }

    let specs = match load_corpus(&root, &corpus) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("xtask perf: {e}");
            return 2;
        }
    };
    if !bin.exists() {
        eprintln!(
            "xtask perf: {} does not exist. Build it first: cargo build -p sigha-cli",
            bin.display()
        );
        return 2;
    }

    let calibration = calibrate();
    let mut rows = Vec::new();
    for (i, spec) in specs.iter().enumerate() {
        match measure(&bin, &root, spec, i) {
            Ok(r) => rows.push(r),
            Err(e) => {
                eprintln!("xtask perf: {e}");
                return 2;
            }
        }
    }

    let tree = git_short(&root);
    let rustc = toolchain();
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);

    if write {
        let path = root.join(BASELINE);
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut text = String::new();
        text.push_str("# sigha perf baseline: written by `cargo xtask perf --write-baseline`\n");
        text.push_str("# A number here is worth what its machine line says it is worth.\n");
        text.push_str(&format!("# tree: {tree}\n"));
        text.push_str(&format!("# profile: {profile}\n"));
        text.push_str(&format!("# rustc: {rustc}\n"));
        text.push_str(&format!("# cpus: {cpus}\n"));
        text.push_str(&format!("# calibration_mb_s: {calibration:.1}\n"));
        text.push_str(&format!("# corpus_md5: {}\n", corpus_md5(&specs)));
        text.push_str("# exit\twork_ms\tpeak_rss_kb\tout_bytes\tout_md5\tsay_md5\tstages\n");
        for r in &rows {
            text.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                r.spec.key(),
                r.exit,
                r.work_ms,
                r.peak_rss_kb,
                r.out_bytes,
                r.out_md5,
                r.say_md5,
                stages_field(&r.stages)
            ));
        }
        if let Err(e) = std::fs::write(&path, text) {
            eprintln!("xtask perf: writing {}: {e}", path.display());
            return 2;
        }
        println!(
            "xtask perf: wrote {} rows to {} on {tree}, {profile}, {rustc}, {cpus} cpu(s), calibration {calibration:.0} MB/s",
            rows.len(),
            path.display()
        );
        return 0;
    }

    let base = match read_baseline(&root.join(BASELINE)) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("xtask perf: {e}");
            return 2;
        }
    };
    compare(&base, &rows, calibration, tolerance, &profile)
}

fn load_corpus(root: &Path, rel: &str) -> Result<Vec<Spec>, String> {
    let path = root.join(rel);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("reading {}: {e}", path.display()))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(input), Some(target), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!(
                "{}:{}: a corpus line is `<input>\\t<target>`",
                path.display(),
                n + 1
            ));
        };
        let input = input.trim().to_string();
        let target = target.trim().to_string();
        if input.is_empty() || target.is_empty() {
            return Err(format!("{}:{}: empty input or target", path.display(), n + 1));
        }
        if !root.join(&input).is_file() {
            return Err(format!("{}:{}: no such input: {input}", path.display(), n + 1));
        }
        out.push(Spec { input, target });
    }
    if out.is_empty() {
        return Err(format!("{}: no rows", path.display()));
    }
    Ok(out)
}

fn measure(bin: &Path, root: &Path, spec: &Spec, index: usize) -> Result<Row, String> {
    let input = root.join(&spec.input);
    let stem = Path::new(&spec.input)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "input".to_string());
    let out_dir = root.join("target").join("perf-out");
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("creating {}: {e}", out_dir.display()))?;
    let out = out_dir.join(format!("{index:02}-{stem}.{}", spec.target));
    let _ = std::fs::remove_file(&out);

    let started = Instant::now();
    let mut child = Command::new(bin)
        .arg(&input)
        .arg(&out)
        .current_dir(root)
        .env("SIGHA_STAGE_LOG", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("running {}: {e}", bin.display()))?;
    let pid = child.id();
    let mut stdout = child.stdout.take().ok_or("no stdout pipe")?;
    let mut stderr = child.stderr.take().ok_or("no stderr pipe")?;
    let said = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = stdout.read_to_end(&mut v);
        v
    });
    let complained = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = stderr.read_to_end(&mut v);
        v
    });

    let mut peak = 0u64;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {}
            Err(e) => return Err(format!("waiting for {}: {e}", input.display())),
        }
        if let Some(kb) = vmhwm(pid) {
            peak = peak.max(kb);
        }
        std::thread::sleep(POLL);
    };
    let work_ms = started.elapsed().as_millis() as u64;
    let said = said.join().unwrap_or_default();
    let complained = complained.join().unwrap_or_default();
    let stages = parse_stages(&String::from_utf8_lossy(&complained));

    let bytes = std::fs::read(&out).unwrap_or_default();
    let say = normalize_say(String::from_utf8_lossy(&said).trim(), &input, &out);
    Ok(Row {
        spec: spec.clone(),
        stages,
        exit: status.code().unwrap_or(-1),
        work_ms,
        peak_rss_kb: peak,
        out_bytes: bytes.len() as u64,
        out_md5: md5_hex(&bytes),
        say_md5: md5_hex(say.as_bytes()),
        say,
    })
}

/// The stage clock's lines, in the order they were printed.
///
/// One line is `stage<TAB>name<TAB>since_previous_us<TAB>since_start_us`; the
/// third field is what a row pins, because it is the phase's own cost. Anything
/// on stderr that is not one of these lines (the font lines, a reader's note)
/// is not a stage and is skipped.
fn parse_stages(stderr: &str) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = Vec::new();
    for line in stderr.lines() {
        let mut f = line.split('\t');
        if f.next() != Some("stage") {
            continue;
        }
        let (Some(name), Some(us)) = (f.next(), f.next()) else { continue };
        if let Ok(us) = us.parse::<u64>() {
            out.push((name.to_string(), us));
        }
    }
    out
}

fn stages_field(stages: &[(String, u64)]) -> String {
    stages
        .iter()
        .map(|(n, us)| format!("{n}:{us}"))
        .collect::<Vec<_>>()
        .join(";")
}

fn parse_stages_field(field: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for part in field.split(';').filter(|p| !p.is_empty()) {
        let mut it = part.splitn(2, ':');
        let (Some(n), Some(us)) = (it.next(), it.next()) else { continue };
        if let Ok(us) = us.parse::<u64>() {
            out.push((n.to_string(), us));
        }
    }
    out
}

/// The sentence with this checkout's own paths taken out, so the same
/// conversion in another directory is the same sentence. What is left is what
/// the words say, which is the thing being pinned.
fn normalize_say(say: &str, input: &Path, out: &Path) -> String {
    let mut s = say.replace(&out.display().to_string(), "<output>");
    s = s.replace(&input.display().to_string(), "<input>");
    s
}

/// The high-water mark the kernel keeps for a live process, in KiB.
///
/// Polled rather than asked for once, because a process that has exited has no
/// `/proc` entry left. The figure is therefore a lower bound on the true peak:
/// it misses at most the last poll interval. Every row in a baseline is
/// measured the same way, so a comparison is still a comparison.
fn vmhwm(pid: u32) -> Option<u64> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

fn md5_hex(bytes: &[u8]) -> String {
    let digest = sigha_base::hash::md5::md5(bytes);
    let mut s = String::with_capacity(32);
    for b in digest {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Memory throughput in MiB/s: three copies of a 64 MiB buffer, counted as a
/// read and a write each. It exists so a baseline can say what machine made
/// it, not so anyone can compare it to a datasheet.
fn calibrate() -> f64 {
    const N: usize = 64 * 1024 * 1024;
    let src = vec![0xA5u8; N];
    let mut dst = vec![0u8; N];
    let started = Instant::now();
    for _ in 0..3 {
        dst.copy_from_slice(&src);
    }
    let secs = started.elapsed().as_secs_f64().max(1e-9);
    let checksum = dst.iter().step_by(4096).fold(0u64, |a, &b| a.wrapping_add(b as u64));
    std::hint::black_box(checksum);
    (3.0 * 2.0 * N as f64) / secs / (1024.0 * 1024.0)
}

fn git_short(root: &Path) -> String {
    Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

fn toolchain() -> String {
    Command::new("rustc")
        .arg("-V")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "rustc unknown".to_string())
}

fn corpus_md5(specs: &[Spec]) -> String {
    let mut text = String::new();
    for s in specs {
        text.push_str(&s.key());
        text.push('\n');
    }
    md5_hex(text.as_bytes())
}

fn read_baseline(path: &Path) -> Result<Baseline, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("reading {}: {e}. Write one first: cargo xtask perf --write-baseline", path.display()))?;
    let mut rows = Vec::new();
    let mut calibration = 0.0;
    let mut tree = String::new();
    let mut profile = String::new();
    let mut rustc = String::new();
    let mut cpus = 0usize;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("# ") {
            let mut it = rest.splitn(2, ':');
            let (Some(k), Some(v)) = (it.next(), it.next()) else { continue };
            let v = v.trim().to_string();
            match k.trim() {
                "calibration_mb_s" => calibration = v.parse().unwrap_or(0.0),
                "tree" => tree = v,
                "profile" => profile = v,
                "rustc" => rustc = v,
                "cpus" => cpus = v.parse().unwrap_or(0),
                _ => {}
            }
            continue;
        }
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 7 {
            return Err(format!("{}: a row is 7 tab-separated fields", path.display()));
        }
        rows.push(Row {
            spec: Spec { input: f[0].to_string(), target: f[1].to_string() },
            exit: f[2].parse().unwrap_or(-1),
            work_ms: f[3].parse().unwrap_or(0),
            peak_rss_kb: f[4].parse().unwrap_or(0),
            out_bytes: f[5].parse().unwrap_or(0),
            out_md5: f[6].to_string(),
            say_md5: f[7.min(f.len() - 1)].to_string(),
            say: String::new(),
            stages: f.get(8).map(|s| parse_stages_field(s)).unwrap_or_default(),
        });
    }
    if rows.is_empty() {
        return Err(format!("{}: no rows", path.display()));
    }
    Ok(Baseline { rows, calibration, tree, profile, rustc, cpus })
}

fn over_budget(base: u64, got: u64, tolerance: f64, floor: f64) -> bool {
    let allowed = (base as f64 * tolerance).max(floor);
    got as f64 > base as f64 + allowed
}

fn compare(base: &Baseline, rows: &[Row], calibration: f64, tolerance: f64, profile: &str) -> i32 {
    let mut failures = 0usize;
    let drift = if base.calibration > 0.0 {
        (calibration - base.calibration).abs() / base.calibration
    } else {
        1.0
    };
    let timings_compare = drift <= CALIBRATION_SLACK;
    println!(
        "xtask perf: baseline from {} ({} cpu(s), {}, {}), this box {} cpu(s), calibration {:.0} MB/s vs {:.0} MB/s ({:+.0}%)",
        if base.tree.is_empty() { "an unrecorded tree" } else { base.tree.as_str() },
        base.cpus,
        base.profile,
        base.rustc,
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0),
        calibration,
        base.calibration,
        drift * 100.0
    );
    if !timings_compare {
        println!(
            "xtask perf: the two machines are more than {:.0}% apart on calibration, so timings are not compared; correctness is",
            CALIBRATION_SLACK * 100.0
        );
    }
    if !base.profile.is_empty() && base.profile != profile {
        println!(
            "xtask perf: baseline was written with the {} profile and this run used {profile}; a timing comparison across profiles is meaningless",
            base.profile
        );
    }

    for row in rows {
        let Some(old) = base.rows.iter().find(|b| b.spec == row.spec) else {
            failures += 1;
            println!("  {}: not in the baseline", row.spec.key().replace('\t', " -> "));
            continue;
        };
        let mut problems: Vec<String> = Vec::new();
        if row.exit != old.exit {
            problems.push(format!("exit {} -> {}", old.exit, row.exit));
        }
        if row.out_md5 != old.out_md5 {
            problems.push(format!(
                "output changed: {} -> {} bytes, md5 {} -> {}",
                old.out_bytes, row.out_bytes, old.out_md5, row.out_md5
            ));
        }
        if row.say_md5 != old.say_md5 {
            problems.push(format!("the words it says changed: `{}`", row.say));
        }
        if timings_compare && over_budget(old.work_ms, row.work_ms, tolerance, MS_FLOOR) {
            problems.push(format!(
                "work {} ms over baseline {} ms by {:.0}% (tolerance {:.0}%)",
                row.work_ms,
                old.work_ms,
                if old.work_ms == 0 { 0.0 } else { (row.work_ms as f64 / old.work_ms as f64 - 1.0) * 100.0 },
                tolerance * 100.0
            ));
        }
        if timings_compare && over_budget(old.peak_rss_kb, row.peak_rss_kb, tolerance, RSS_FLOOR_KB) {
            problems.push(format!(
                "peak RSS {} KiB over baseline {} KiB by {:.0}%",
                row.peak_rss_kb,
                old.peak_rss_kb,
                if old.peak_rss_kb == 0 { 0.0 } else { (row.peak_rss_kb as f64 / old.peak_rss_kb as f64 - 1.0) * 100.0 }
            ));
        }
        if timings_compare {
            for (name, us) in &row.stages {
                let Some((_, base_us)) = old.stages.iter().find(|(n, _)| n == name) else { continue };
                if over_budget(*base_us / 1000, us / 1000, tolerance, MS_FLOOR) {
                    problems.push(format!(
                        "stage {name} {} ms over baseline {} ms by {:.0}%",
                        us / 1000,
                        base_us / 1000,
                        if *base_us == 0 { 0.0 } else { (*us as f64 / *base_us as f64 - 1.0) * 100.0 }
                    ));
                }
            }
        }
        if !problems.is_empty() {
            failures += 1;
            println!("  {} -> {}: {}", row.spec.input, row.spec.target, problems.join("; "));
        }
    }
    for old in &base.rows {
        if !rows.iter().any(|r| r.spec == old.spec) {
            println!(
                "  {} -> {}: in the baseline, not in this corpus (removed rows are fine; say so in the commit)",
                old.spec.input, old.spec.target
            );
        }
    }
    for row in rows {
        if row.stages.is_empty() {
            continue;
        }
        let parts: Vec<String> = row
            .stages
            .iter()
            .map(|(n, us)| format!("{n} {:.1}", *us as f64 / 1000.0))
            .collect();
        println!(
            "  {} -> {}: total {} ms | {}",
            row.spec.input,
            row.spec.target,
            row.work_ms,
            parts.join(" | ")
        );
    }
    if failures > 0 {
        println!("xtask perf: {} of {} rows failed", failures, rows.len());
        return 1;
    }
    println!("xtask perf: {} rows ok", rows.len());
    0
}

fn self_test(root: &Path, bin: &Path, corpus: &str) -> i32 {
    let mut failed = 0usize;
    let mut check = |what: &str, ok: bool, detail: String| {
        if ok {
            println!("ok   {what}: {detail}");
        } else {
            failed += 1;
            println!("FAIL {what}: {detail}");
        }
    };

    check(
        "md5 of nothing",
        md5_hex(b"") == "d41d8cd98f00b204e9800998ecf8427e",
        md5_hex(b""),
    );
    check(
        "md5 of abc",
        md5_hex(b"abc") == "900150983cd24fb0d6963f7d28e17f72",
        md5_hex(b"abc"),
    );

    let mut a = vec![7u8; 4096];
    let b = a.clone();
    check("identical buffers agree", md5_hex(&a) == md5_hex(&b), "4096 bytes".to_string());
    a[2047] ^= 1;
    check("one flipped bit shows", md5_hex(&a) != md5_hex(&b), "byte 2047 ^ 1".to_string());

    check(
        "budget: a row at the tolerance passes",
        !over_budget(1000, 1350, 0.35, MS_FLOOR),
        "base 1000, got 1350, tolerance 0.35".to_string(),
    );
    check(
        "budget: a row over it fails",
        over_budget(1000, 1351, 0.35, MS_FLOOR),
        "base 1000, got 1351, tolerance 0.35".to_string(),
    );
    check(
        "budget: a row under the floor is not flagged by noise",
        !over_budget(2, 9, 0.35, MS_FLOOR),
        "base 2 ms, got 9 ms, floor 20 ms".to_string(),
    );
    check(
        "budget: a zero baseline only fails past the floor",
        !over_budget(0, 19, 0.35, MS_FLOOR) && over_budget(0, 21, 0.35, MS_FLOOR),
        "base 0, floor 20 ms".to_string(),
    );

    let sample = "sigha: Latin face = x\nstage\tparse\t1200\t1500\nstage\traster\t40000\t41500\n";
    let parsed = parse_stages(sample);
    check(
        "the stage log parses and skips what is not a stage",
        parsed.len() == 2 && parsed[1].0 == "raster" && parsed[1].1 == 40_000,
        format!("{parsed:?}"),
    );

    let runs: Vec<f64> = (0..3).map(|_| calibrate()).collect();
    let median = {
        let mut s = runs.clone();
        s.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        s[1]
    };
    let spread = (runs.iter().cloned().fold(f64::MIN, f64::max)
        - runs.iter().cloned().fold(f64::MAX, f64::min))
        / median.max(1e-9);
    check(
        "the clock on this box is steady enough to record",
        spread <= 0.5,
        format!("three calibration runs {:.0}/{:.0}/{:.0} MB/s, spread {:.0}%", runs[0], runs[1], runs[2], spread * 100.0),
    );

    match load_corpus(root, corpus) {
        Ok(specs) => {
            check("the corpus parses and resolves", true, format!("{} rows", specs.len()));
        }
        Err(e) => check("the corpus parses and resolves", false, e),
    }
    check(
        "the binary to sweep exists",
        bin.exists(),
        bin.display().to_string(),
    );

    if failed > 0 {
        println!("xtask perf: {failed} self-test checks failed, so no number from this box is worth recording yet");
        return 1;
    }
    println!("xtask perf: self-test passed; the numbers this box writes mean something");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clock's own lines, with the font lines the binary prints beside
    /// them. Only the stage lines are stages; everything else on stderr is
    /// somebody talking to a person.
    #[test]
    fn the_stage_log_keeps_stages_and_skips_everything_else() {
        let stderr = "sigha: Latin face = /x/LiberationSans-Regular.ttf (from the tree; weight 400)\n\
                      stage\tstart\t0\t0\n\
                      stage\tpage.draw\t525500\t526000\n\
                      sigha: pdf: font 4 drawn by CID\n\
                      stage\traster.clip\t469900\t470000\n";
        let stages = parse_stages(stderr);
        let names: Vec<&str> = stages.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["start", "page.draw", "raster.clip"]);
        assert_eq!(stages[1].1, 525_500);
        assert_eq!(stages[2].1, 469_900);
    }

    /// A line that starts like a stage but is not one is dropped, not filled
    /// in with a guess: a stage with a made-up duration would be pinned.
    #[test]
    fn a_malformed_stage_line_is_skipped_rather_than_guessed() {
        let stderr = "stage\tonly_a_name\n\
                      stage\tno_number\tabc\t1\n\
                      stagex\tnot_a_stage\t5\t5\n\
                      stage\tgood\t7\t7\n";
        let stages = parse_stages(stderr);
        assert_eq!(stages, vec![("good".to_string(), 7u64)]);
    }

    /// The baseline stores stages as one tab field, so the field and the list
    /// have to be the same thing written two ways.
    #[test]
    fn the_stage_field_round_trips() {
        let stages = vec![
            ("page.draw".to_string(), 525_500u64),
            ("raster.clip".to_string(), 469_900u64),
        ];
        let field = stages_field(&stages);
        assert_eq!(field, "page.draw:525500;raster.clip:469900");
        assert_eq!(parse_stages_field(&field), stages);
        assert!(parse_stages_field("").is_empty());
    }

    /// A row under the floor is not a regression, and one past it is.
    #[test]
    fn the_floor_is_what_keeps_noise_out_of_the_pin() {
        assert!(!over_budget(2, 9, 0.35, MS_FLOOR));
        assert!(over_budget(2, 30, 0.35, MS_FLOOR));
        assert!(!over_budget(1000, 1350, 0.35, MS_FLOOR));
        assert!(over_budget(1000, 1351, 0.35, MS_FLOOR));
    }
}
