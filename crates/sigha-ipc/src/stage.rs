//! The shelf: the changes waiting for a person, and the rule that decides which
//! changes wait.
//!
//! The design's ring C: a change to a file that already exists is not written
//! until the person accepts it. That is the one judgement this program cannot
//! make for itself, so the change is put on a shelf, the person sees a card, and
//! Accept is the click. Accept is not on the protocol surface: an agent cannot
//! accept its own change, because accepting is not a method it can call.
//!
//! # Who is there to accept
//!
//! [`Policy`] answers that, once, when the server starts:
//!
//! - a window with a review card is attached, so a change can wait for a click;
//! - the server was started with `--allow-direct-writes`, which is an operator
//!   saying they have decided for a scripted pipeline;
//! - or nobody is there, and the change is refused with `no_reviewer`. A file
//!   that nobody's finger touched is not overwritten by an agent nobody watched.
//!
//! # What is on the shelf
//!
//! One entry per change: an id, the path, the sentence a person reads, and the
//! bytes before and after. The bytes are held so that a review can show what
//! changed and an accept can write exactly what was shown, not a second
//! conversion that might come out different.
//!
//! Writing is not done here. The shelf is handed a writer by the application,
//! which is where the atomic write already lives, so this module never decides
//! how a file is replaced.

use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::gate::Allowed;
use crate::tool::Refusal;

/// How a file is replaced, supplied by the application.
pub type Writer = Arc<dyn Fn(&Path, &[u8]) -> Result<(), String> + Send + Sync>;

/// One change waiting for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    /// The id a review card and an accept use. Stable for the session.
    pub id: String,
    /// The file that would change.
    pub path: String,
    /// What the change would do, in the words the person reads.
    pub sentence: String,
    /// The bytes as they are now.
    pub before: Vec<u8>,
    /// The bytes that would replace them.
    pub after: Vec<u8>,
}

impl Staged {
    /// The entry as a client reads it, without the bytes: an agent that wants to
    /// read a whole file should be told to open it, not sent it down a pipe.
    pub fn summary(&self) -> Vec<(String, sigha_base::json::Value)> {
        use sigha_base::json::Value;
        vec![
            ("change_id".to_string(), Value::Str(self.id.clone())),
            ("path".to_string(), Value::Str(self.path.clone())),
            ("sentence".to_string(), Value::Str(self.sentence.clone())),
            ("bytes_before".to_string(), Value::Num(self.before.len() as f64)),
            ("bytes_after".to_string(), Value::Num(self.after.len() as f64)),
        ]
    }
}

/// What to do with a change to a file that already exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nobody needs to be asked: the operator said so, or the file is new.
    WriteNow,
    /// Put it in front of the person.
    Stage,
    /// There is nobody to accept it, and nothing says to write without asking.
    NoReviewer,
}

/// Whether a person is there to accept a change, and whether this session was
/// told to write without asking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    /// A window with a review card is attached.
    pub reviewer: bool,
    /// The operator started the server with `--allow-direct-writes`.
    pub allow_direct_writes: bool,
}

impl Policy {
    /// A server nobody is watching, which is what `sigha --mcp` is.
    pub fn headless() -> Policy {
        Policy { reviewer: false, allow_direct_writes: false }
    }

    pub fn with_direct_writes(mut self) -> Policy {
        self.allow_direct_writes = true;
        self
    }

    /// The rule, in one place, so no tool decides it for itself.
    pub fn for_a_change(&self) -> Verdict {
        if self.allow_direct_writes {
            Verdict::WriteNow
        } else if self.reviewer {
            Verdict::Stage
        } else {
            Verdict::NoReviewer
        }
    }
}

/// What a tool did about a change it wanted to make.
#[derive(Clone, Debug)]
pub enum Change {
    /// It is written.
    Written,
    /// It is on the shelf, under this id, waiting for a person.
    Staged(String),
    /// It was not done, and this is why.
    Refused(Refusal),
}

/// What a tool body is given: the policy, and the changes waiting for a person.
#[derive(Clone)]
pub struct Shelf {
    policy: Policy,
    write: Writer,
    changes: Arc<Mutex<Vec<Staged>>>,
    next: Arc<Mutex<u64>>,
}

impl Shelf {
    pub fn new(policy: Policy, write: Writer) -> Shelf {
        Shelf { policy, write, changes: Arc::new(Mutex::new(Vec::new())), next: Arc::new(Mutex::new(1)) }
    }

    pub fn policy(&self) -> Policy {
        self.policy
    }

    /// Change a file that already exists, under the session's policy.
    pub fn change(&self, path: &Allowed, after: Vec<u8>, sentence: String) -> Change {
        match self.policy.for_a_change() {
            Verdict::WriteNow => match (self.write)(path.path(), &after) {
                Ok(()) => Change::Written,
                Err(why) => Change::Refused(Refusal {
                    kind: "write_failed",
                    sentence: why,
                    path: Some(path.display()),
                    root: None,
                }),
            },
            Verdict::Stage => match self.stage(path, after, sentence) {
                Ok(id) => Change::Staged(id),
                Err(refusal) => Change::Refused(refusal),
            },
            Verdict::NoReviewer => Change::Refused(Refusal {
                kind: "no_reviewer",
                sentence: format!(
                    "{} would have to be changed, and a change to a file that is already there waits for \
                     a person to accept it. Nobody is looking at this server: start it with \
                     --allow-direct-writes if you mean it to write without asking.",
                    path.display()
                ),
                path: Some(path.display()),
                root: None,
            }),
        }
    }

    /// Put a change on the shelf and say its id.
    pub fn stage(&self, path: &Allowed, after: Vec<u8>, sentence: String) -> Result<String, Refusal> {
        let before = std::fs::read(path.path()).map_err(|e| Refusal {
            kind: "unreadable",
            sentence: format!("{}: {e}", path.display()),
            path: Some(path.display()),
            root: None,
        })?;
        let id = match self.next.lock() {
            Ok(mut next) => {
                let id = format!("change-{next}");
                *next += 1;
                id
            }
            Err(_) => "change-0".to_string(),
        };
        let staged = Staged { id: id.clone(), path: path.display(), sentence, before, after };
        match self.changes.lock() {
            Ok(mut changes) => changes.push(staged),
            Err(_) => {
                return Err(Refusal::new(
                    "stage_failed",
                    "the shelf of changes could not be written to".to_string(),
                ))
            }
        }
        Ok(id)
    }

    /// Everything on the shelf, oldest first.
    pub fn list(&self) -> Vec<Staged> {
        match self.changes.lock() {
            Ok(changes) => changes.clone(),
            Err(_) => Vec::new(),
        }
    }

    pub fn show(&self, id: &str) -> Option<Staged> {
        match self.changes.lock() {
            Ok(changes) => changes.iter().find(|change| change.id == id).cloned(),
            Err(_) => None,
        }
    }

    /// Throw a change away. Returns whether there was one.
    pub fn discard(&self, id: &str) -> bool {
        match self.changes.lock() {
            Ok(mut changes) => match changes.iter().position(|change| change.id == id) {
                Some(at) => {
                    changes.remove(at);
                    true
                }
                None => false,
            },
            Err(_) => false,
        }
    }

    /// Take a change off the shelf so it can be written.
    ///
    /// This is what an accept does, and the window's card is its only caller: it
    /// is not a protocol method, so an agent cannot accept its own change.
    pub fn take(&self, id: &str) -> Option<Staged> {
        match self.changes.lock() {
            Ok(mut changes) => match changes.iter().position(|change| change.id == id) {
                Some(at) => Some(changes.remove(at)),
                None => None,
            },
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::{Gate, Wanted};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-stage-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        std::fs::canonicalize(&dir).expect("a real path")
    }

    fn counting_writer() -> (Writer, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        let writer: Writer = Arc::new(move |path: &Path, bytes: &[u8]| {
            seen.fetch_add(1, Ordering::SeqCst);
            std::fs::write(path, bytes).map_err(|e| e.to_string())
        });
        (writer, count)
    }

    fn gate_and_file(name: &str) -> (Gate, Allowed, std::path::PathBuf) {
        let dir = scratch(name);
        let file = dir.join("note.txt");
        std::fs::write(&file, "as it is now\n").expect("the file");
        let gate = Gate::try_new(vec![dir.clone()]).expect("a gate over the directory");
        let allowed = gate.read_file(&Wanted::new(file.to_str().unwrap())).expect("admitted");
        (gate, allowed, dir)
    }

    #[test]
    fn a_headless_server_that_was_not_told_to_write_will_not_touch_a_file_that_exists() {
        let (_, allowed, dir) = gate_and_file("no-reviewer");
        let (writer, written) = counting_writer();
        let shelf = Shelf::new(Policy::headless(), writer);
        match shelf.change(&allowed, b"new\n".to_vec(), "rewrite the note".to_string()) {
            Change::Refused(refusal) => {
                assert_eq!(refusal.kind, "no_reviewer");
                assert!(refusal.sentence.contains("--allow-direct-writes"), "it says what would allow it");
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
        assert_eq!(written.load(Ordering::SeqCst), 0, "nothing was written");
        assert_eq!(std::fs::read_to_string(dir.join("note.txt")).unwrap(), "as it is now\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn with_a_reviewer_the_change_waits_and_the_file_is_untouched() {
        let (_, allowed, dir) = gate_and_file("staged");
        let (writer, written) = counting_writer();
        let shelf = Shelf::new(Policy { reviewer: true, allow_direct_writes: false }, writer);
        let id = match shelf.change(&allowed, b"new\n".to_vec(), "rewrite the note".to_string()) {
            Change::Staged(id) => id,
            other => panic!("expected a staged change, got {other:?}"),
        };
        assert_eq!(id, "change-1");
        assert_eq!(written.load(Ordering::SeqCst), 0, "staging writes nothing");
        assert_eq!(std::fs::read_to_string(dir.join("note.txt")).unwrap(), "as it is now\n");

        let listed = shelf.list();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].before, b"as it is now\n");
        assert_eq!(listed[0].after, b"new\n");
        assert_eq!(listed[0].sentence, "rewrite the note");

        let taken = shelf.take("change-1").expect("the change");
        assert_eq!(taken.after, b"new\n");
        assert!(shelf.list().is_empty(), "an accepted change leaves the shelf");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_discarded_change_leaves_the_file_alone_and_the_shelf_empty() {
        let (_, allowed, dir) = gate_and_file("discarded");
        let (writer, _) = counting_writer();
        let shelf = Shelf::new(Policy { reviewer: true, allow_direct_writes: false }, writer);
        let id = match shelf.change(&allowed, b"new\n".to_vec(), "rewrite".to_string()) {
            Change::Staged(id) => id,
            other => panic!("expected a staged change, got {other:?}"),
        };
        assert!(shelf.discard(&id));
        assert!(shelf.show(&id).is_none());
        assert!(!shelf.discard(&id), "a second discard finds nothing");
        assert_eq!(std::fs::read_to_string(dir.join("note.txt")).unwrap(), "as it is now\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn when_the_operator_says_write_directly_it_is_written() {
        let (_, allowed, dir) = gate_and_file("direct");
        let (writer, written) = counting_writer();
        let shelf = Shelf::new(Policy::headless().with_direct_writes(), writer);
        match shelf.change(&allowed, b"new\n".to_vec(), "rewrite".to_string()) {
            Change::Written => {}
            other => panic!("expected a write, got {other:?}"),
        }
        assert_eq!(written.load(Ordering::SeqCst), 1);
        assert_eq!(std::fs::read_to_string(dir.join("note.txt")).unwrap(), "new\n");
        assert!(shelf.list().is_empty(), "a direct write is not staged");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_rule_is_one_function_and_says_the_same_thing_everywhere() {
        assert_eq!(Policy::headless().for_a_change(), Verdict::NoReviewer);
        assert_eq!(Policy::headless().with_direct_writes().for_a_change(), Verdict::WriteNow);
        assert_eq!(Policy { reviewer: true, allow_direct_writes: false }.for_a_change(), Verdict::Stage);
        assert_eq!(
            Policy { reviewer: true, allow_direct_writes: true }.for_a_change(),
            Verdict::WriteNow,
            "an operator who said write directly is not overruled by a card"
        );
    }
}
