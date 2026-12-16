//! Source locations shared by the lexer, parser, and code generator.

use std::fmt;

/// A half-open byte range in a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        debug_assert!(start <= end);
        Self { start, end }
    }

    pub fn join(self, other: Span) -> Span {
        Span::new(self.start.min(other.start), self.end.max(other.end))
    }

    pub fn is_empty(self) -> bool {
        self.start == self.end
    }
}

/// Maps byte offsets to one-based line and column numbers.
pub struct SourceMap<'a> {
    bytes: &'a [u8],
    line_starts: Vec<usize>,
}

impl<'a> SourceMap<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        let mut line_starts = vec![0];
        for (i, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' {
                line_starts.push(i + 1);
            }
        }
        Self { bytes, line_starts }
    }

    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let offset = offset.min(self.bytes.len());
        let line = match self.line_starts.binary_search(&offset) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1),
        };
        (line + 1, offset - self.line_starts[line] + 1)
    }

    pub fn line_text(&self, line_number: usize) -> &str {
        let index = line_number.saturating_sub(1);
        let start = *self.line_starts.get(index).unwrap_or(&0);
        let end = self
            .line_starts
            .get(index + 1)
            .copied()
            .unwrap_or(self.bytes.len());
        let mut end = end.min(self.bytes.len());
        while end > start && matches!(self.bytes[end - 1], b'\n' | b'\r') {
            end -= 1;
        }
        // Tangle output and the sources of this project are ASCII.  For
        // malformed input, a lossy rendering is much friendlier than an
        // error in the diagnostic path.
        std::str::from_utf8(&self.bytes[start..end]).unwrap_or("<non-UTF-8 source line>")
    }
}

fn render_location(map: &SourceMap<'_>, span: Span) -> String {
    let (line, column) = map.line_col(span.start);
    let text = map.line_text(line);
    let mut out = format!("{line}:{column}: {text}\n");
    // Keep the caret under the first byte even for tabs: a tab is shown as
    // a single space in the gutter, just as in most small compilers.
    for byte in text.bytes().take(column.saturating_sub(1)) {
        out.push(if byte == b'\t' { '\t' } else { ' ' });
    }
    out.push('^');
    out
}

/// A diagnostic that knows both its source location and the offending text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
        }
    }

    pub fn render(&self, source: &[u8]) -> String {
        let map = SourceMap::new(source);
        format!(
            "error: {}\n{}",
            self.message,
            render_location(&map, self.span)
        )
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at {:?}", self.message, self.span)
    }
}

impl std::error::Error for Diagnostic {}
