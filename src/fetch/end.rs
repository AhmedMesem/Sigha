//! The three end states of a download.
//!
//! A download that says it succeeded while the file is incomplete is worse
//! than one that fails: a failure costs a retry, a false success costs a file
//! that looks whole, gets opened, gets edited, and is found broken when
//! somebody needs it. So there are exactly three states and only the first is
//! success. The type has three variants on purpose: a state cannot be dropped
//! from the report without being dropped from here first, where the compiler
//! makes somebody say so.

use crate::base::refusal::{Refusal, RefusalKind};

/// One place where what arrived does not match what was promised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// Where: "segment 12", "byte 1048576", "the last frame".
    pub at: String,
    /// Why, in the words of the reader or the decoder that found it.
    pub what: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Partial {
    pub gaps: Vec<Gap>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unverified {
    /// Which check could not run, in the words of the stage that stopped, and
    /// what this program is missing to run it.
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndState {
    /// Every promised byte arrived, the container parses at both ends, and the
    /// first and the last frame decoded.
    Verified,
    /// Bytes are missing, or a frame did not decode.
    Partial(Partial),
    /// Every byte arrived and the container parses, but this program has no
    /// decoder for the codec, so the frames could not be checked. This is not
    /// a failure that has not finished failing: it is a file nobody here has
    /// read, and the person deciding whether to open it is told exactly that.
    Unverified(Unverified),
}

impl EndState {
    /// The only question that decides whether a download worked.
    pub fn is_success(&self) -> bool {
        matches!(self, EndState::Verified)
    }

    pub fn name(&self) -> &'static str {
        match self {
            EndState::Verified => "verified",
            EndState::Partial(_) => "partial",
            EndState::Unverified(_) => "unverified",
        }
    }

    /// The one sentence a person reads. It always names the state first, says
    /// what was found when the state is not success, and ends with where the
    /// bytes came from.
    ///
    /// The source is part of the sentence and not a detail beside it: a person
    /// reading "verified" has to know whether the file came off a network or
    /// off a disk, and that is a question about trust rather than about
    /// transport.
    pub fn line(&self, source: &str) -> String {
        let body = match self {
            EndState::Verified => {
                "verified: every byte arrived and the first and last frames decoded".to_string()
            }
            EndState::Partial(p) => {
                let tail = match (p.gaps.first(), p.gaps.len().saturating_sub(1)) {
                    (None, _) => "the bytes do not add up to what the manifest promised".to_string(),
                    (Some(g), 0) => format!("{}: {}", g.at, g.what),
                    (Some(g), n) => format!("{}: {} (and {} more)", g.at, g.what, n),
                };
                format!("partial: {tail}")
            }
            EndState::Unverified(u) => {
                format!("unverified: every byte arrived, but this program cannot check them: {}", u.why)
            }
        };
        format!("{body} ({source})")
    }
}

/// What a finished download reports.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub path: String,
    pub bytes: u64,
    pub seconds: f64,
    pub state: EndState,
    /// The selection reason, recorded before the first byte moved.
    pub reason: String,
}

impl Outcome {
    pub fn line(&self) -> String {
        format!(
            "{}: {} ({:.1} s, {} bytes) [{}]",
            self.path,
            self.state.name(),
            self.seconds,
            self.bytes,
            self.reason
        )
    }
}

/// A partial with one gap in it.
pub fn partial(at: impl Into<String>, what: impl Into<String>) -> EndState {
    EndState::Partial(Partial { gaps: vec![Gap { at: at.into(), what: what.into() }] })
}

/// A partial built from several gaps.
pub fn partial_gaps(gaps: Vec<Gap>) -> EndState {
    EndState::Partial(Partial { gaps })
}

pub fn unverified(why: impl Into<String>) -> EndState {
    EndState::Unverified(Unverified { why: why.into() })
}

/// A refusal for a download that cannot start, as opposed to one that started
/// and came out short. The text carries the reason and the value that caused
/// it, in the same shape as every other refusal in this program.
pub fn refuse(what: impl Into<String>) -> Refusal {
    Refusal::new(RefusalKind::Failed, what)
}

/// The first few characters of a line, for a refusal that has to quote what it
/// found without pasting a whole document into a diagnostic.
pub fn clip(s: &str) -> String {
    let t = s.trim();
    let mut out: String = t.chars().take(60).collect();
    if t.chars().count() > 60 {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_verified_is_success() {
        assert!(EndState::Verified.is_success());
        assert!(!partial("segment 12", "65536 bytes short").is_success());
        assert!(!unverified("no hevc decoder").is_success());
    }

    #[test]
    fn a_partial_names_the_first_gap_and_counts_the_rest() {
        let s = partial_gaps(vec![
            Gap { at: "segment 12".into(), what: "65536 bytes short".into() },
            Gap { at: "the last frame".into(), what: "no slice header".into() },
        ]);
        assert_eq!(s.line("file"), "partial: segment 12: 65536 bytes short (and 1 more) (file)");
        assert_eq!(s.name(), "partial");
    }

    #[test]
    fn an_unverified_file_says_what_could_not_be_checked() {
        let s = unverified("no hevc decoder, so the first and last frames could not be decoded");
        assert_eq!(
            s.line("http"),
            "unverified: every byte arrived, but this program cannot check them: no hevc decoder, so the first and last frames could not be decoded (http)"
        );
    }
}
