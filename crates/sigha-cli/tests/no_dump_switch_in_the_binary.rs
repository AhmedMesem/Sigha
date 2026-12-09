//! The dump switches are behind the `devtools` feature, which is off by
//! default. This test reads the binary the test run just built and checks that
//! neither name is in it, so the gate is shown rather than asserted.
//!
//! It is compiled out when the feature is on, because then the names are
//! supposed to be there.

#![cfg(not(feature = "devtools"))]

#[test]
fn the_shipped_binary_carries_neither_dump_switch() {
    let bin = env!("CARGO_BIN_EXE_sigha");
    let bytes = std::fs::read(bin).expect("the binary cargo just built");
    let hay = String::from_utf8_lossy(&bytes);
    for name in ["SIGHA_CPU_DUMP", "RUTRIX_VIT_DUMP"] {
        assert!(
            !hay.contains(name),
            "{name} is in the shipped binary at {bin}: the dump switch must be behind the devtools feature"
        );
    }
}
