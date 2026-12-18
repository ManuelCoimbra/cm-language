//! Diagnostics: source positions, error collection and rendering.

use std::fmt::Write as _;

/// A byte range in the source file.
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
}

#[derive(Default)]
pub struct Diagnostics {
    pub items: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn error(&mut self, span: Span, message: impl Into<String>) {
        self.items.push(Diagnostic { span, message: message.into(), notes: Vec::new() });
    }
    pub fn error_note(&mut self, span: Span, message: impl Into<String>, note: impl Into<String>) {
        self.items.push(Diagnostic {
            span,
            message: message.into(),
            notes: vec![note.into()],
        });
    }
    pub fn has_errors(&self) -> bool {
        !self.items.is_empty()
    }
}

/// Maps byte offsets to 1-based line and column numbers.
pub struct SourceMap<'a> {
    pub path: &'a str,
    pub src: &'a str,
    line_starts: Vec<usize>,
}

impl<'a> SourceMap<'a> {
    pub fn new(path: &'a str, src: &'a str) -> Self {
        let mut line_starts = vec![0];
        for (i, b) in src.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        SourceMap { path, src, line_starts }
    }

    /// 1-based line and column (column counted in characters).
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.src.len());
        let line = match self.line_starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let start = self.line_starts[line];
        let col = self.src[start..offset].chars().count() + 1;
        (line + 1, col)
    }

    fn line_text(&self, line: usize) -> &str {
        let start = self.line_starts[line - 1];
        let end = self.line_starts.get(line).copied().unwrap_or(self.src.len());
        self.src[start..end].trim_end_matches(['\n', '\r'])
    }

    pub fn render(&self, d: &Diagnostic) -> String {
        let (line, col) = self.line_col(d.span.lo);
        let mut out = String::new();
        let _ = writeln!(out, "{}:{}:{}: error: {}", self.path, line, col, d.message);
        let text = self.line_text(line);
        let gutter = line.to_string().len();
        let _ = writeln!(out, "{:gutter$} |", "");
        let _ = writeln!(out, "{line} | {text}");
        // Caret line: underline the span on its first line.
        let (end_line, end_col) = self.line_col(d.span.hi.max(d.span.lo));
        let width = if end_line == line && end_col > col { end_col - col } else { 1 };
        let prefix: String = text
            .chars()
            .take(col - 1)
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        let _ = writeln!(out, "{:gutter$} | {}{}", "", prefix, "^".repeat(width));
        for n in &d.notes {
            let _ = writeln!(out, "{:gutter$} = note: {}", "", n);
        }
        out
    }

    pub fn render_json(&self, d: &Diagnostic) -> String {
        let (line, col) = self.line_col(d.span.lo);
        let (end_line, end_col) = self.line_col(d.span.hi);
        let notes: Vec<String> = d.notes.iter().map(|n| json_str(n)).collect();
        format!(
            "{{\"severity\":\"error\",\"file\":{},\"line\":{},\"column\":{},\"end_line\":{},\"end_column\":{},\"message\":{},\"notes\":[{}]}}",
            json_str(self.path),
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
