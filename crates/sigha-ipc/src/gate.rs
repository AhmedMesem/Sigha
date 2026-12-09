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

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-gate-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        std::fs::canonicalize(&dir).expect("a real path")
    }

    fn gate(root: &Path) -> Gate {
        Gate::try_new(vec![root.to_path_buf()]).expect("a gate over a real directory")
    }

    #[test]
    fn a_file_inside_a_root_is_admitted() {
        let root = scratch("inside");
        let file = root.join("note.txt");
        std::fs::write(&file, "text").expect("the file");
        let admitted = gate(&root).read_file(&Wanted::new(file.to_str().unwrap())).expect("admitted");
        assert_eq!(admitted.path(), std::fs::canonicalize(&file).unwrap());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_outside_every_root_is_refused_and_the_refusal_names_the_root() {
        let root = scratch("outside-root");
        let other = scratch("outside-other");
        let file = other.join("note.txt");
        std::fs::write(&file, "text").expect("the file");
        let refusal = gate(&root).read_file(&Wanted::new(file.to_str().unwrap())).unwrap_err();
        assert_eq!(refusal.kind, "outside_root");
        assert!(refusal.sentence.contains(file.to_str().unwrap()), "the sentence names the path: {}", refusal.sentence);
        assert!(
            refusal.sentence.contains(root.to_str().unwrap()),
            "the sentence names the root: {}",
            refusal.sentence
        );
        assert_eq!(refusal.path.as_deref(), Some(file.to_str().unwrap()));
        assert!(refusal.root.as_deref().unwrap().contains(root.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn no_root_admits_nothing() {
        let root = scratch("no-root");
        let file = root.join("note.txt");
        std::fs::write(&file, "text").expect("the file");
        let refusal = Gate::try_new(vec![]).unwrap().read_file(&Wanted::new(file.to_str().unwrap())).unwrap_err();
        assert_eq!(refusal.kind, "no_root");
        assert!(refusal.sentence.contains("--root"), "it says how to fix it: {}", refusal.sentence);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_dot_dot_that_walks_out_of_the_root_is_refused() {
        let root = scratch("dotdot");
        let outside = root.parent().expect("a parent").join("sigha-gate-escape.txt");
        std::fs::write(&outside, "text").expect("the file outside");
        let asked = root.join("..").join("sigha-gate-escape.txt");
        let refusal = gate(&root).read_file(&Wanted::new(asked.to_str().unwrap())).unwrap_err();
        assert_eq!(refusal.kind, "outside_root");
        assert!(
            refusal.sentence.contains(&*outside.display().to_string()),
            "the sentence says where it really pointed: {}",
            refusal.sentence
        );
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_that_lands_outside_is_refused_as_a_link() {
        let root = scratch("symlink-root");
        let other = scratch("symlink-other");
        let target = other.join("secret.txt");
        std::fs::write(&target, "text").expect("the file outside");
        let link = root.join("shortcut.txt");
        std::os::unix::fs::symlink(&target, &link).expect("a symlink");
        let refusal = gate(&root).read_file(&Wanted::new(link.to_str().unwrap())).unwrap_err();
        assert_eq!(refusal.kind, "symlink_outside");
        assert!(refusal.sentence.contains(other.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn a_root_that_is_a_prefix_of_another_name_does_not_admit_it() {
        let base = scratch("prefix");
        let root = base.join("proj");
        std::fs::create_dir_all(&root).expect("the root");
        let neighbour = base.join("project");
        std::fs::create_dir_all(&neighbour).expect("a directory whose name starts the same way");
        let inside = neighbour.join("note.txt");
        std::fs::write(&inside, "text").expect("the file");
        let refusal = gate(&root).read_file(&Wanted::new(inside.to_str().unwrap())).unwrap_err();
        assert_eq!(refusal.kind, "outside_root", "components are compared, not text");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_file_directly_in_the_root_is_admitted() {
        let root = scratch("directly");
        let file = root.join("note.txt");
        std::fs::write(&file, "text").expect("the file");
        assert!(gate(&root).read_file(&Wanted::new(file.to_str().unwrap())).is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_directory_that_does_not_exist_yet_is_admitted_inside_a_root_and_refused_outside() {
        let root = scratch("newdir");
        let inside = root.join("made-here");
        assert!(gate(&root).write_dir(&Wanted::new(inside.to_str().unwrap())).is_ok());
        let outside = std::env::temp_dir().join(format!("sigha-gate-elsewhere-{}", std::process::id()));
        let refusal = gate(&root).write_dir(&Wanted::new(outside.to_str().unwrap())).unwrap_err();
        assert_eq!(refusal.kind, "outside_root");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_name_that_can_walk_is_not_a_name_this_gate_will_write() {
        let root = scratch("leaf");
        let dir = gate(&root).write_dir(&Wanted::new(root.to_str().unwrap())).expect("the root as a directory");
        for leaf in ["", ".", "..", "sub/note.md", "sub\\note.md"] {
            let refusal = gate(&root).confirm_write(&dir, leaf).unwrap_err();
            assert_eq!(refusal.kind, "bad_leaf", "leaf {leaf:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A link inside the folder that points out of it is the path it points at,
    /// and that path is outside. The door that writes refuses it as what it is,
    /// which is what the door that reads already did: a gate with one door that
    /// resolves and one that does not is a gate with the weaker door.
    #[cfg(unix)]
    #[test]
    fn a_symlink_out_of_the_root_is_refused_by_the_door_that_writes_too() {
        let root = scratch("write-link-root");
        let outside = scratch("write-link-outside");
        let secret = outside.join("secret.txt");
        std::fs::write(&secret, "not yours\n").expect("a file outside the root");
        let link = root.join("note.txt");
        std::os::unix::fs::symlink(&secret, &link).expect("a link out of the root");

        let gate = gate(&root);
        let dir = gate.write_dir(&Wanted::new(root.to_str().unwrap())).expect("the root is a folder");
        let refusal = gate
            .confirm_write(&dir, "note.txt")
            .expect_err("a link out of the folder is not a name this gate will write");
        assert_eq!(
            refusal.kind, "symlink_outside",
            "it is refused as the link it is: {}",
            refusal.sentence
        );
        assert!(
            refusal.sentence.contains(&*outside.to_string_lossy()),
            "the sentence says where it really is: {}",
            refusal.sentence
        );
        assert_eq!(
            std::fs::read_to_string(&secret).expect("the file outside the root"),
            "not yours\n",
            "nothing was written through the link"
        );

        let reading = gate
            .read_file(&Wanted::new(link.to_str().unwrap()))
            .expect_err("the same link, read");
        assert_eq!(
            reading.kind, "symlink_outside",
            "the two doors refuse the same path for the same reason"
        );
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }

    /// A root the platform canonicalised starts with `\\?\`, and inside a verbatim
    /// path Rust does not treat `/` as a separator. So a child joined onto such a
    /// root with a slash arrives as one file name containing a slash, and the gate
    /// used to refuse it as a bad leaf while it was plainly inside the folder. This
    /// is the string the Windows job refused on run 48429334547.
    #[test]
    fn a_verbatim_root_and_a_slash_joined_child_has_a_parent_and_a_leaf() {
        let requested = r"\\?\C:\Users\runneradmin\AppData\Local\Temp\sigha-gate-10004-write-new-folder/somewhere-else";
        let (parent, leaf) = split_leaf(requested).expect("a parent and a leaf");
        assert_eq!(
            parent,
            r"\\?\C:\Users\runneradmin\AppData\Local\Temp\sigha-gate-10004-write-new-folder"
        );
        assert_eq!(leaf, "somewhere-else");

        // The ordinary spellings keep working.
        assert_eq!(split_leaf("a/b.md"), Some(("a", "b.md")));
        assert_eq!(split_leaf(r"a\b.md"), Some(("a", "b.md")));
        assert_eq!(split_leaf("a/b.md/"), Some(("a", "b.md")));

        // A name that can walk is not a name this gate will write, and a path that
        // is only a separator has nothing to name.
        assert!(split_leaf(r"\\?\C:\temp\root\..").is_none());
        assert_eq!(split_leaf("/sigha-not-in-any-root.txt"), Some(("/", "sigha-not-in-any-root.txt")));
        assert_eq!(split_leaf("note.md"), Some((".", "note.md")));

        // Nothing to name.
        assert!(split_leaf("C:\\").is_none());
        assert!(split_leaf("").is_none());
        assert!(split_leaf("/").is_none());
    }

    /// The name of a file that does not exist yet is still resolved through its
    /// parent, so a name inside a folder is admitted and the path handed back is
    /// the resolved one.
    #[test]
    fn a_new_name_inside_the_folder_is_admitted_and_resolved_through_its_parent() {
        let root = scratch("write-new-name");
        let gate = gate(&root);
        let dir = gate.write_dir(&Wanted::new(root.to_str().unwrap())).expect("the root is a folder");
        let allowed = gate.confirm_write(&dir, "fresh.pdf").expect("a name nobody has taken");
        assert_eq!(
            allowed.path(),
            std::fs::canonicalize(&root).expect("the root").join("fresh.pdf"),
            "the path handed out is the resolved one, not the join"
        );
        assert!(!allowed.path().exists(), "admitting a name does not create it");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A folder the app is about to create has nothing to canonicalize yet. The
    /// ordinary conversion into a new directory has to keep working, so the name
    /// is admitted inside the folder the gate already admitted.
    #[test]
    fn a_name_in_a_folder_that_does_not_exist_yet_is_admitted() {
        let root = scratch("write-new-folder");
        let gate = gate(&root);
        // Built with `join`, not by writing a separator into a string: a test that
        // spells the separator itself is testing its own spelling as much as the
        // gate's containment, and on Windows that produced a path the platform
        // never hands out.
        let wanted = root.join("somewhere-else");
        let dir = gate
            .write_dir(&Wanted::new(wanted.to_str().expect("a utf-8 scratch path")))
            .expect("a folder that is about to be made");
        let allowed = gate.confirm_write(&dir, "fresh.md").expect("a name inside it");
        assert!(
            allowed.path().starts_with(dir.path()),
            "the name is inside the folder it was given: {}",
            allowed.display()
        );
        assert!(!allowed.path().exists(), "admitting a name does not create it");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_name_that_is_taken_is_admitted_because_the_app_numbers_it_instead_of_overwriting() {
        let root = scratch("taken");
        let dir = gate(&root).write_dir(&Wanted::new(root.to_str().unwrap())).expect("the root");
        std::fs::write(root.join("note.md"), "someone's file").expect("the file in the way");
        let admitted = gate(&root).confirm_write(&dir, "note-2.md").expect("a free name");
        assert_eq!(admitted.path(), root.join("note-2.md"));
        assert_eq!(
            std::fs::read_to_string(root.join("note.md")).unwrap(),
            "someone's file",
            "the gate never writes over a file that is there"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_name_a_conversion_claimed_is_confirmed_inside_the_directory_it_was_given() {
        let root = scratch("confirm");
        let dir = gate(&root).write_dir(&Wanted::new(root.to_str().unwrap())).expect("the root");
        let claimed = root.join("note-2.md");
        let admitted = gate(&root).confirm_write(&dir, claimed.to_str().unwrap()).expect("inside the directory");
        assert_eq!(admitted.path(), claimed);
        let elsewhere = std::env::temp_dir().join("sigha-gate-elsewhere.md");
        let refusal = gate(&root).confirm_write(&dir, elsewhere.to_str().unwrap()).unwrap_err();
        assert_eq!(refusal.kind, "not_inside");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_root_that_is_not_there_is_an_error_at_startup_not_a_root_that_never_matches() {
        let missing = std::env::temp_dir().join("sigha-gate-not-a-real-place-12345");
        let error = Gate::try_new(vec![missing.clone()]).unwrap_err();
        assert!(error.contains(&*missing.display().to_string()), "the error names the path: {error}");
    }
}
