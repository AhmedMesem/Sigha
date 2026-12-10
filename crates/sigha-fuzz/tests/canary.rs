//! The canary as a test: the harness has to find a planted panic and a planted
//! hang, save the exact bytes that did it, and replay them to the same result,
//! before any finding it reports is worth believing.

use std::process::Command;

#[test]
fn the_harness_finds_a_planted_panic_and_a_planted_hang() {
    let out = std::env::temp_dir().join(format!("sigha-fuzz-canary-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let out_str = out.to_string_lossy().to_string();
    let result = Command::new(env!("CARGO_BIN_EXE_sigha-fuzz"))
        .args(["canary", "--timeout-ms", "300", "--iters", "4000", "--out", &out_str])
        .output()
        .expect("run the canary");
    let stdout = String::from_utf8_lossy(&result.stdout);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(result.status.success(), "canary failed\nstdout:\n{stdout}\nstderr:\n{stderr}");
    assert!(stdout.contains("PASS canary-panic"), "no planted panic found:\n{stdout}");
    assert!(stdout.contains("PASS canary-hang"), "no planted hang found:\n{stdout}");
    assert!(stdout.contains("PASS canary-clean"), "a target that cannot break reported a finding:\n{stdout}");
    let _ = std::fs::remove_dir_all(&out);
}
