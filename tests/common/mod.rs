//! Helpers the integration tests share. A test file reaches this with `mod common;`.

use std::path::Path;

/// A path written the way this repository writes paths in its own text: with
/// slashes, whatever separator the platform hands back.
///
/// `Path::display` is for humans. Anything compared against a path written in a
/// source file, a NOTICE entry or an assertion goes through here first, because
/// on Windows a walk of the tree hands back `crates\sigha-cli\Cargo.toml` and a
/// plain string comparison says that is not `crates/sigha-cli/Cargo.toml`.
pub fn as_slash(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
