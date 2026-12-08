





















pub mod adapter;
pub mod docx;
pub mod ledger;
pub mod model;

pub use adapter::{Capabilities, FormatAdapter, Res, WriteOptions, Written};
pub use docx::Docx;
pub use ledger::{Feature, Fidelity, Ledger, Loss};
pub use model::{Address, EditDoc, Limits, Node, NodeKind, Source, Span, Tree};
