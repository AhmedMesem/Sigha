#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inline {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

impl Inline {
    pub fn new(text: impl Into<String>) -> Self {
        Inline {
            text: text.into(),
            bold: false,
            italic: false,
            code: false,
            link: None,
        }
    }
    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CellKind {
    #[default]
    Text,
    Number,
    Date,
    Bool,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Merge {
    pub first_row: u32,
    pub first_col: u32,
    pub last_row: u32,
    pub last_col: u32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    
    pub text: String,
    pub kind: CellKind,
    
    pub inferred: bool,
    
    pub merge: Option<Merge>,
}

impl Cell {
    pub fn text(text: impl Into<String>) -> Self {
        Cell {
            text: text.into(),
            ..Default::default()
        }
    }
    pub fn with_kind(mut self, kind: CellKind) -> Self {
        self.kind = kind;
        self
    }
    pub fn inferred(mut self) -> Self {
        self.inferred = true;
        self
    }
}

impl From<&str> for Cell {
    fn from(s: &str) -> Self {
        Cell::text(s)
    }
}

impl From<String> for Cell {
    fn from(s: String) -> Self {
        Cell::text(s)
    }
}

impl std::fmt::Display for Cell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(u8, Vec<Inline>),
    Para(Vec<Inline>),
    List {
        ordered: bool,
        items: Vec<(u8, Vec<Inline>)>,
    },
    Code(String),
    Quote(Vec<Inline>),
    Table {
        header: Option<Vec<Cell>>,
        rows: Vec<Vec<Cell>>,
        
        rtl: bool,
        
        name: Option<String>,
        
        hidden: bool,
    },
    Rule,
    Image {
        alt: String,
        
        src: String,
        
        data: Option<ImageData>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageData {
    
    pub media_type: String,
    pub bytes: Vec<u8>,
    
    pub width_emu: Option<u64>,
    pub height_emu: Option<u64>,
}

impl Block {
    
    pub fn table(header: Option<Vec<String>>, rows: Vec<Vec<String>>) -> Block {
        Block::table_in(header, rows, false)
    }

    pub fn table_in(
        header: Option<Vec<String>>,
        rows: Vec<Vec<String>>,
        rtl: bool,
    ) -> Block {
        Block::table_of(
            header.map(|h| h.into_iter().map(Cell::from).collect()),
            rows.into_iter().map(|r| r.into_iter().map(Cell::from).collect()).collect(),
            rtl,
        )
    }

    pub fn table_of(header: Option<Vec<Cell>>, rows: Vec<Vec<Cell>>, rtl: bool) -> Block {
        Block::Table { header, rows, rtl, name: None, hidden: false }
    }

    pub fn table_rtl(&self) -> bool {
        match self {
            Block::Table { rtl, .. } => *rtl,
            _ => false,
        }
    }

    pub fn table_text(
        header: &Option<Vec<Cell>>,
        rows: &[Vec<Cell>],
    ) -> (Option<Vec<String>>, Vec<Vec<String>>) {
        let head = header
            .as_ref()
            .map(|h| h.iter().map(|c| shown_number(&c.text)).collect());
        let body = rows
            .iter()
            .map(|r| r.iter().map(|c| shown_number(&c.text)).collect())
            .collect();
        (head, body)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Doc {
    pub title: Option<String>,
    pub blocks: Vec<Block>,
    
    pub date1904: bool,
}

pub type TableBuf = (Option<Vec<String>>, Vec<Vec<String>>);

pub fn plain(s: &str) -> Vec<Inline> {
    vec![Inline::new(s)]
}

pub fn text_of(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for i in inlines {
        out.push_str(&i.text);
    }
    out
}

impl Doc {
    pub fn new() -> Self {
        Doc {
            title: None,
            blocks: Vec::new(),
            date1904: false,
        }
    }
    
    pub fn dedupe_headings(&mut self) {
        let mut last: Option<String> = None;
        let mut keep: Vec<bool> = Vec::with_capacity(self.blocks.len());
        for b in &self.blocks {
            match b {
                Block::Heading(_, inl) => {
                    let t = text_of(inl).trim().to_string();
                    let dup = last.as_deref() == Some(t.as_str());
                    keep.push(!dup);
                    if !dup {
                        last = Some(t);
                    }
                }
                _ => {
                    
                    last = None;
                    keep.push(true);
                }
            }
        }
        let mut i = 0;
        self.blocks.retain(|_| {
            let k = keep.get(i).copied().unwrap_or(true);
            i += 1;
            k
        });
    }

    pub fn push(&mut self, b: Block) {
        self.blocks.push(b);
    }
    pub fn push_para(&mut self, text: impl Into<String>) {
        let t = text.into();
        if !t.trim().is_empty() {
            self.blocks.push(Block::Para(plain(&t)));
        }
    }
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
    
    pub fn text_len(&self) -> usize {
        let mut n = 0;
        for b in &self.blocks {
            n += match b {
                Block::Heading(_, i) => text_of(i).len(),
                Block::Para(i) => text_of(i).len(),
                Block::List { items, .. } => items.iter().map(|(_, i)| text_of(i).len()).sum(),
                Block::Code(c) => c.len(),
                Block::Quote(i) => text_of(i).len(),
                Block::Table { rows, .. } => {
                    rows.iter().map(|r| r.iter().map(|c| c.text.len()).sum::<usize>()).sum()
                }
                Block::Rule => 0,
                Block::Image { alt, .. } => alt.len(),
            };
        }
        n
    }
}

/// A number a person can read. A stored double printed to its last bit is not a
/// value anybody wrote on purpose: `0.93827160493827155` is 93.8% in the sheet,
/// and six significant digits is as much of it as a table needs. Anything that
/// is not a plain decimal number comes back untouched.
pub fn shown_number(s: &str) -> String {
    let t = s.trim();
    if t.len() < 8 {
        return s.to_string();
    }
    let Ok(v) = t.parse::<f64>() else { return s.to_string() };
    if !v.is_finite() {
        return s.to_string();
    }
    if v == 0.0 {
        return "0".to_string();
    }
    let magnitude = v.abs().log10().floor() as i32;
    let decimals = (6 - 1 - magnitude).clamp(0, 12) as usize;
    let mut out = format!("{:.*}", decimals, v);
    if out.contains('.') {
        while out.ends_with('0') {
            out.pop();
        }
        if out.ends_with('.') {
            out.pop();
        }
    }
    out
}
