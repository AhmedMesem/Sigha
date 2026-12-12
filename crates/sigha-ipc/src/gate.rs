//! The gate: the only way a path becomes a path a tool may use.
//!
//! An agent names paths as strings. A tool needs a path. Between those two there
//! is exactly one door, and this is it:
//!
//! - [`Wanted`] is the string an agent sent. It has no accessor that yields a
//!   `Path`, so a tool body cannot use it as a path at all.
//! - [`Allowed`] is a path this gate has admitted. Only this module constructs
//!   one, and only after the path is known to be inside a root.
//!
//! A tool body takes `Allowed`, so "do not open anything outside the roots" is
//! not advice to whoever writes the next tool: it is something the compiler
//! refuses. A second tool cannot build a path around the gate even if it wants
//! to, because there is no constructor for `Allowed` outside this file.
//!
//! # What is admitted
//!
//! A session has roots, given when the server starts (`sigha --mcp --root DIR`).
//! No root means nothing is admitted: a gate that opens because nobody opened it
//! is not a gate. Every path is resolved before it is compared:
//!
//! - an existing path is canonicalized, which follows symlinks and settles `..`,
//!   so a link that lands outside a root is refused as what it really is;
//! - a path that does not exist yet is resolved by canonicalizing its parent and
//!   keeping the last name, which must be a bare name: no separator and no `..`,
//!   because a name that can walk is a path that can leave.
//!
//! Containment is compared by path components, not by string prefix, so a root of
//! `/work/proj` does not admit `/work/project`.
//!
//! # What a refusal says
//!
//! Every refusal carries four things: a stable kind to branch on, a sentence for
//! a person that names both the path and the root it was compared against, the
//! requested path, and the roots. The sentence matters because "outside root" on
//! its own leaves the person guessing which folder they gave; the log line
//! matters because a gate that refuses in silence is a wall, and the person is
//! owed a record of what an agent tried to touch.
//!
//! # What cannot happen
//!
//! The roots are set once, in [`Gate::try_new`], and there is no method that
//! changes them. There is no protocol method that reaches them either: the
//! dispatcher has a fixed set of methods, and none of them takes a root. A
//! permission that can change itself is not a permission.
//!
//! # What this does not promise
//!
//! [`Allowed`] carries the path that was admitted, and the tool opens that path
//! afterwards. So the guarantee is about the moment of admission: the path the
//! gate accepted was inside a root at the moment it was accepted, and it does not
//! guarantee that the file opened afterwards is that file. Anything that swaps a
//! component of the path between the two wins that race, and the gate cannot see
//! it, because by the time the swap happens the gate has finished.
//!
//! Closing it means opening the file here and handing out a handle rather than a
//! path, and the conversion pipeline reads from paths: it would have to take
//! handles from end to end, or this file would have to read whole files into
//! memory before a conversion starts, which is a two gigabyte file in RAM to save
//! a race. A check that holds on one platform and not on the other two would read
//! as solved and would not be, so the limit is written down here instead.

use std::path::{Component, Path, PathBuf};

use crate::tool::Refusal;

/// A path an agent asked for, exactly as it was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted(String);

impl Wanted {
    pub fn new(requested: &str) -> Wanted {
        Wanted(requested.to_string())
    }

    /// The string as it arrived, for a refusal sentence or a log line. It is not
    /// a path and cannot be used as one.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A path the gate has admitted. Only this module makes one.
///
/// What it guarantees is about a moment, not about a file: this path was inside
/// a root when it was admitted. It does not guarantee that the file at this path
/// when it is opened afterwards is the same file, which is why the module says so
/// under "What this does not promise".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allowed(PathBuf);

impl Allowed {
    /// The admitted path, resolved: canonical for something that exists, and
    /// parent-resolved for something that is about to.
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The same path as text, for a result an agent reads.
    pub fn display(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

/// The paths this session may touch, fixed when the server starts.
#[derive(Clone, Debug)]
pub struct Gate {
    roots: Vec<PathBuf>,
}

impl Gate {
    /// Build a gate over these roots.
    ///
    /// A root that is not there, or that is not a directory, is an error rather
    /// than a root that silently never matches: someone who typed the wrong path
    /// should hear about it at startup, not from a refusal that names a folder
    /// they thought they had given.
    pub fn try_new(roots: Vec<PathBuf>) -> Result<Gate, String> {
        let mut resolved = Vec::with_capacity(roots.len());
        for root in roots {
            let real = std::fs::canonicalize(&root)
                .map_err(|e| format!("--root {}: {e}", root.display()))?;
            if !real.is_dir() {
                return Err(format!("--root {}: that is not a directory", root.display()));
            }
            resolved.push(real);
        }
        Ok(Gate { roots: resolved })
    }

    /// The roots, as they were resolved at startup.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Admit a file that must already be there, to be read.
    pub fn read_file(&self, wanted: &Wanted) -> Result<Allowed, Refusal> {
        let path = self.contain(wanted)?;
        let meta = std::fs::metadata(&path).map_err(|_| self.refused("input_not_found", wanted, &path))?;
        if !meta.is_file() {
            return Err(self.refused("not_a_file", wanted, &path));
        }
        Ok(Allowed(path))
    }

    /// Admit a directory to write into. It may be one that is about to be
    /// created, but its own parent must exist inside a root.
    pub fn write_dir(&self, wanted: &Wanted) -> Result<Allowed, Refusal> {
        let path = self.contain(wanted)?;
        if path.exists() && !path.is_dir() {
            return Err(self.refused("not_a_directory", wanted, &path));
        }
        Ok(Allowed(path))
    }

    /// Admit a name inside a directory this gate has already admitted, to be
    /// written.
    ///
    /// The name must be one component, or an absolute path that is inside the
    /// directory. It is not required to be free: this program numbers a name that
    /// is taken rather than overwriting it, so the name a conversion writes is
    /// the app's to choose and not the agent's. What the gate promises is that
    /// whatever name comes back is inside the directory it admitted, which is why
    /// the claimed name is confirmed through here too.
    pub fn confirm_write(&self, dir: &Allowed, path: &str) -> Result<Allowed, Refusal> {
        let claimed = Path::new(path);
        let (candidate, inside_by_construction) = if claimed.is_absolute() {
            if claimed.components().any(|c| matches!(c, Component::ParentDir)) {
                return Err(self.refused("not_inside", &Wanted::new(path), claimed));
            }
            (claimed.to_path_buf(), false)
        } else {
            if path.is_empty() || path.contains('/') || path.contains('\\') || path == "." || path == ".." {
                return Err(self.refused_name("bad_leaf", path, dir));
            }
            (dir.0.join(path), true)
        };
        // The path that is checked has to be the path that is opened. A name that
        // is already there resolves to what it really is, so a link out of the
        // folder is refused as the path it points at, which is the rule the
        // reading door already follows. Joining a name and comparing the join
        // admits a link that lands anywhere: the join is inside the folder and the
        // file is not.
        //
        // A name that is not there yet cannot be a link, and the folder it is in
        // was admitted by this gate. It is resolved through that folder when the
        // folder exists, and taken as the admitted folder plus one name when it
        // does not, because a folder the app is about to create has nothing to
        // canonicalize yet and refusing it would refuse the ordinary case of an
        // output directory that the conversion itself creates.
        let resolved = if candidate.exists() {
            self.resolve(&candidate)
                .map_err(|kind| self.refused(kind, &Wanted::new(path), &candidate))?
        } else if inside_by_construction {
            let folder = std::fs::canonicalize(&dir.0).unwrap_or_else(|_| dir.0.clone());
            match candidate.file_name() {
                Some(leaf) => folder.join(leaf),
                None => return Err(self.refused_name("bad_leaf", path, dir)),
            }
        } else {
            // A name that is absolute keeps its own identity even when it is not
            // there: it is resolved through its own parent, so a name outside the
            // folder is refused as outside instead of being rewritten into the
            // folder it was compared against.
            self.resolve(&candidate)
                .map_err(|kind| self.refused(kind, &Wanted::new(path), &candidate))?
        };
        if !resolved.starts_with(&dir.0) {
            let kind = if std::fs::symlink_metadata(&candidate)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                "symlink_outside"
            } else {
                "not_inside"
            };
            return Err(self.refused(kind, &Wanted::new(path), &resolved));
        }
        Ok(Allowed(resolved))
    }

    /// Resolve a wanted path and require it to be inside a root.
    fn contain(&self, wanted: &Wanted) -> Result<PathBuf, Refusal> {
        if self.roots.is_empty() {
            return Err(Refusal {
                kind: "no_root",
                sentence: format!(
                    "this server was started without a folder it may use, so it will not touch {}. Start it with --root DIR.",
                    wanted.as_str()
                ),
                path: Some(wanted.as_str().to_string()),
                root: None,
            });
        }
        let requested = Path::new(wanted.as_str());
        if requested.as_os_str().is_empty() {
            return Err(self.refused("input_not_found", wanted, requested));
        }
        let resolved = self.resolve(requested).map_err(|kind| self.refused(kind, wanted, requested))?;
        if !self.roots.iter().any(|root| resolved.starts_with(root)) {
            let kind = if std::fs::symlink_metadata(requested).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
                "symlink_outside"
            } else {
                "outside_root"
            };
            return Err(self.refused(kind, wanted, &resolved));
        }
        Ok(resolved)
    }

    /// The real path a requested path names, whether or not it exists yet.
    fn resolve(&self, requested: &Path) -> Result<PathBuf, &'static str> {
        if requested.exists() {
            return std::fs::canonicalize(requested).map_err(|_| "input_not_found");
        }
        let spelled = requested.to_string_lossy();
        let Some((parent, leaf)) = split_leaf(&spelled) else {
            return Err("bad_leaf");
        };
        let real_parent = std::fs::canonicalize(parent).map_err(|_| "input_not_found")?;
        Ok(real_parent.join(leaf))
    }

    /// One refusal about a path, naming the path and the roots beside it.
    fn refused(&self, kind: &'static str, wanted: &Wanted, resolved: &Path) -> Refusal {
        let roots = self.root_words();
        let sentence = if roots.is_empty() {
            format!("{} was refused ({kind}), and this server has no folder it may use", wanted.as_str())
        } else if resolved.display().to_string() == wanted.as_str() {
            format!("{kind}: {} is outside the folder this server may use ({roots})", wanted.as_str())
        } else {
            format!(
                "{kind}: {} resolves to {}, which is outside the folder this server may use ({roots})",
                wanted.as_str(),
                resolved.display()
            )
        };
        Refusal { kind, sentence, path: Some(wanted.as_str().to_string()), root: Some(roots) }
    }

    /// A refusal about a name rather than a path.
    fn refused_name(&self, kind: &'static str, leaf: &str, dir: &Allowed) -> Refusal {
        Refusal {
            kind,
            sentence: format!(
                "{kind}: \"{leaf}\" is not a file name this server will write; a name it writes is one \
                 component inside {}",
                dir.display()
            ),
            path: Some(leaf.to_string()),
            root: Some(self.root_words()),
        }
    }

    fn root_words(&self) -> String {
        self.roots.iter().map(|root| root.display().to_string()).collect::<Vec<_>>().join(", ")
    }
}

/// The parent and the last name of a path, splitting on either separator.
///
/// `Path` is the right tool almost everywhere and the wrong one here. A root the
/// platform canonicalised starts with `\\?\`, and inside a verbatim path Rust does
/// not treat `/` as a separator: `\\?\C:\tmp\new-folder/child.md` arrives as one
/// file name containing a slash. The gate decides containment for a path another
/// process wrote, so it cannot assume that process spelled the path the way this
/// one parses it. Splitting on both separators asks the question the gate is
/// there to ask - is this inside the folder - instead of the one it was asking -
/// is this spelled the way I parse.
fn split_leaf(requested: &str) -> Option<(&str, &str)> {
    let trimmed = requested.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let (parent, leaf) = match trimmed.rfind(['/', '\\']) {
        None => (".", trimmed),
        Some(at) => {
            // A separator at the front is the whole parent: `/x` is inside `/`,
            // and dropping it would make the path relative to the working
            // directory, which is a looser answer than the one asked for.
            let parent = if at == 0 { &trimmed[..1] } else { &trimmed[..at] };
            (parent, trimmed[at..].trim_start_matches(['/', '\\']))
        }
    };
    if leaf.is_empty() || leaf == "." || leaf == ".." || leaf.ends_with(':') {
        return None;
    }
    Some((parent, leaf))
}
