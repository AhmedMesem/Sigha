#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Effect {
    /// A knob that changes what this crate computes or what the model reads, so
    /// a number taken with it is not comparable to a number taken without it. A
    /// release build refuses an undocumented one: an answer a person can change
    /// by setting a variable is not the program's answer. This class outranks
    /// the one below, because a knob that changes the output changes the answer
    /// whether or not it also prints something.
    Numbers,
    /// A knob that only prints, times or dumps something. It cannot change the
    /// answer, so it is allowed wherever it is useful.
    Diagnostics,
}

pub struct Knob {
    pub name: &'static str,
    pub effect: Effect,
    
    pub documented: bool,
    pub what: &'static str,
}

pub const KNOBS: &[Knob] = &[
    
    Knob { name: "RUTRIX_PERM", effect: Effect::Numbers, documented: false,
        what: "patch-embedding reorder variant (0 is the validated order; 1-3 are permutations, 4+ transposes the grid)" },
    Knob { name: "RUTRIX_ROPE", effect: Effect::Numbers, documented: false,
        what: "vision 2-D rope variant (0 is NEOX pairs with the per-section frequency restart)" },
    Knob { name: "RUTRIX_EMB_SCALE", effect: Effect::Numbers, documented: false,
        what: "multiplier on the image embeddings before prefill (default 1.0)" },
    Knob { name: "RUTRIX_VL_FLAT", effect: Effect::Numbers, documented: false,
        what: "treat every vision token as a flat 1-D position instead of the 3-D grid" },
    Knob { name: "RUTRIX_PREFILL_LEGACY", effect: Effect::Numbers, documented: false,
        what: "old per-call scratch behaviour in the prefill GEMM" },
    Knob { name: "RUTRIX_INT_PREFILL", effect: Effect::Numbers, documented: false,
        what: "long-prompt prefill through the integer GEMM (default on; 0 turns it off)" },
    Knob { name: "RUTRIX_REPACK", effect: Effect::Numbers, documented: false,
        what: "repacked Q4K layout for the AVX2 kernel (default on; 0 turns it off)" },
    Knob { name: "RUTRIX_REPEAT_MINCHARS", effect: Effect::Numbers, documented: false,
        what: "how much text the repetition rule waits for before it looks (default 400)" },
    
    Knob { name: "RUTRIX_HEAD", effect: Effect::Numbers, documented: true,
        what: "restricted decode head (arabic): 102,020 of 151,936 rows" },
    Knob { name: "RUTRIX_Q8_SCALAR", effect: Effect::Numbers, documented: true,
        what: "scalar Q8 kernel instead of the repacked one, for A/B runs" },
    Knob { name: "RUTRIX_SCALAR_SOFTMAX", effect: Effect::Numbers, documented: true,
        what: "libm softmax instead of the vectorised one, for A/B runs" },
    Knob { name: "RUTRIX_REPEAT_CHARS", effect: Effect::Numbers, documented: true,
        what: "repetition window in characters (default 200)" },
    Knob { name: "RUTRIX_PAGE_CAP", effect: Effect::Numbers, documented: true,
        what: "hard ceiling on generated tokens (default 1024)" },
    
    Knob { name: "RUTRIX_PROFILE", effect: Effect::Diagnostics, documented: true,
        what: "per-stage timers on stderr" },
    // Listed only when the feature that compiles the switch in is on: in a
    // default build the name is not read at all, and check() should say so
    // rather than accept a variable nothing looks at.
    #[cfg(feature = "devtools")]
    Knob { name: "RUTRIX_VIT_DUMP", effect: Effect::Diagnostics, documented: false,
        what: "write ViT intermediates under this prefix" },
    Knob { name: "RUTRIX_ROPE_DEBUG", effect: Effect::Diagnostics, documented: false,
        what: "print how far the rope moved the query vector" },
    Knob { name: "RUTRIX_REPDEBUG", effect: Effect::Diagnostics, documented: false,
        what: "print the repetition check's state each time it runs" },
    Knob { name: "RUTRIX_TOP", effect: Effect::Diagnostics, documented: false,
        what: "print the top-5 logits once" },
    Knob { name: "RUTRIX_TOP_ALL", effect: Effect::Diagnostics, documented: false,
        what: "print the top-5 logits every 8 steps" },
    Knob { name: "RUTRIX_OUT", effect: Effect::Diagnostics, documented: false,
        what: "write the generated text to this path as it grows" },
    Knob { name: "RUTRIX_NO_SYS", effect: Effect::Numbers, documented: false,
        what: "drop the system prompt, which changes what the model reads and so what it answers" },
];

/// The rule a switch that is on unless it says otherwise follows.
///
/// Two knobs in this crate default to on: the integer prefill and the repacked
/// Q4K layout. Both are the fast path, so a default that moved to `false` would
/// put the shipped program on the slower kernel with every other test still
/// green, which is the failure this function exists to make impossible to write
/// by accident: the default lives in one place, and a test pins it.
pub fn on_unless_zero(v: Option<&str>) -> bool {
    v.map(|v| v != "0").unwrap_or(true)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    
    Allowed,
    
    AllowedButAnnounced,
    
    RefusedUndocumented,
    
    Unknown,
}

pub fn find(name: &str) -> Option<&'static Knob> {
    KNOBS.iter().find(|k| k.name == name)
}

pub fn verdict(name: &str, release: bool) -> Verdict {
    match find(name) {
        None => Verdict::Unknown,
        Some(k) => match (k.effect, k.documented, release) {
            (Effect::Diagnostics, _, _) => Verdict::Allowed,
            (Effect::Numbers, false, true) => Verdict::RefusedUndocumented,
            (Effect::Numbers, _, _) => Verdict::AllowedButAnnounced,
        },
    }
}

pub fn active() -> Vec<(&'static str, String)> {
    KNOBS
        .iter()
        .filter(|k| k.effect == Effect::Numbers)
        .filter_map(|k| std::env::var(k.name).ok().map(|v| (k.name, v)))
        .collect()
}

pub fn check() -> Result<(), String> {
    check_with(cfg!(debug_assertions))
}

pub fn check_with(debug: bool) -> Result<(), String> {
    let release = !debug;
    for (name, value) in std::env::vars() {
        if !name.starts_with("RUTRIX_") {
            continue;
        }
        match verdict(&name, release) {
            Verdict::Unknown => {
                return Err(format!(
                    "{name} is not a variable this build reads. Refusing rather than ignoring it: a \
                     name that is not read leaves you with default behaviour and no complaint. The \
                     list is in sigha-ocr/src/knobs.rs."
                ))
            }
            Verdict::RefusedUndocumented => {
                let what = find(&name).map(|k| k.what).unwrap_or("");
                return Err(format!(
                    "{name}={value} changes what this crate computes and is not documented \
                     ({what}). A number taken with it is not comparable to a number taken without \
                     it, so a release build refuses it; a debug build allows it and says so."
                ));
            }
            Verdict::Allowed | Verdict::AllowedButAnnounced => {}
        }
    }
    Ok(())
}

pub fn announcement() -> Option<String> {
    let act = active();
    if act.is_empty() {
        return None;
    }
    let list: Vec<String> = act.iter().map(|(n, v)| format!("{n}={v}")).collect();
    Some(format!(
        "sigha-ocr: {} set - numbers from this run are this run's, not the default path's",
        list.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_knob_that_changes_the_answer_is_refused_in_a_release_build() {
        // It drops the system prompt, so the model reads a different input and
        // says a different thing. A number taken with it is not comparable to a
        // number taken without it, which is the rule the Numbers class exists
        // for; printing is not what it does.
        assert_eq!(verdict("RUTRIX_NO_SYS", true), Verdict::RefusedUndocumented);
    }

    #[test]
    fn the_two_switches_that_default_on_stay_on_when_the_variable_is_unset() {
        // RUTRIX_INT_PREFILL (model.rs:653) and RUTRIX_REPACK (quant.rs:258)
        // are the fast path. Unset means on; only the literal "0" turns them off.
        assert!(on_unless_zero(None), "unset must mean on");
        assert!(on_unless_zero(Some("1")));
        assert!(on_unless_zero(Some("")));
        assert!(!on_unless_zero(Some("0")));
    }

    #[test]
    fn a_knob_that_only_prints_stays_allowed_in_a_release_build() {
        assert_eq!(verdict("RUTRIX_PROFILE", true), Verdict::Allowed);
        assert_eq!(verdict("RUTRIX_TOP", true), Verdict::Allowed);
    }
}
