//! The fuzz harness for Sigha's readers.
//!
//! Five jobs, one binary:
//!
//!   run         mutate the seed corpus and drive one target, several inputs per
//!               child process, with a deadline on each; every break leaves its
//!               exact bytes on disk
//!   canary      prove the machinery: a planted panic, a planted hang, and a
//!               target that never breaks, each checked end to end
//!   replay      run one saved input through the same child path
//!   exec        the child: one input from a file, one line of output
//!   exec-batch  the child: a range of inputs from the seed corpus, one line
//!               each, so the parent can time every one of them
//!
//! No crate: the PRNG and mutator are in `mutate`, content addressing is
//! sigha-base's own sha256, and the isolation is the operating system's own
//! process boundary. A panic, a hang or an abort in a reader kills the child;
//! the runner reads the bytes that did it and carries on, so a finding is a file
//! on disk, not a stack trace someone has to re-derive.
//!
//! Batching is what makes the throughput real: a spawn is milliseconds and a
//! reader call is microseconds, so a child takes a range of inputs and prints
//! one line per input. The line is the parent's per-input deadline and its
//! per-input result at the same time. Before each call the child writes the
//! input to `work/current.bin`, so a child that is killed mid-call still leaves
//! the bytes that were in flight.

mod mutate;
mod target;

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

const PANIC_EXIT: i32 = 101;

struct Opts {
    target: String,
    seed: u64,
    iters: u64,
    batch: u64,
    timeout_ms: u64,
    limit: usize,
    out: PathBuf,
    file: Option<PathBuf>,
    start: u64,
    count: u64,
    in_flight: u64,
    keep_going: bool,
}

impl Default for Opts {
    fn default() -> Opts {
        Opts {
            target: String::new(),
            seed: 1,
            iters: 1000,
            batch: 500,
            timeout_ms: 2000,
            limit: 1 << 20,
            out: PathBuf::from("target/fuzz"),
            file: None,
            start: 0,
            count: 0,
            in_flight: 1,
            keep_going: false,
        }
    }
}

fn take(args: &[String], i: &mut usize) -> String {
    *i += 1;
    args.get(*i).cloned().unwrap_or_default()
}

fn usage() {
    eprintln!("usage:");
    eprintln!("  sigha-fuzz run        --target NAME [--iters N] [--batch K] [--seed S] [--timeout-ms T] [--limit L] [--in-flight K] [--out DIR] [--keep-going]");
    eprintln!("  sigha-fuzz canary     [--iters N] [--batch K] [--timeout-ms T] [--out DIR]");
    eprintln!("  sigha-fuzz replay     --target NAME --file INPUT.bin [--timeout-ms T]");
    eprintln!("  sigha-fuzz exec       --target NAME --file INPUT.bin [--limit L]");
    eprintln!("  sigha-fuzz exec-batch --target NAME --seed S --start I --count K --limit L [--in-flight K] --out DIR");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
        std::process::exit(2);
    }
    let mode = args[0].clone();
    let mut o = Opts::default();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--target" => o.target = take(&args, &mut i),
            "--seed" => o.seed = take(&args, &mut i).parse().unwrap_or(1),
            "--iters" => o.iters = take(&args, &mut i).parse().unwrap_or(1000),
            "--batch" => o.batch = take(&args, &mut i).parse().unwrap_or(500),
            "--timeout-ms" => o.timeout_ms = take(&args, &mut i).parse().unwrap_or(2000),
            "--limit" => o.limit = take(&args, &mut i).parse().unwrap_or(1 << 20),
            "--out" => o.out = PathBuf::from(take(&args, &mut i)),
            "--file" => o.file = Some(PathBuf::from(take(&args, &mut i))),
            "--start" => o.start = take(&args, &mut i).parse().unwrap_or(0),
            "--count" => o.count = take(&args, &mut i).parse().unwrap_or(0),
            "--in-flight" => o.in_flight = take(&args, &mut i).parse().unwrap_or(1),
            "--keep-going" => o.keep_going = true,
            other => {
                eprintln!("unknown option {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    // A deadline short enough to catch a slow input instead of a stopped one
    // would report a clean input as a hang, and a canary that cannot tell those
    // apart is worse than none.
    if o.timeout_ms < 50 {
        eprintln!("--timeout-ms {} is below 50: a slow input would be called a hang", o.timeout_ms);
        std::process::exit(2);
    }
    let code = match mode.as_str() {
        "run" => run(&o),
        "canary" => canary(&o),
        "replay" => replay(&o),
        "exec" => exec(&o),
        "exec-batch" => exec_batch(&o),
        _ => {
            usage();
            2
        }
    };
    std::process::exit(code);
}

// ---- the children ----------------------------------------------------------

fn panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic with no message".to_string()
        };
        // One line, and the same shape a clean result takes, so the parent has
        // one parser for both.
        println!("R PANIC {loc} {msg}");
    }));
}

fn resolve(o: &Opts) -> Option<&'static target::Target> {
    match target::find(&o.target) {
        Some(t) => Some(t),
        None => {
            eprintln!("unknown target {}", o.target);
            None
        }
    }
}

/// One input, one line: `R ok n`, `R refused why`, or `R PANIC file:line`. The
/// exit code carries the class too, so a signal stays distinguishable.
fn exec(o: &Opts) -> i32 {
    let Some(t) = resolve(o) else { return 2 };
    let Some(path) = &o.file else {
        eprintln!("exec needs --file");
        return 2;
    };
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("read {}: {e}", path.display());
            return 2;
        }
    };
    panic_hook();
    match std::panic::catch_unwind(|| (t.run)(&bytes, o.limit)) {
        Ok(target::Outcome::Ok(n)) => {
            println!("R ok {n}");
            0
        }
        Ok(target::Outcome::Refused(why)) => {
            println!("R refused {why}");
            0
        }
        Err(_) => PANIC_EXIT,
    }
}

/// A range of inputs from the seed corpus. The input is on disk before the call
/// it belongs to, and a line leaves the child after the call returns, so the
/// parent can tell a slow input from a stopped one and name the exact one.
fn exec_batch(o: &Opts) -> i32 {
    let Some(t) = resolve(o) else { return 2 };
    let seeds = (t.seeds)();
    let work = o.out.join("work");
    let _ = fs::create_dir_all(&work);
    let cur = work.join("current.bin");
    let tmp = work.join("current.tmp");
    panic_hook();
    for k in 0..o.count {
        let i = o.start + k;
        let bytes = mutate::input(o.seed, i, &seeds);
        if o.in_flight > 0 && i.is_multiple_of(o.in_flight) {
            let _ = fs::write(&tmp, &bytes);
            let _ = fs::rename(&tmp, &cur);
        }
        match std::panic::catch_unwind(|| (t.run)(&bytes, o.limit)) {
            Ok(target::Outcome::Ok(n)) => println!("R ok {n}"),
            Ok(target::Outcome::Refused(why)) => println!("R refused {why}"),
            Err(_) => return PANIC_EXIT,
        }
    }
    println!("DONE {}", o.count);
    0
}

// ---- the runner ------------------------------------------------------------

fn is_break(class: &str) -> bool {
    class != "ok" && class != "refused"
}

struct Batch {
    /// One (class, detail) per input that reported, in order.
    lines: Vec<(String, String)>,
    /// The child stopped answering and was killed at the deadline.
    hung: bool,
    /// The child died without a line: a signal, or an exit of its own.
    died: String,
}

fn split_line(line: &str) -> (String, String) {
    let rest = line.strip_prefix("R ").unwrap_or(line);
    match rest.split_once(' ') {
        Some((c, d)) => (c.to_string(), d.to_string()),
        None => (rest.to_string(), String::new()),
    }
}

/// One batch of cases to run: what to run, and the window of inputs it covers.
struct BatchJob<'a> {
    exe: &'a Path,
    tname: &'a str,
    seed: u64,
    start: u64,
    count: u64,
    limit: usize,
    timeout_ms: u64,
    in_flight: u64,
    work: &'a Path,
}

fn run_batch(job: BatchJob<'_>) -> Batch {
    let BatchJob { exe, tname, seed, start, count, limit, timeout_ms, in_flight, work } = job;
    let mut child = match Command::new(exe)
        .arg("exec-batch")
        .arg("--target")
        .arg(tname)
        .arg("--seed")
        .arg(seed.to_string())
        .arg("--start")
        .arg(start.to_string())
        .arg("--count")
        .arg(count.to_string())
        .arg("--limit")
        .arg(limit.to_string())
        .arg("--in-flight")
        .arg(in_flight.to_string())
        .arg("--out")
        .arg(work.parent().unwrap_or(work))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            return Batch { lines: Vec::new(), hung: false, died: format!("spawn failed: {e}") };
        }
    };
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut rdr = BufReader::new(out);
            let mut line = String::new();
            loop {
                line.clear();
                match rdr.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        let l = line.trim_end().to_string();
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
    }
    let mut lines = Vec::new();
    let mut hung = false;
    let mut died = String::new();
    for _ in 0..count {
        match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
            Ok(l) => {
                if l.starts_with("DONE") {
                    break;
                }
                let (class, detail) = split_line(&l);
                let stop = is_break(&class);
                lines.push((class, detail));
                if stop {
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                hung = true;
                let _ = child.kill();
                break;
            }
            Err(RecvTimeoutError::Disconnected) => {
                died = "the child ended without a line".to_string();
                break;
            }
        }
    }
    let status = child.wait().ok();
    if died.is_empty()
        && let Some(s) = &status
        && s.code().is_none()
    {
        died = format!("killed by {}", signal_of(s));
    }
    Batch { lines, hung, died }
}

#[cfg(unix)]
fn signal_of(s: &std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match s.signal() {
        Some(n) => format!("signal {n}"),
        None => "no exit code".to_string(),
    }
}

#[cfg(not(unix))]
fn signal_of(_s: &std::process::ExitStatus) -> String {
    "no exit code".to_string()
}

struct Finding {
    class: String,
    detail: String,
    bytes: Vec<u8>,
    iteration: u64,
    bin: PathBuf,
    text: PathBuf,
}

struct Stats {
    secs: f64,
    counts: BTreeMap<String, u64>,
}

fn search(o: &Opts, tname: &str, iters: u64) -> (Stats, Option<Finding>) {
    let Some(t) = target::find(tname) else {
        eprintln!("unknown target {tname}");
        std::process::exit(2);
    };
    let seeds = (t.seeds)();
    let work = o.out.join("work");
    let findings = o.out.join("findings").join(tname);
    let _ = fs::create_dir_all(&work);
    let _ = fs::create_dir_all(&findings);
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("sigha-fuzz"));
    let cur = work.join("current.bin");
    let batch = o.batch.max(1);

    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut found: Option<Finding> = None;
    let started = Instant::now();
    let mut i = 0;
    'outer: while i < iters {
        let n = batch.min(iters - i);
        let b = run_batch(BatchJob {
            exe: &exe,
            tname,
            seed: o.seed,
            start: i,
            count: n,
            limit: o.limit,
            timeout_ms: o.timeout_ms,
            in_flight: o.in_flight,
            work: &work,
        });
        for (k, (class, detail)) in b.lines.iter().enumerate() {
            let idx = i + k as u64;
            *counts.entry(class.clone()).or_insert(0) += 1;
            if is_break(class) {
                let bytes = mutate::input(o.seed, idx, &seeds);
                let (bin, text) = save_finding(FindingSite {
                    dir: &findings,
                    tname,
                    class,
                    bytes: &bytes,
                    detail,
                    o,
                    iteration: idx,
                    current: &cur,
                });
                println!(
                    "FINDING {class} at input {idx} ({} bytes, sha256 {}) -> {}",
                    bytes.len(),
                    sha256_hex(&bytes),
                    bin.display()
                );
                println!("  {detail}");
                found = Some(Finding { class: class.clone(), detail: detail.clone(), bytes, iteration: idx, bin, text });
                if !o.keep_going {
                    break 'outer;
                }
            }
        }
        // A child that stopped answering, or died without a line: the input in
        // flight is the one after the last line it sent.
        if b.hung || !b.died.is_empty() {
            let idx = i + b.lines.len() as u64;
            let (class, detail) = if b.hung {
                ("HANG".to_string(), format!("no result within {} ms; child killed", o.timeout_ms))
            } else {
                ("SIGNAL".to_string(), b.died.clone())
            };
            *counts.entry(class.clone()).or_insert(0) += 1;
            let bytes = mutate::input(o.seed, idx, &seeds);
            let (bin, text) = save_finding(FindingSite {
                dir: &findings,
                tname,
                class: &class,
                bytes: &bytes,
                detail: &detail,
                o,
                iteration: idx,
                current: &cur,
            });
            println!(
                "FINDING {class} at input {idx} ({} bytes, sha256 {}) -> {}",
                bytes.len(),
                sha256_hex(&bytes),
                bin.display()
            );
            println!("  {detail}");
            found = Some(Finding { class, detail, bytes, iteration: idx, bin, text });
            if !o.keep_going {
                break;
            }
        }
        i += n;
    }
    let secs = started.elapsed().as_secs_f64();
    (Stats { secs, counts }, found)
}

/// One finding to write down: what failed, on which bytes, and where the batch's in-flight
/// copy is so the sidecar can say whether it agrees.
struct FindingSite<'a> {
    dir: &'a Path,
    tname: &'a str,
    class: &'a str,
    bytes: &'a [u8],
    detail: &'a str,
    o: &'a Opts,
    iteration: u64,
    current: &'a Path,
}

fn save_finding(site: FindingSite<'_>) -> (PathBuf, PathBuf) {
    let FindingSite { dir, tname, class, bytes, detail, o, iteration, current } = site;
    let h = sha256_hex(bytes);
    let bin = dir.join(format!("{h}.bin"));
    let text = dir.join(format!("{h}.txt"));
    let _ = fs::write(&bin, bytes);
    // The child wrote the input to disk before the call it belongs to. If that
    // copy disagrees with the bytes this finding names, the harness is wrong and
    // the sidecar says so instead of hiding it.
    let agreement = if o.in_flight == 0 {
        "not written (--in-flight 0): the bytes are rebuilt from seed and iteration".to_string()
    } else {
        let inflight = fs::read(current).unwrap_or_default();
        if inflight == bytes {
            "same as the bytes in flight".to_string()
        } else {
            format!("DIFFERS from the bytes in flight ({} bytes, sha256 {})", inflight.len(), sha256_hex(&inflight))
        }
    };
    let body = format!(
        "target      {tname}\n\
         class       {class}\n\
         input       {} bytes, sha256 {h}\n\
         seed        {}\n\
         iteration   {iteration}\n\
         status      {detail}\n\
         in flight   {agreement}\n\
         first bytes {}\n\
         replay      cargo run -q -p sigha-fuzz -- replay --target {tname} --file {}\n",
        bytes.len(),
        o.seed,
        hex(&bytes[..bytes.len().min(64)]),
        bin.display()
    );
    let _ = fs::write(&text, body);
    (bin, text)
}

fn run(o: &Opts) -> i32 {
    if o.target.is_empty() {
        eprintln!("run needs --target");
        return 2;
    }
    let (stats, found) = search(o, &o.target, o.iters);
    let ok = *stats.counts.get("ok").unwrap_or(&0);
    let refused = *stats.counts.get("refused").unwrap_or(&0);
    let breaks: u64 = stats.counts.iter().filter(|(k, _)| is_break(k)).map(|(_, v)| *v).sum();
    println!(
        "{}: {} inputs in {:.2}s = {:.0}/s (ok {ok}, refused {refused}, breaks {breaks})",
        o.target,
        o.iters,
        stats.secs,
        o.iters as f64 / stats.secs.max(1e-9)
    );
    for (k, v) in &stats.counts {
        if is_break(k) {
            println!("  {k} {v}");
        }
    }
    match found {
        Some(f) => {
            println!("  {}: {}", f.class, f.detail);
            println!("reproducer {} ({})", f.bin.display(), f.text.display());
            1
        }
        None => 0,
    }
}

/// One input through one child, with a deadline. A hang cannot take the caller
/// with it, which is why replay goes through here rather than in this process.
fn one_child(exe: &Path, tname: &str, file: &Path, limit: usize, timeout_ms: u64) -> (String, String) {
    let mut child = match Command::new(exe)
        .arg("exec")
        .arg("--target")
        .arg(tname)
        .arg("--file")
        .arg(file)
        .arg("--limit")
        .arg(limit.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return ("spawn-failed".to_string(), e.to_string()),
    };
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut hung = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) => {
                if Instant::now() >= deadline {
                    hung = true;
                    let _ = child.kill();
                    break child.wait().ok();
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => {
                let _ = child.kill();
                return ("wait-failed".to_string(), e.to_string());
            }
        }
    };
    let mut out = String::new();
    if let Some(mut so) = child.stdout.take() {
        use std::io::Read;
        let _ = so.read_to_string(&mut out);
    }
    if hung {
        return ("HANG".to_string(), format!("no result within {timeout_ms} ms; killed"));
    }
    match status {
        Some(s) => {
            if s.code().is_none() {
                return ("SIGNAL".to_string(), format!("killed by {}", signal_of(&s)));
            }
            let (c, d) = split_line(out.trim_end());
            let c = if c.is_empty() { "exit".to_string() } else { c };
            (c, d)
        }
        None => ("unknown".to_string(), String::new()),
    }
}

fn replay(o: &Opts) -> i32 {
    let (Some(t), Some(path)) = (target::find(&o.target), o.file.as_ref()) else {
        eprintln!("replay needs --target and --file");
        return 2;
    };
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("read {}: {e}", path.display());
            return 2;
        }
    };
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("sigha-fuzz"));
    // Through a child, so replaying a hang cannot take the runner with it.
    let (class, detail) = one_child(&exe, t.name, path, o.limit, o.timeout_ms);
    println!("replay {} ({} bytes, sha256 {}) -> {class}", t.name, bytes.len(), sha256_hex(&bytes));
    println!("  {detail}");
    if is_break(&class) { 1 } else { 0 }
}

// ---- the canary ------------------------------------------------------------

fn canary(o: &Opts) -> i32 {
    let mut failed = 0;
    failed += expect(o, "canary-panic", "PANIC");
    failed += expect(o, "canary-hang", "HANG");
    failed += expect_clean(o, "canary-clean", 200);
    if failed == 0 {
        println!("canary: all three checks passed");
        0
    } else {
        println!("canary: {failed} of 3 checks failed");
        1
    }
}

fn expect(o: &Opts, tname: &str, want: &str) -> i32 {
    let iters = o.iters.max(4000);
    let (stats, found) = search(o, tname, iters);
    let Some(f) = found else {
        println!("FAIL {tname}: no {want} in {iters} inputs");
        return 1;
    };
    let mut ok = true;
    if f.class != want {
        println!("FAIL {tname}: found {} where {want} was planted", f.class);
        ok = false;
    }
    // The reproducer must be the bytes that broke it, addressed by their own hash.
    let on_disk = fs::read(&f.bin).unwrap_or_default();
    let named = f.bin.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    if on_disk != f.bytes || sha256_hex(&on_disk) != named {
        println!("FAIL {tname}: reproducer {} does not hold the bytes that broke it", f.bin.display());
        ok = false;
    }
    // The child's in-flight copy must agree: that is the write-before-call path.
    let sidecar = fs::read_to_string(&f.text).unwrap_or_default();
    if !sidecar.contains("in flight   same as") {
        println!("FAIL {tname}: the bytes written before the call disagree with the input named");
        ok = false;
    }
    // And it must break the same way when replayed through the same child path.
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("sigha-fuzz"));
    let (again, detail) = replay_class(&exe, tname, &f.bin, o);
    if again != want {
        println!("FAIL {tname}: replay gave {again}, not {want} ({detail})");
        ok = false;
    }
    if ok {
        println!(
            "PASS {tname}: {want} at input {} of {} in {:.1}s ({} bytes, sha256 {}), reproducer replays as {want}",
            f.iteration,
            iters,
            stats.secs,
            f.bytes.len(),
            sha256_hex(&f.bytes)
        );
        0
    } else {
        1
    }
}

fn replay_class(exe: &Path, tname: &str, file: &Path, o: &Opts) -> (String, String) {
    one_child(exe, tname, file, o.limit, o.timeout_ms)
}

fn expect_clean(o: &Opts, tname: &str, iters: u64) -> i32 {
    let (stats, found) = search(o, tname, iters);
    match found {
        None => {
            println!("PASS {tname}: {iters} inputs, no finding, {:.1}s", stats.secs);
            0
        }
        Some(f) => {
            println!("FAIL {tname}: reported {} on a target that cannot break", f.class);
            1
        }
    }
}

// ---- small things ----------------------------------------------------------

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&sigha_base::hash::sha2::sha256(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
