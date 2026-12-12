//! Every contract the readers' guards rest on, with the statement it proves.
//!
//! One line per contract: `site<TAB>bits<TAB>bound<TAB>statement`. The order is
//! the table's, and `cargo xtask contracts --check` reads this and the source:
//! a contract with no row in `gates/contracts.tsv` fails it, and a row whose
//! guard no longer says those two numbers fails it too.

fn main() {
    let list = match burhan::contracts::contracts() {
        Ok(list) => list,
        Err(error) => {
            eprintln!("burhan-contracts: {error:?}");
            std::process::exit(1);
        }
    };
    for contract in &list {
        println!(
            "{}\t{}\t{}\t{}",
            contract.site,
            contract.bits,
            contract.bound,
            burhan::peano::show(contract.proof.concl())
        );
    }
}
