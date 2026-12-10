//! The codes a PDF content-stream string carries, read the way its font says.
//!
//! A string in a content stream is bytes, and how many of them make one code is
//! the font's decision: one for a simple font, two for a composite one, and the
//! codespace can make it vary inside a single string. Both the rasteriser and
//! the extractor walk that rule, and the walk is the same walk, so it is written
//! once here and each font says only what it knows: how long a code is at a
//! position, what advance the document states for it, and, when a glyph is
//! drawn from it, which character it stands for.

/// What a font has to say for its codes to be walked.
pub trait CodeFont {
    /// How many bytes the code starting at `i` spends, or 0 to end the walk.
    fn code_len(&self, bytes: &[u8], i: usize) -> usize;

    /// The advance the document states for a code, in thousandths of an em.
    ///
    /// `f64` because the extractor carries the document's own numbers and a
    /// narrowing here would show up in its text positions.
    fn width_of(&self, code: u32) -> f64;

    /// The character a code stands for when its glyph is drawn. A font that
    /// only reads text has nothing to say, so it says nothing.
    fn char_of(&self, code: u32) -> Option<char> {
        let _ = code;
        None
    }
}

/// One code of a string, with everything the font says about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Code {
    /// The code itself, the bytes read big-endian.
    pub code: u32,
    /// How many bytes it spent.
    pub len: usize,
    /// The stated advance, in thousandths of an em.
    pub width: f64,
    /// The character it stands for when drawn, where the font can name one.
    pub ch: Option<char>,
}

/// The codes of one string, in order.
pub struct Codes<'a, F: ?Sized> {
    font: &'a F,
    bytes: &'a [u8],
    i: usize,
}

impl<'a, F: CodeFont + ?Sized> Codes<'a, F> {
    pub fn new(font: &'a F, bytes: &'a [u8]) -> Codes<'a, F> {
        Codes { font, bytes, i: 0 }
    }
}

impl<F: CodeFont + ?Sized> Iterator for Codes<'_, F> {
    type Item = Code;

    fn next(&mut self) -> Option<Code> {
        if self.i >= self.bytes.len() {
            return None;
        }
        let len = self.font.code_len(self.bytes, self.i);
        if len == 0 || self.i + len > self.bytes.len() {
            return None;
        }
        let mut code: u32 = 0;
        for b in self.bytes.get(self.i..self.i + len).unwrap_or(&[]) {
            code = (code << 8) | u32::from(*b);
        }
        self.i += len;
        Some(Code {
            code,
            len,
            width: self.font.width_of(code),
            ch: self.font.char_of(code),
        })
    }
}
