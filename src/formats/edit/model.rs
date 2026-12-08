


















use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;



#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Span {
        Span { start, end }
    }

    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    
    pub fn of<'a>(&self, bytes: &'a [u8]) -> Option<&'a [u8]> {
        bytes.get(self.start..self.end)
    }
}


#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartId(pub usize);


#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartKind {
    
    Xml,
    
    Relationships,
    
    ContentTypes,
    
    Binary,
}


pub struct Part {
    pub name: String,
    pub kind: PartKind,
    pub bytes: Arc<Vec<u8>>,
}

impl Part {
    pub fn new(name: impl Into<String>, kind: PartKind, bytes: Vec<u8>) -> Part {
        Part { name: name.into(), kind, bytes: Arc::new(bytes) }
    }
}



#[derive(Default)]
pub struct Source {
    parts: Vec<Part>,
    
    
    
    container: Option<Arc<Vec<u8>>>,
}

impl Source {
    pub fn new(parts: Vec<Part>) -> Source {
        Source { parts, container: None }
    }

    
    pub fn with_container(parts: Vec<Part>, container: Vec<u8>) -> Source {
        Source { parts, container: Some(Arc::new(container)) }
    }

    
    pub fn container(&self) -> Option<&[u8]> {
        self.container.as_ref().map(|b| b.as_slice())
    }

    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    pub fn len(&self) -> usize {
        self.parts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    pub fn find(&self, name: &str) -> Option<PartId> {
        self.parts.iter().position(|p| p.name == name).map(PartId)
    }

    pub fn part(&self, id: PartId) -> Option<&Part> {
        self.parts.get(id.0)
    }

    pub fn bytes(&self, id: PartId) -> Option<&[u8]> {
        self.parts.get(id.0).map(|p| p.bytes.as_slice())
    }
}


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Address {
    
    #[default]
    New,
    
    Part { part: PartId, span: Span },
    
    Object { num: u32, span: Span },
    
    Blob { part: PartId },
}


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retained {
    
    
    pub at_child: usize,
    pub part: PartId,
    pub span: Span,
    
    pub note: &'static str,
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    
    Text,
    
    Table,
    
    Image,
    
    Shape,
    
    
    Group,
    
    Opaque,
}




#[derive(Clone, Debug, Default, PartialEq)]
pub enum Props {
    #[default]
    None,
    Word(WordProps),
    Sheet(SheetProps),
    Slide(SlideProps),
    Page(PageProps),
    Raster(RasterProps),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WordProps {
    
    pub style: Option<String>,
    pub numbered: bool,
    pub section_break: bool,
    pub alignment: Option<Align>,
    
    pub rtl: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetProps {
    pub row: u32,
    pub col: u32,
    pub formula: Option<String>,
    pub number_format: Option<String>,
    pub merge_anchor: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlideProps {
    pub placeholder: Option<String>,
    pub z: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageProps {
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotate: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    Raster,
    Group,
    Adjustment,
    Fill,
    Text,
    Shape,
    Smart,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RasterProps {
    pub layer: LayerKind,
    pub opacity: f32,
    pub blend: Option<String>,
    pub mask: bool,
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub size_pt: Option<f32>,
    pub color: Option<[u8; 3]>,
    pub font: Option<String>,
    pub rtl: Option<bool>,
    pub link: Option<String>,
}


#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    pub style: RunStyle,
    pub addr: Address,
}

impl Run {
    pub fn new(text: impl Into<String>, addr: Address) -> Run {
        Run { text: text.into(), style: RunStyle::default(), addr }
    }
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    
    pub media_type: String,
    pub width_emu: Option<u64>,
    pub height_emu: Option<u64>,
}

pub struct Node {
    pub kind: NodeKind,
    pub children: Vec<NodeId>,
    pub addr: Address,
    pub retained: Vec<Retained>,
    pub props: Props,
    
    pub runs: Vec<Run>,
    
    pub media: Option<Media>,
}

impl Node {
    pub fn new(kind: NodeKind, addr: Address) -> Node {
        Node { kind, children: Vec::new(), addr, retained: Vec::new(), props: Props::None, runs: Vec::new(), media: None }
    }

    
    pub fn text(&self) -> String {
        let mut out = String::new();
        for r in &self.runs {
            out.push_str(&r.text);
        }
        out
    }

    
    
    
    pub fn set_text(&mut self, text: &str) -> Result<(), String> {
        let first = self.runs.first_mut().ok_or_else(|| {
            "the paragraph has no run to hold text, so nothing was changed (refused: edit_readonly_no_run)".to_string()
        })?;
        first.text = text.to_string();
        for run in self.runs.iter_mut().skip(1) {
            run.text.clear();
        }
        Ok(())
    }
}


#[derive(Default)]
pub struct Tree {
    nodes: Vec<Node>,
    roots: Vec<NodeId>,
}

impl Tree {
    pub fn new() -> Tree {
        Tree::default()
    }

    pub fn push(&mut self, node: Node) -> NodeId {
        let id = NodeId(self.nodes.len());
        self.nodes.push(node);
        id
    }

    pub fn push_root(&mut self, node: Node) -> NodeId {
        let id = self.push(node);
        self.roots.push(id);
        id
    }

    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.0)
    }

    pub fn get_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.get_mut(id.0)
    }

    pub fn roots(&self) -> &[NodeId] {
        &self.roots
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn ids(&self) -> impl Iterator<Item = NodeId> {
        (0..self.nodes.len()).map(NodeId)
    }

    
    pub fn walk(&self) -> Vec<NodeId> {
        let mut out = Vec::with_capacity(self.nodes.len());
        let mut stack: Vec<NodeId> = self.roots.iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            out.push(id);
            if let Some(node) = self.get(id) {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        out
    }
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_parts: u64,
    pub max_part: u64,
    pub max_total: u64,
}

impl Limits {
    
    
    pub const DOCUMENT: Limits = Limits { max_parts: 20_000, max_part: 64 << 20, max_total: 192 << 20 };
}

impl Default for Limits {
    fn default() -> Limits {
        Limits::DOCUMENT
    }
}


pub struct EditDoc {
    pub source: Source,
    pub tree: Tree,
    pub limits: Limits,
    overlay: BTreeMap<PartId, Vec<u8>>,
    edited: BTreeSet<NodeId>,
}

impl EditDoc {
    pub fn new(source: Source, tree: Tree, limits: Limits) -> EditDoc {
        EditDoc { source, tree, limits, overlay: BTreeMap::new(), edited: BTreeSet::new() }
    }

    
    pub fn bytes_of(&self, id: PartId) -> Option<&[u8]> {
        match self.overlay.get(&id) {
            Some(bytes) => Some(bytes.as_slice()),
            None => self.source.bytes(id),
        }
    }

    pub fn set_part(&mut self, id: PartId, bytes: Vec<u8>) {
        self.overlay.insert(id, bytes);
    }

    pub fn is_overlaid(&self, id: PartId) -> bool {
        self.overlay.contains_key(&id)
    }

    pub fn mark_edited(&mut self, id: NodeId) {
        self.edited.insert(id);
    }

    pub fn clear_edited(&mut self) {
        self.edited.clear();
    }

    
    pub fn edited(&self) -> Vec<NodeId> {
        self.edited.iter().copied().collect()
    }

    pub fn is_edited(&self, id: NodeId) -> bool {
        self.edited.contains(&id)
    }
}

