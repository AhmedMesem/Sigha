





use crate::model::Doc;
use crate::util::Res;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    
    Direct,
    
    Ai,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Direct => "normal",
            Mode::Ai => "AI",
        }
    }
    pub fn parse(s: &str) -> Option<Mode> {
        match s.to_ascii_lowercase().as_str() {
            "normal" | "direct" | "fast" => Some(Mode::Direct),
            "ai" | "smart" => Some(Mode::Ai),
            _ => None,
        }
    }
}


pub struct Ctx<'a> {
    pub source_kind: &'a str,
    pub lang: &'a str,
}

pub trait Enhancer: Send + Sync {
    fn id(&self) -> &'static str;
    
    fn description(&self) -> &'static str;
    
    fn clean_text(&self, text: &str, ctx: &Ctx) -> Res<String>;
    
    fn improve(&self, doc: &mut Doc, ctx: &Ctx) -> Res<()>;
}

pub struct Direct;

impl Enhancer for Direct {
    fn id(&self) -> &'static str {
        "direct"
    }
    fn description(&self) -> &'static str {
        "Normal: convert as-is. Fast, no models."
    }
    fn clean_text(&self, text: &str, _ctx: &Ctx) -> Res<String> {
        Ok(text.to_string())
    }
    fn improve(&self, _doc: &mut Doc, _ctx: &Ctx) -> Res<()> {
        Ok(())
    }
}






pub struct AiNotWired;

impl Enhancer for AiNotWired {
    fn id(&self) -> &'static str {
        "ai-not-wired"
    }
    fn description(&self) -> &'static str {
        "AI: not wired in v1 (see src/enhance.rs). Falls back to normal."
    }
    fn clean_text(&self, text: &str, _ctx: &Ctx) -> Res<String> {
        Ok(text.to_string())
    }
    fn improve(&self, _doc: &mut Doc, _ctx: &Ctx) -> Res<()> {
        Ok(())
    }
}

pub fn for_mode(mode: Mode) -> Box<dyn Enhancer> {
    match mode {
        Mode::Direct => Box::new(Direct),
        Mode::Ai => Box::new(AiNotWired),
    }
}
