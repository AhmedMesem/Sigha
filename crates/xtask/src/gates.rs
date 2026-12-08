//! `cargo xtask gates`: the merge gate as one verb.
//!
//! Three commands in order, each printed before it runs, stopping at the first
//! failure and returning its exit code. It is deliberately thin: it names what
//! the gate is so that "run the gate" means the same thing to everyone, rather
//! than three commands that live in one agent's memory.

pub fn run() -> i32 {
    let steps: [&[&str]; 3] = [
        &["build", "--offline", "--workspace"],
        &["test", "--offline", "--workspace"],
        &["xtask", "ra-real", "--fail-on-errors"],
    ];
    for (i, args) in steps.iter().enumerate() {
        println!("xtask gates: [{}/{}] cargo {}", i + 1, steps.len(), args.join(" "));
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
    println!("xtask gates: all {} steps passed", steps.len());
    0
}
