//! Rule 9 in `CONTRIBUTING.md`: a number is predicted before it is measured, or the
//! body says out loud that it did not predict one.
//!
//! The gate cannot see the order two lines were written in, and nothing here
//! pretends to. What it can see is a body that reports a measurement and never
//! says what was expected, and that is the case that actually occurs: a number
//! found after the run, written down as though it had been derived before it.
//! The bodies read are the commits ahead of the main this clone last fetched,
//! which is the set a handover is made of. Commits already on main are not
//! checked, because the rule applies from the next patch and is not retrofitted.

use std::path::Path;
use std::process::Command;

/// The units a number has to carry to count as a measurement. A bare number is
/// not one: "rule 3" and "step 2" are references, and "exits 2" is a fact about
/// a program rather than something a derivation could have predicted.
const UNITS: [&str; 22] = [
    "passed", "failed", "ns", "us", "µs", "ms", "sec", "secs", "s", "%", "x", "gb/s", "mb/s",
    "kb/s", "gib", "mib", "kib", "bytes", "byte", "lines", "fps", "px",
];

/// What a commit body does with rule 9.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// `Predicted:` and `Measured:` both present.
    Predicted,
    /// `No-prediction:` present: the body says out loud that there was nothing to
    /// predict. The rule asks a body to either predict or declare that it did not,
    /// and this is the second of the two.
    Declared,
    /// A measurement with nothing predicted before it.
    NoPrediction,
    /// A prediction with no measurement beside it.
    NoMeasurement,
    /// No number is reported, so the rule has nothing to say.
    Silent,
}

/// Read one commit body and say what it does with the rule.
///
/// The subject line is not read: a subject names the change, and "rule 3" or
/// "pin 760" there is a reference, not a measurement.
pub fn classify(body: &str) -> Verdict {
    let mut lines = body.lines();
    lines.next();
    let rest: Vec<&str> = lines.collect();
    let predicted = rest.iter().any(|line| line.starts_with("Predicted:"));
    let measured = rest.iter().any(|line| line.starts_with("Measured:"));
    // A body that declares it did not predict is the honest shape for a change
    // whose outcome no tree of ours decides, such as whether a hosted runner can
    // install a package. Dropping the declaration from the same body has to leave
    // it refused, or the line would be a password for any retro-fitted number.
    let declared = rest.iter().any(|line| line.starts_with("No-prediction:"));
    // The `Checked-by:` line reports the checker's own run, and its count is the
    // checker's measurement rather than the patch's claim: nobody derives the
    // number a second person gets when they run the command. Rule 3 is what
    // reads that line; this rule reads the rest of the body.
    let numbers = rest
        .iter()
        .filter(|line| !line.starts_with("Checked-by:") && !line.starts_with("Lane:"))
        .any(|line| reports_a_measurement(line));
    match (predicted, measured, numbers) {
        (true, true, _) => Verdict::Predicted,
        (true, false, _) => Verdict::NoMeasurement,
        (false, true, _) if declared => Verdict::Declared,
        (false, true, _) => Verdict::NoPrediction,
        (false, false, true) if declared => Verdict::Declared,
        (false, false, true) => Verdict::NoPrediction,
        (false, false, false) if declared => Verdict::Declared,
        (false, false, false) => Verdict::Silent,
    }
}

/// Whether a line carries a number with one of the units above on it, either
/// written together (`1.6x`, `95%`) or as two words (`12 passed`).
fn reports_a_measurement(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    for (index, word) in words.iter().enumerate() {
        if number_and_unit(word) {
            return true;
        }
        if is_number(word) && words.get(index + 1).is_some_and(|next| unit_word(next).is_some()) {
            return true;
        }
    }
    false
}

/// `12` is a number and no more: a reference, not a measurement.
fn is_number(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
    !word.is_empty()
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// A word that is a number with one of the units still attached to it.
fn number_and_unit(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '%' && c != '/');
    let digits = word.chars().take_while(|c| c.is_ascii_digit() || *c == '.').count();
    if digits == 0 || digits == word.chars().count() {
        return false;
    }
    let unit = word[digits..].to_ascii_lowercase();
    UNITS.contains(&unit.as_str())
}

/// The word alone, when it is one of the units.
fn unit_word(word: &str) -> Option<String> {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '%' && c != '/');
    if word.is_empty() {
        return None;
    }
    let unit = word.to_ascii_lowercase();
    UNITS.contains(&unit.as_str()).then_some(unit)
}

/// Check the commits ahead of the main this clone last fetched.
pub fn run() -> i32 {
    let Some(root) = crate::repo_root() else {
        eprintln!("xtask predictions: not inside the repository");
        return 1;
    };
    let range = match ahead(&root) {
        Ok(range) => range,
        Err(message) => {
            eprintln!("xtask predictions: {message}");
            return 1;
        }
    };
    check_range(&root, &range)
}

/// The range the gate reads: what is ahead of the main this clone last fetched.
fn ahead(root: &Path) -> Result<String, String> {
    for candidate in ["origin/main..HEAD", "main..HEAD"] {
        let out = Command::new("git")
            .args(["rev-list", "--count", candidate])
            .current_dir(root)
            .output();
        let Ok(out) = out else { continue };
        if out.status.success() {
            return Ok(candidate.to_string());
        }
    }
    Err("no origin/main or main here to compare against".to_string())
}

/// Every commit in `range`, oldest first, refused by name when its body reports
/// a measurement nobody predicted.
pub fn check_range(root: &Path, range: &str) -> i32 {
    let out = match Command::new("git")
        .args(["rev-list", "--reverse", range])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => out,
        Ok(out) => {
            eprintln!("xtask predictions: git rev-list {range} exited {}", out.status);
            return 1;
        }
        Err(e) => {
            eprintln!("xtask predictions: cannot run git: {e}");
            return 1;
        }
    };
    let commits: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    if commits.is_empty() {
        println!("xtask predictions: no commits in {range} to read");
        return 0;
    }
    let mut refused = Vec::new();
    for sha in &commits {
        let body = match message(root, sha) {
            Some(body) => body,
            None => {
                eprintln!("xtask predictions: cannot read the message of {sha}");
                return 1;
            }
        };
        match classify(&body) {
            Verdict::Predicted | Verdict::Declared | Verdict::Silent => {}
            Verdict::NoPrediction => refused.push(format!(
                "{} reports a measurement and has no `Predicted:` line above it",
                short(&body, sha)
            )),
            Verdict::NoMeasurement => refused.push(format!(
                "{} has a `Predicted:` line and no `Measured:` line beside it",
                short(&body, sha)
            )),
        }
    }
    if refused.is_empty() {
        println!(
            "xtask predictions: {} commit(s) in {range} carry a prediction for every number they report",
            commits.len()
        );
        return 0;
    }
    for line in &refused {
        eprintln!("xtask predictions: {line}");
    }
    eprintln!(
        "xtask predictions: rule 9 wants `Predicted:` with the derivation and `Measured:` with \
         what the code produced, and the body to say which was wrong when they differ"
    );
    1
}

fn message(root: &Path, sha: &str) -> Option<String> {
    let out = Command::new("git")
        .args(["log", "-1", "--format=%B", sha])
        .current_dir(root)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

fn short(body: &str, sha: &str) -> String {
    let subject = body.lines().next().unwrap_or("").trim();
    let sha: String = sha.chars().take(7).collect();
    format!("{sha} {subject}")
}

#[cfg(test)]
mod tests {
    use super::{classify, Verdict};

    /// The body that occurs: a run happened, a number came out, and the body
    /// reports it with nothing predicted before it.
    #[test]
    fn a_measured_number_with_no_prediction_is_refused() {
        let body = "fix the rtf footnote\n\nThe suite prints 12 passed, 0 failed, so the \
                    footnote reaches the document now.\n";
        assert_eq!(classify(body), Verdict::NoPrediction);
    }

    /// The same body with both lines is the rule working, whatever the two
    /// numbers say: being wrong is not what the rule refuses.
    #[test]
    fn a_prediction_beside_the_measurement_passes_even_when_they_differ() {
        let body = "fix the rtf footnote\n\nPredicted: 12 passed, from the run on the old tree\n\
                    Measured: 11 passed, 1 failed\n";
        assert_eq!(classify(body), Verdict::Predicted);
    }

    /// Half the pair is not the pair.
    #[test]
    fn a_prediction_with_no_measurement_is_refused_differently() {
        let body = "fix the rtf footnote\n\nPredicted: 12 passed, from the run on the old tree\n";
        assert_eq!(classify(body), Verdict::NoMeasurement);
    }

    /// A body that says it did not predict is not a body that forgot to. The
    /// shape that must stay refused is the same body with the declaration gone.
    #[test]
    fn a_declared_no_prediction_is_not_a_missing_one() {
        let body = "ci: install the tool the suite reads\n\nNo-prediction: whether a hosted \
                    runner can install it is not a decision this tree makes.\nMeasured: the job \
                    installed it and printed the version.\n";
        assert_eq!(classify(body), Verdict::Declared);
    }

    /// A reference is not a measurement, or the rule would fire on every patch
    /// that names a rule or a step.
    #[test]
    fn a_number_with_no_unit_is_not_a_measurement() {
        let body = "contributing: rule 3 and step 2\n\nThe gate has 7 steps and this names rule 3.\n";
        assert_eq!(classify(body), Verdict::Silent);
    }
}
