






use crate::formats::edit::ledger::{Feature, Ledger};
use crate::formats::edit::model::{EditDoc, Limits, Source};




pub type Res<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    
    pub reads: bool,
    
    pub opens_for_edit: bool,
    
    pub saves_surgically: bool,
    
    pub writes_new: bool,
}

#[derive(Clone, Debug, Default)]
pub struct WriteOptions {
    
    
    pub acknowledged: Vec<Feature>,
}

#[derive(Clone, Debug)]
pub struct Written {
    pub bytes: Vec<u8>,
    
    pub parts_rewritten: Vec<String>,
    
    pub note: String,
}


pub trait FormatAdapter {
    
    fn family(&self) -> &'static str;

    fn capabilities(&self) -> Capabilities;

    
    
    fn open_for_edit(&self, source: Source, limits: Limits) -> Res<EditDoc>;

    
    
    fn write_edit(&self, doc: &EditDoc, opts: &WriteOptions) -> Res<Written>;

    
    
    
    fn losses(&self, doc: &EditDoc) -> Ledger;

    
    
    fn project(&self, doc: &EditDoc) -> crate::base::model::Doc;
}
