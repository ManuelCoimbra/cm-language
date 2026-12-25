//! Diagnostics: source positions, error collection and rendering.
//!
//! All files of a program share one offset space: each file is placed after the previous one,
//! so a `Span` alone says which file it is in.

use std::fmt::Write as _;

/// A byte range in the program's sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Span {
    pub lo: usize,
    pub hi: usize,
}

impl Span {
    pub fn new(lo: usize, hi: usize) -> Span {
        Span { lo, hi }
    }
    pub fn to(self, other: Span) -> Span {
        Span::new(self.lo.min(other.lo), self.hi.max(other.hi))
    }
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
    pub notes: Vec<String>,
    /// The program is right all the same.
    pub warning: bool,
}

impl Diagnostic {
    pub fn severity(&self) -> &'static str {
        if self.warning { "warning" } else { "error" }
    }
}

#[derive(Default)]
pub struct Diagnostics {
    pub items: Vec<Diagnostic>,
}

fn shown(text: impl Into<String>) -> String {
    text.into().replace(crate::ast::PARAM_MARK, "")
}

impl Diagnostics {
    pub fn error(&mut self, span: Span, message: impl Into<String>) {
        self.items.push(Diagnostic { span, message: shown(message), notes: Vec::new(), warning: false });
    }
    pub fn error_note(&mut self, span: Span, message: impl Into<String>, note: impl Into<String>) {
        self.items.push(Diagnostic {
            span,
            message: shown(message),
            notes: vec![shown(note)],
            warning: false,
        });
    }
    pub fn has_errors(&self) -> bool {
        !self.items.is_empty()
    }
}

/// In the order of the source, each once.
pub fn sorted(mut items: Vec<Diagnostic>) -> Vec<Diagnostic> {
    items.sort_by_key(|d| d.span.lo);
    items.dedup_by(|a, b| a.span == b.span && a.message == b.message);
    items
}

struct SourceFile {
    path: String,
    src: String,
    /// Offset of the file's first byte in the shared offset space.
    base: usize,
    line_starts: Vec<usize>,
    /// How many characters start before each `STEP` bytes, for the places in long lines.
    counts: Vec<usize>,
}

const STEP: usize = 256;

/// How many bytes of a line an error shows.
const SHOWN: usize = 360;

impl SourceFile {
    /// How many characters start before this byte.
    fn before(&self, at: usize) -> usize {
        self.counts[at / STEP] + starts(&self.src.as_bytes()[at / STEP * STEP..at])
    }

    /// From 1, counted in characters.
    fn column(&self, start: usize, at: usize) -> usize {
        1 + if at - start < STEP { starts(&self.src.as_bytes()[start..at]) } else { self.before(at) - self.before(start) }
    }
}

/// Every byte of a character but the first is one that no character starts with.
fn starts(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| b & 192 != 128).count()
}

/// The program's source files; maps offsets to files, lines and columns.
#[derive(Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    /// The path of the file that has this position.
    pub fn path_at(&self, at: usize) -> &str {
        self.files.get(self.file_index(at)).map_or("", |f| &f.path)
    }

    /// Where the next file will start.
    pub fn end(&self) -> usize {
        self.files.last().map_or(0, |f| f.base + f.src.len() + 1)
    }

    /// Adds a file and returns its base offset.
    pub fn add(&mut self, path: &str, src: &str) -> usize {
        // One byte of gap, so a span at the end of one file is not the start of the next.
        let base = self.end();
        let mut line_starts = vec![0];
        let (mut counts, mut count) = (vec![0], 0);
        for (i, b) in src.bytes().enumerate() {
            count += usize::from(b & 192 != 128);
            if (i + 1) % STEP == 0 {
                counts.push(count);
            }
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        self.files.push(SourceFile { path: path.to_string(), src: src.to_string(), base, line_starts, counts });
        base
    }

    /// Display paths of all files, in the order they were added.
    pub fn paths(&self) -> Vec<&str> {
        self.files.iter().map(|f| f.path.as_str()).collect()
    }

    fn file_index(&self, offset: usize) -> usize {
        self.files.partition_point(|f| f.base <= offset).saturating_sub(1)
    }

    /// File index, 1-based line and column (column counted in characters).
    pub fn locate(&self, offset: usize) -> (usize, usize, usize) {
        let fi = self.file_index(offset);
        let f = &self.files[fi];
        let local = offset.saturating_sub(f.base).min(f.src.len());
        let line = match f.line_starts.binary_search(&local) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        (fi, line + 1, f.column(f.line_starts[line], local))
    }

    /// The path of the file, and the line and column as editors count them: from 0, and in units of UTF-16.
    pub fn place(&self, offset: usize) -> (&str, usize, usize) {
        let (fi, line, _) = self.locate(offset);
        let f = &self.files[fi];
        let local = offset.saturating_sub(f.base).min(f.src.len());
        let column = f.src[f.line_starts[line - 1]..local].chars().map(char::len_utf16).sum();
        (&f.path, line - 1, column)
    }

    /// Where a word is in the files.
    pub fn places_of(&self, word: &str) -> Vec<usize> {
        self.files.iter().flat_map(move |f| f.src.match_indices(word).map(|(i, _)| f.base + i)).collect()
    }

    /// The position at a place as editors give it: in the file that `is_file` says, from line 0, in units of UTF-16.
    pub fn offset(&self, is_file: impl Fn(&str) -> bool, line: usize, column: usize) -> Option<usize> {
        let f = self.files.iter().find(|f| is_file(&f.path))?;
        let start = *f.line_starts.get(line)?;
        let (mut at, mut units) = (start, 0);
        for c in f.src[start..].chars() {
            if units >= column || c == '\n' {
                break;
            }
            units += c.len_utf16();
            at += c.len_utf8();
        }
        Some(f.base + at)
    }

    /// The text of the file that has this position, and where that file starts.
    pub fn file_at(&self, at: usize) -> (&str, usize) {
        let f = &self.files[self.file_index(at)];
        (&f.src, f.base)
    }

    /// The line that has this position, in three parts: what stands for a start that is left out, what is shown before the
    /// position and from there, and what stands for the end. Of a long line only the part around the position is shown, so that
    /// many errors in it do not write it many times.
    fn line_text(&self, fi: usize, line: usize, offset: usize) -> (&str, &str, &str, &str) {
        let f = &self.files[fi];
        let start = f.line_starts[line - 1];
        let end = f.line_starts.get(line).copied().unwrap_or(f.src.len());
        let end = start + f.src[start..end].trim_end_matches(['\n', '\r']).len();
        let at = offset.saturating_sub(f.base).min(end);
        let (mut lo, mut hi) = (start, end);
        if end - start > SHOWN {
            lo = start.max(at.saturating_sub(SHOWN / 3));
            hi = end.min(lo + SHOWN);
            while !f.src.is_char_boundary(lo) {
                lo += 1;
            }
            while !f.src.is_char_boundary(hi) {
                hi -= 1;
            }
        }
        let cut = |more: bool| if more { "..." } else { "" };
        (cut(lo > start), &f.src[lo..at], &f.src[at..hi], cut(hi < end))
    }

    pub fn render(&self, d: &Diagnostic) -> String {
        let (fi, line, col) = self.locate(d.span.lo);
        let mut out = String::new();
        let _ = writeln!(out, "{}:{}:{}: {}: {}", self.files[fi].path, line, col, d.severity(), d.message);
        let (left_out, before, after, more) = self.line_text(fi, line, d.span.lo);
        let gutter = line.to_string().len();
        let _ = writeln!(out, "{:gutter$} |", "");
        let _ = writeln!(out, "{line} | {left_out}{before}{after}{more}");
        // Caret line: underline the span on its first line.
        let (efi, end_line, end_col) = self.locate(d.span.hi.max(d.span.lo));
        let width = if efi == fi && end_line == line && end_col > col { end_col - col } else { 1 };
        let width = if more.is_empty() { width } else { width.min(after.chars().count()) };
        let prefix: String = left_out.chars().chain(before.chars()).map(|c| if c == '\t' { '\t' } else { ' ' }).collect();
        let _ = writeln!(out, "{:gutter$} | {}{}", "", prefix, "^".repeat(width));
        for n in &d.notes {
            let _ = writeln!(out, "{:gutter$} = note: {}", "", n);
        }
        out
    }

    pub fn render_json(&self, d: &Diagnostic) -> String {
        let (fi, line, col) = self.locate(d.span.lo);
        let (_, end_line, end_col) = self.locate(d.span.hi);
        let notes: Vec<String> = d.notes.iter().map(|n| json_str(n)).collect();
        format!(
            "{{\"severity\":\"{}\",\"file\":{},\"line\":{},\"column\":{},\"end_line\":{},\"end_column\":{},\"message\":{},\"notes\":[{}]}}",
            d.severity(),
            json_str(&self.files[fi].path),
            line,
            col,
            end_line,
            end_col,
            json_str(&d.message),
            notes.join(",")
        )
    }
}

pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
