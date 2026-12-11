//! burhan-check <chain file>: recompute every step of a chain and print the first failure.
use std::process::ExitCode;

fn main() -> ExitCode {
    let path = match std::env::args().nth(1) {
        Some(p) => p,
        None => {
            eprintln!("usage: burhan-check <chain file>");
            return ExitCode::from(2);
        }
    };
    match burhan::chain::check_file(&path) {
        Ok(report) => {
            print!("{}", report);
            ExitCode::SUCCESS
        }
        Err(msg) => {
            println!("FAILED\n{}", msg);
            ExitCode::FAILURE
        }
    }
}
