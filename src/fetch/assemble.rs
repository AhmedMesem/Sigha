//! Joining the pieces into the file the user gets.
//!
//! One write, through the shared atomic write, so the file the user sees is
//! either absent or whole. A fragmented download is its init section followed
//! by its segments in order; a transport-stream download is its segments in
//! order. Both are the same operation.

use super::end::refuse;
use crate::base::refusal::Res;
use std::io::Write;

/// Concatenate `parts` into `out`, and report how many bytes went in.
pub fn concat(parts: &[String], out: &str) -> Res<u64> {
    if parts.is_empty() {
        return Err(refuse("assemble: there are no pieces to join"));
    }
    let mut total = 0u64;
    crate::util::write_atomic_with(out, |f| {
        for p in parts {
            let b = std::fs::read(p).map_err(|e| format!("assemble: {p}: {e}"))?;
            if b.is_empty() {
                return Err(format!("assemble: {p} is empty, so the file would have a hole in it"));
            }
            total += b.len() as u64;
            f.write_all(&b).map_err(|e| format!("assemble: {out}: {e}"))?;
        }
        Ok(())
    }, crate::util::Stop::NONE)
    .map_err(crate::base::refusal::Refusal::write_failed)?;
    Ok(total)
}
