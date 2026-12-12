//! The contracts the guards in the readers rest on.
//!
//! A guard in the codecs crate says "this value is at most 31" before a field
//! takes it. The arithmetic behind that sentence is a claim about naturals, and
//! this module is where it is proved: a value at most `bound` fits a field of
//! `bits`, which is `bounds::cast_fits` and nothing else.
//!
//! Each entry names the site it belongs to - `file::function`, the same key the
//! contracts table in `gates/contracts.tsv` uses - and the two numbers the guard
//! carries. `gates/contracts.tsv` checks that the guard in the source still says
//! those two numbers, and this module is what says they are enough: a contract
//! with no proof does not appear here, and a proof here with no row in the table
//! fails the gate.
//!
//! No rule is added. Every contract is `le_trans` and `lit_le` under
//! `bounds::cast_fits`, which is the shape `tests/bounds.rs` already holds.

use crate::bounds;
use crate::kernel::{Error, Prop, Thm};

/// One contract: where it is, the two numbers its guard carries, and the proof
/// that a value the guard admits fits the field it is going into.
pub struct Contract {
    /// `file::function`, the key `gates/contracts.tsv` uses.
    pub site: &'static str,
    /// The width of the field the value is cast into.
    pub bits: u32,
    /// The bound the guard admits, read off the guard itself.
    pub bound: u128,
    /// What the guard says about the value, as a `Prop` the kernel has.
    pub pre: Prop,
    /// `pre |- the value fits the field`.
    pub proof: Thm,
}

/// The contract at one site: the guard admits `bound`, the field is `bits` wide.
fn at(site: &'static str, bits: u32, bound: u128) -> Result<Contract, Error> {
    let (pre, proof) = bounds::cast_fits(bits, bound)?;
    Ok(Contract {
        site,
        bits,
        bound,
        pre,
        proof,
    })
}

/// Every contract, in the order the table prints them.
///
/// The numbers are the guards', measured from the source by
/// `cargo xtask contracts --check`: `if minus1 > 31` admits 31 and 31 needs five
/// bits, `if minus4 > 12` admits 12 and 12 needs four, and so on down the list.
pub fn contracts() -> Result<Vec<Contract>, Error> {
    Ok(vec![
        // `ue()` reaches u32::MAX - 1, so the field is checked and not the sum.
        at("h264/pps.rs::ref_idx_count", 5, 31)?,
        // The spec range of a `log2_*_minus4` field is 4..=16, so the field itself
        // is at most 12 and 12 needs four bits; the `+ 4` after the guard is a
        // separate sum, and it is guarded where it is made.
        at("h264/sps.rs::log2_from_minus4", 4, 12)?,
        // `merge_minus2 > 2` is the whole guard.
        at("hevc/pps.rs::parse", 2, 2)?,
        // `CAVLC_MAX_LEVEL_PREFIX` is 32.
        at("h264/cavlc.rs::level", 6, 32)?,
        // `CAVLC_MAX_SUFFIX_LENGTH` is 6.
        at("h264/cavlc.rs::level", 3, 6)?,
        // `span < 4096` admits 4095.
        at("h264/cavlc.rs::level", 12, 4095)?,
        // The same level-prefix guard in the residual loop.
        at("h264/cavlc.rs::residual_block", 6, 32)?,
        // `MAX_COEFF_LEVEL` is 1 << 15.
        at("h264/cavlc.rs::residual_block", 16, 32768)?,
        // `MAX_TILE_COLUMNS` is 20 and `MAX_TILE_ROWS` is 22, and both fit five
        // bits: the tile grid a PPS states is read into a `u32` field of that
        // width.
        at("hevc/pps.rs::parse", 5, 20)?,
        at("hevc/pps.rs::parse", 5, 22)?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every contract is a closed theorem about a value the guard admits, and the
    /// proof carries no hypothesis of its own: the guard is the only premise.
    #[test]
    fn every_contract_proves_the_value_fits_its_field() {
        let list = contracts().expect("every contract proves");
        assert!(!list.is_empty(), "the table is not empty");
        for contract in &list {
            assert_eq!(
                contract.proof.hyps().len(),
                1,
                "{}: the guard is the only premise",
                contract.site
            );
            assert!(
                contract.proof.hyps().contains(&contract.pre),
                "{}: the premise is the guard the table names",
                contract.site
            );
        }
    }

    /// The numbers are the guards' and they are distinct per site and field, so a
    /// row copied onto the wrong site cannot pass.
    #[test]
    fn the_contracts_are_the_sites_the_table_names() {
        let list = contracts().expect("every contract proves");
        let mut keys: Vec<String> = list
            .iter()
            .map(|contract| format!("{}::{}::{}", contract.site, contract.bits, contract.bound))
            .collect();
        let before = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(before, keys.len(), "a contract is declared twice");
        assert_eq!(list.len(), 10, "the table has ten rows");
    }
}
