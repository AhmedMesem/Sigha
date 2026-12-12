//! burhan-prove <source file>: prove every `:= by auto` goal in a file and say
//! which ones the prover closed and which ones it did not.
//!
//! The exit code is the verdict: 0 when every goal was proved and the kernel
//! accepted the proof, 1 when one was not, 2 when the file could not be read or
//! parsed. Nothing is printed that a run did not measure.
use std::process::ExitCode;

fn main() -> ExitCode {
    let path = match std::env::args().nth(1) {
        Some(path) => path,
        None => {
            eprintln!("usage: burhan-prove <source file>");
            return ExitCode::from(2);
        }
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let outcomes = match burhan::prove::check_source(&text, burhan::prove::Limits::default()) {
        Ok(outcomes) => outcomes,
        Err(diagnostic) => {
            eprintln!("{path}:{diagnostic}");
            return ExitCode::from(2);
        }
    };
    let mut proved = 0usize;
    for outcome in &outcomes {
        match &outcome.proof {
            Some(proof) => {
                proved += 1;
                println!(
                    "proved\t{}\tsteps={}\t{}",
                    outcome.name,
                    proof.steps,
                    proof.theorem.measure_line()
                );
            }
            None => println!("unsolved\t{}\t{}", outcome.name, burhan::peano::show(&outcome.statement)),
        }
    }
    println!("{proved} of {} proved", outcomes.len());
    if proved == outcomes.len() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
