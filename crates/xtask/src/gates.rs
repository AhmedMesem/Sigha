//! `cargo xtask gates`: the merge gate as one verb.
//!
//! Four steps in order, each printed before it runs, stopping at the first
//! failure and returning its exit code. It is deliberately thin: it names what
//! the gate is so that "run the gate" means the same thing to everyone, rather
//! than four commands that live in one agent's memory.
//!
//! Three of the steps spawn cargo; the third is a subcommand of this same binary
//! and runs in process. The fourth runs the harness's own checks, which are not
//! `#[test]` cases and so are invisible to `cargo test`: a suite can be green
//! while a harness binary has never been run. Going back out through cargo to find the binary that is
//! already running would be a round trip that can only fail in ways this verb
//! cannot report, so cargo is resolved once up front instead.

pub fn run() -> i32 {
    // Resolved once, before anything is printed as a step: if cargo cannot be
    // found, every spawned step would fail to start and the first failure would
    // mask the real one.
    if let Err(e) = std::process::Command::new("cargo").arg("--version").output() {
        eprintln!("xtask gates: could not run: cargo: {e}");
        return 1;
    }
    let steps: [&[&str]; 2] = [
        &["build", "--offline", "--workspace"],
        &["test", "--offline", "--workspace"],
    ];
    for (i, args) in steps.iter().enumerate() {
        println!("xtask gates: [{}/4] cargo {}", i + 1, args.join(" "));
        match std::process::Command::new("cargo").args(*args).status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("xtask gates: step {} failed: cargo {}", i + 1, args.join(" "));
                return s.code().unwrap_or(1);
            }
            Err(e) => {
                eprintln!("xtask gates: step {} could not run: {e}", i + 1);
                return 1;
            }
        }
    }
    println!("xtask gates: [3/4] ra-real --fail-on-errors");
    let code = crate::ra_real::run(&["--fail-on-errors".to_string()]);
    if code != 0 {
        eprintln!("xtask gates: step 3 failed: ra-real --fail-on-errors");
        return code;
    }
    // The harness checks are binaries, not test cases, so `cargo test` never
    // runs them. net_check exits with the number of failed checks capped at 1,
    // which is why a non-zero exit here is a failure and not a count to read.
    let net = ["run", "--offline", "-p", "harness", "--bin", "net_check"];
    println!("xtask gates: [4/4] cargo {}", net.join(" "));
    match std::process::Command::new("cargo").args(net).status() {
        Ok(s) if s.success() => {}
        Ok(s) => {
            eprintln!("xtask gates: step 4 failed: cargo {}", net.join(" "));
            return s.code().unwrap_or(1);
        }
        Err(e) => {
            eprintln!("xtask gates: step 4 could not run: {e}");
            return 1;
        }
    }
    println!("xtask gates: all 4 steps passed");
    0
}
