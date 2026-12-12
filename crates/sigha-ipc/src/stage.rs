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
            Ok(mut changes) => changes.iter().position(|change| change.id == id).map(|at| changes.remove(at)),
            Err(_) => None,
        }
    }
}
