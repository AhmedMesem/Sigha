//! Hyperlink targets: where a `HYPERLINK` field code points, and which targets may leave the
//! document, either followed by the OS or written into an exported HTML or Markdown file where a
//! browser would run them.
//!
//! Two separate questions, answered by two functions. [`is_web_or_mail_link`] is about what we
//! hand to the system when someone Ctrl-clicks, so it reads the address exactly as stored: a
//! leading space or a stray control character is not a link. [`is_safe_href`] is about what we
//! write into a file someone else's browser will open, so it reads the address the way that
//! browser would, dropping the characters exporters drop, and then allows only web, mail,
//! bookmark and relative targets.

/// The field keyword, in the length the gate slices so a huge field instruction is not scanned.
const KEYWORD: &str = "HYPERLINK";

/// Whether Ctrl/⌘+click may hand a document's hyperlink to the system: web and email links only,
/// so a document can't launch `file:` paths, programs or custom-scheme handlers. Exact: a leading
/// space or a control character makes it not a link.
pub fn is_web_or_mail_link(url: &str) -> bool {
    ["http:", "https:", "mailto:"].iter().any(|prefix| starts_with_ignoring_case(url, prefix))
}

/// Whether a hyperlink may be written as an `href` (or Markdown destination, RTF `HYPERLINK`
/// field, ODT `xlink:href`, LaTeX `\href`) in an exported file: a web or email link, a bookmark
/// (`#name`) or a relative path. Scripts (`javascript:`, `vbscript:`), `data:`, `file:` and every
/// other scheme are refused, read the way a browser reads a URL: ASCII control characters and
/// spaces are dropped first, so `java\nscript:` is a script. A protocol-relative reference
/// (`//host/…`) or a UNC path (`\\host\…`, or `//host` once backslashes are read as separators)
/// names another machine — following it on Windows leaks the user's NTLM credentials — so it is
/// refused too.
pub fn is_safe_href(url: &str) -> bool {
    let Some(read) = as_a_browser_reads(url) else { return false };
    if names_another_machine(&read) {
        return false;
    }
    match scheme(&read) {
        Some(scheme) => is_followable_scheme(&scheme),
        None => !read.is_empty(),
    }
}

/// `url` as a browser would read it: ASCII control characters and spaces gone, the way exporters
/// drop them when they write the link. `None` when the address holds a character exporters drop
/// but browsers do not (C1 controls, the noncharacters), because then the link we write would not
/// be the link we judged.
fn as_a_browser_reads(url: &str) -> Option<String> {
    let mut read = String::with_capacity(url.len());
    for c in url.chars() {
        if (c.is_control() && !c.is_ascii_control()) || matches!(c, '\u{FFFE}' | '\u{FFFF}') {
            return None;
        }
        if c.is_ascii_control() || c == ' ' {
            continue;
        }
        read.push(c);
    }
    Some(read)
}

/// Whether a cleaned address opens on a host on another machine: `//host` (protocol-relative) or
/// `\\host` (UNC), with `\` read as `/` the way Windows reads it.
fn names_another_machine(read: &str) -> bool {
    let mut chars = read.chars();
    let separator = |c: Option<char>| matches!(c, Some('/') | Some('\\'));
    separator(chars.next()) && separator(chars.next())
}

/// The scheme a browser would see in an already-cleaned address (RFC 3986 §3.1: a letter, then
/// letters, digits, `+`, `-` or `.`, up to the first `:`), lower-cased; `None` for a relative
/// reference.
fn scheme(read: &str) -> Option<String> {
    let (candidate, _) = read.split_once(':')?;
    let mut chars = candidate.chars();
    if !chars.next()?.is_ascii_alphabetic() {
        return None;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        return None;
    }
    Some(candidate.to_ascii_lowercase())
}

/// The schemes a link may leave the document through.
fn is_followable_scheme(scheme: &str) -> bool {
    matches!(scheme, "http" | "https" | "mailto")
}

/// Whether `url` begins with `prefix`, ASCII case aside, without slicing mid-character.
fn starts_with_ignoring_case(url: &str, prefix: &str) -> bool {
    url.get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// One word of a field code: its text, and whether it arrived in quotes.
struct Arg {
    text: String,
    quoted: bool,
}

impl Arg {
    /// A switch is an unquoted word opening with `\`. The same word in quotes is a value.
    fn is_switch(&self) -> bool {
        !self.quoted && self.text.starts_with('\\')
    }

    /// Whether this switch takes the word after it: `\l` names a bookmark, `\o` a tooltip, `\t`
    /// a frame, `\*` `\#` `\@` a format. `\m` and `\n` take none.
    fn takes_a_value(&self) -> bool {
        ["\\l", "\\o", "\\t", "\\*", "\\#", "\\@"].iter().any(|switch| self.text.eq_ignore_ascii_case(switch))
    }
}

/// A field code's words in order: the field's name, its switches and its arguments. In quotes a
/// backslash escapes the next character, as in Word.
struct Args<'a> {
    rest: std::iter::Peekable<std::str::Chars<'a>>,
}

impl Args<'_> {
    /// The text of a quoted word, from after its opening quote to its closing one or the end.
    fn quoted(&mut self) -> String {
        let mut text = String::new();
        while let Some(c) = self.rest.next() {
            match c {
                '"' => break,
                '\\' => {
                    if let Some(escaped) = self.rest.next() {
                        text.push(escaped);
                    }
                }
                other => text.push(other),
            }
        }
        text
    }
}

impl Iterator for Args<'_> {
    type Item = Arg;

    fn next(&mut self) -> Option<Arg> {
        loop {
            match self.rest.next()? {
                c if c.is_whitespace() => continue,
                '"' => return Some(Arg { text: self.quoted(), quoted: true }),
                first => {
                    let mut text = String::from(first);
                    while let Some(c) = self.rest.next_if(|c| !c.is_whitespace() && *c != '"') {
                        text.push(c);
                    }
                    return Some(Arg { text, quoted: false });
                }
            }
        }
    }
}

/// Where a `HYPERLINK` field code points, as a `w:hyperlink` reads: `url`, `url#bookmark` (`\l`)
/// or `#bookmark`. None for any other field, or one with no target. The target is returned as
/// written: applying [`is_safe_href`] is the caller's job.
pub fn hyperlink_target(instr: &str) -> Option<String> {
    // Only a `HYPERLINK` code is split into words (a field's instruction may run to megabytes).
    if !instr.trim_start().get(..KEYWORD.len()).is_some_and(|head| head.eq_ignore_ascii_case(KEYWORD)) {
        return None;
    }
    let mut args = Args { rest: instr.chars().peekable() }.peekable();
    let name = args.next()?;
    if name.quoted || !name.text.eq_ignore_ascii_case(KEYWORD) {
        return None;
    }
    let (mut address, mut bookmark) = (None, None);
    while let Some(arg) = args.next() {
        if !arg.is_switch() {
            // The first word that is not a switch is the address; later ones are its values.
            address = address.or(Some(arg.text));
            continue;
        }
        // A switch's value is the next word, unless that word is itself a switch.
        let value = if arg.takes_a_value() && args.peek().is_some_and(|next| !next.is_switch()) {
            args.next().map(|next| next.text)
        } else {
            None
        };
        if arg.text.eq_ignore_ascii_case("\\l") {
            bookmark = value.or(bookmark);
        }
    }
    let address = address.as_deref().map(str::trim).filter(|a| !a.is_empty());
    let bookmark = bookmark.as_deref().map(str::trim).map(|b| b.trim_start_matches('#')).filter(|b| !b.is_empty());
    match (address, bookmark) {
        // `\l` replaces a fragment the address already has, as in Word.
        (Some(address), Some(bookmark)) => {
            Some(format!("{}#{bookmark}", address.split_once('#').map_or(address, |(base, _)| base)))
        }
        (Some(address), None) => Some(address.to_string()),
        (None, Some(bookmark)) => Some(format!("#{bookmark}")),
        (None, None) => None,
    }
}
