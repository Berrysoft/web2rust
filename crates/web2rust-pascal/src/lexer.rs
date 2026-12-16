//! Hand-written lexer for the Pascal emitted by Tangle.
//!
//! Tangle output is close to old-fashioned Pascal, but it is not "clean"
//! textbook input: module comments interrupt tokens, compiler directives
//! such as `{$C-,A+,D-}` sit in comments, keywords and identifiers are
//! case-insensitive, and quotes are escaped by doubling.  A small dedicated
//! lexer keeps those quirks in one place and makes every token carry a byte
//! span for diagnostics.

use crate::source::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Reserved words.
    Program,
    LabelKw,
    Type,
    Var,
    Procedure,
    Function,
    Begin,
    End,
    If,
    Then,
    Else,
    For,
    To,
    Downto,
    Do,
    While,
    Repeat,
    Until,
    Goto,
    Const,
    Packed,
    File,
    Of,
    Array,
    Record,
    Forward,
    Div,
    Mod,
    And,
    Or,
    Not,
    In,
    With,
    Case,
    Otherwise,
    Nil,
    True,
    False,

    // Names and literals.
    Ident(String),
    Integer(i64),
    Real(f64),
    StringLit(Vec<u8>),

    // Punctuation and operators.
    Semicolon,
    Comma,
    Colon,
    Assign,
    Dot,
    DotDot,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Plus,
    Minus,
    Star,
    Slash,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Caret,

    Eof,
}

impl TokenKind {
    /// A short description used in parser diagnostics.
    pub fn describe(&self) -> String {
        match self {
            TokenKind::Ident(name) => format!("identifier `{name}`"),
            TokenKind::Integer(value) => format!("integer `{value}`"),
            TokenKind::Real(value) => format!("real `{value}`"),
            TokenKind::StringLit(bytes) => {
                let shown: String = bytes
                    .iter()
                    .map(|&b| {
                        if b.is_ascii_graphic() || b == b' ' {
                            (b as char).to_string()
                        } else {
                            format!("\\x{b:02x}")
                        }
                    })
                    .collect();
                format!("string literal '{shown}'")
            }
            TokenKind::Eof => "end of file".to_owned(),
            other => format!("`{}`", other.keyword_or_symbol()),
        }
    }

    fn keyword_or_symbol(&self) -> &'static str {
        match self {
            TokenKind::Program => "program",
            TokenKind::LabelKw => "label",
            TokenKind::Type => "type",
            TokenKind::Var => "var",
            TokenKind::Procedure => "procedure",
            TokenKind::Function => "function",
            TokenKind::Begin => "begin",
            TokenKind::End => "end",
            TokenKind::If => "if",
            TokenKind::Then => "then",
            TokenKind::Else => "else",
            TokenKind::For => "for",
            TokenKind::To => "to",
            TokenKind::Downto => "downto",
            TokenKind::Do => "do",
            TokenKind::While => "while",
            TokenKind::Repeat => "repeat",
            TokenKind::Until => "until",
            TokenKind::Goto => "goto",
            TokenKind::Const => "const",
            TokenKind::Packed => "packed",
            TokenKind::File => "file",
            TokenKind::Of => "of",
            TokenKind::Array => "array",
            TokenKind::Record => "record",
            TokenKind::Forward => "forward",
            TokenKind::Div => "div",
            TokenKind::Mod => "mod",
            TokenKind::And => "and",
            TokenKind::Or => "or",
            TokenKind::Not => "not",
            TokenKind::In => "in",
            TokenKind::With => "with",
            TokenKind::Case => "case",
            TokenKind::Otherwise => "otherwise",
            TokenKind::Nil => "nil",
            TokenKind::True => "true",
            TokenKind::False => "false",
            TokenKind::Semicolon => ";",
            TokenKind::Comma => ",",
            TokenKind::Colon => ":",
            TokenKind::Assign => ":=",
            TokenKind::Dot => ".",
            TokenKind::DotDot => "..",
            TokenKind::LParen => "(",
            TokenKind::RParen => ")",
            TokenKind::LBracket => "[",
            TokenKind::RBracket => "]",
            TokenKind::Plus => "+",
            TokenKind::Minus => "-",
            TokenKind::Star => "*",
            TokenKind::Slash => "/",
            TokenKind::Equal => "=",
            TokenKind::NotEqual => "<>",
            TokenKind::Less => "<",
            TokenKind::LessEqual => "<=",
            TokenKind::Greater => ">",
            TokenKind::GreaterEqual => ">=",
            TokenKind::Caret => "^",
            TokenKind::Ident(_)
            | TokenKind::Integer(_)
            | TokenKind::Real(_)
            | TokenKind::StringLit(_)
            | TokenKind::Eof => "",
        }
    }
}

pub fn lex(source: &[u8]) -> Result<Vec<Token>, Diagnostic> {
    Lexer {
        source,
        pos: 0,
        tokens: Vec::new(),
    }
    .run()
}

struct Lexer<'a> {
    source: &'a [u8],
    pos: usize,
    tokens: Vec<Token>,
}

impl<'a> Lexer<'a> {
    fn run(mut self) -> Result<Vec<Token>, Diagnostic> {
        loop {
            self.skip_trivia()?;
            let start = self.pos;
            let Some(byte) = self.peek() else {
                self.tokens.push(Token {
                    kind: TokenKind::Eof,
                    span: Span::new(start, start),
                });
                return Ok(self.tokens);
            };
            let kind = match byte {
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.identifier()?,
                b'0'..=b'9' => self.number()?,
                b'\'' => self.string_literal()?,
                b';' => self.single(TokenKind::Semicolon),
                b',' => self.single(TokenKind::Comma),
                b':' => {
                    self.bump();
                    if self.eat(b'=') {
                        TokenKind::Assign
                    } else {
                        TokenKind::Colon
                    }
                }
                b'.' => {
                    self.bump();
                    if self.eat(b'.') {
                        TokenKind::DotDot
                    } else {
                        TokenKind::Dot
                    }
                }
                b'(' => self.single(TokenKind::LParen),
                b')' => self.single(TokenKind::RParen),
                b'[' => self.single(TokenKind::LBracket),
                b']' => self.single(TokenKind::RBracket),
                b'+' => self.single(TokenKind::Plus),
                b'-' => self.single(TokenKind::Minus),
                b'*' => self.single(TokenKind::Star),
                b'/' => self.single(TokenKind::Slash),
                b'=' => self.single(TokenKind::Equal),
                b'^' => self.single(TokenKind::Caret),
                b'<' => {
                    self.bump();
                    if self.eat(b'>') {
                        TokenKind::NotEqual
                    } else if self.eat(b'=') {
                        TokenKind::LessEqual
                    } else {
                        TokenKind::Less
                    }
                }
                b'>' => {
                    self.bump();
                    if self.eat(b'=') {
                        TokenKind::GreaterEqual
                    } else {
                        TokenKind::Greater
                    }
                }
                other => {
                    return Err(Diagnostic::new(
                        format!("unexpected character 0x{other:02x}"),
                        Span::new(start, start + 1),
                    ));
                }
            };
            self.tokens.push(Token {
                kind,
                span: Span::new(start, self.pos),
            });
        }
    }

    fn peek(&self) -> Option<u8> {
        self.source.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.source.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn eat(&mut self, expected: u8) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn single(&mut self, kind: TokenKind) -> TokenKind {
        self.bump();
        kind
    }

    fn skip_trivia(&mut self) -> Result<(), Diagnostic> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0b | 0x0c) => {
                    self.pos += 1;
                }
                Some(b'{') => self.skip_brace_comment()?,
                Some(b'(') if self.peek_at(1) == Some(b'*') => self.skip_paren_comment()?,
                _ => return Ok(()),
            }
        }
    }

    fn skip_brace_comment(&mut self) -> Result<(), Diagnostic> {
        let start = self.pos;
        self.pos += 1; // {
        while let Some(byte) = self.peek() {
            self.pos += 1;
            if byte == b'}' {
                return Ok(());
            }
        }
        Err(Diagnostic::new(
            "unterminated `{ ... }` comment",
            Span::new(start, self.pos),
        ))
    }

    fn skip_paren_comment(&mut self) -> Result<(), Diagnostic> {
        let start = self.pos;
        self.pos += 2; // (*
        while self.pos < self.source.len() {
            if self.peek() == Some(b'*') && self.peek_at(1) == Some(b')') {
                self.pos += 2;
                return Ok(());
            }
            self.pos += 1;
        }
        Err(Diagnostic::new(
            "unterminated `(* ... *)` comment",
            Span::new(start, self.pos),
        ))
    }

    fn identifier(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        while matches!(
            self.peek(),
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')
        ) {
            self.pos += 1;
        }
        let raw = &self.source[start..self.pos];
        let text = std::str::from_utf8(raw).map_err(|_| {
            Diagnostic::new("identifier is not valid ASCII", Span::new(start, self.pos))
        })?;
        let lowered = text.to_ascii_lowercase();
        let kind = match lowered.as_str() {
            "program" => TokenKind::Program,
            "label" => TokenKind::LabelKw,
            "type" => TokenKind::Type,
            "var" => TokenKind::Var,
            "procedure" => TokenKind::Procedure,
            "function" => TokenKind::Function,
            "begin" => TokenKind::Begin,
            "end" => TokenKind::End,
            "if" => TokenKind::If,
            "then" => TokenKind::Then,
            "else" => TokenKind::Else,
            "for" => TokenKind::For,
            "to" => TokenKind::To,
            "downto" => TokenKind::Downto,
            "do" => TokenKind::Do,
            "while" => TokenKind::While,
            "repeat" => TokenKind::Repeat,
            "until" => TokenKind::Until,
            "goto" => TokenKind::Goto,
            "const" => TokenKind::Const,
            "packed" => TokenKind::Packed,
            "file" => TokenKind::File,
            "of" => TokenKind::Of,
            "array" => TokenKind::Array,
            "record" => TokenKind::Record,
            "forward" => TokenKind::Forward,
            "div" => TokenKind::Div,
            "mod" => TokenKind::Mod,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            "in" => TokenKind::In,
            "with" => TokenKind::With,
            "case" => TokenKind::Case,
            "otherwise" => TokenKind::Otherwise,
            "nil" => TokenKind::Nil,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            _ => TokenKind::Ident(raw.iter().map(|&b| b as char).collect()),
        };
        Ok(kind)
    }

    fn number(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        let mut is_real = false;
        if self.peek() == Some(b'.') && matches!(self.peek_at(1), Some(b'0'..=b'9')) {
            is_real = true;
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let mut lookahead = 1;
            if matches!(self.peek_at(lookahead), Some(b'+' | b'-')) {
                lookahead += 1;
            }
            if matches!(self.peek_at(lookahead), Some(b'0'..=b'9')) {
                is_real = true;
                self.pos += lookahead;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
        }
        let raw = std::str::from_utf8(&self.source[start..self.pos])
            .expect("ASCII digits are valid UTF-8");
        if is_real {
            let value = raw.parse::<f64>().map_err(|_| {
                Diagnostic::new(
                    format!("real literal `{raw}` is not representable"),
                    Span::new(start, self.pos),
                )
            })?;
            return Ok(TokenKind::Real(value));
        }
        let value = raw.parse::<i64>().map_err(|_| {
            Diagnostic::new(
                format!("integer literal `{raw}` does not fit in a 64-bit integer"),
                Span::new(start, self.pos),
            )
        })?;
        Ok(TokenKind::Integer(value))
    }

    fn string_literal(&mut self) -> Result<TokenKind, Diagnostic> {
        let start = self.pos;
        self.pos += 1; // opening quote
        let mut value = Vec::new();
        loop {
            let Some(byte) = self.peek() else {
                return Err(Diagnostic::new(
                    "unterminated string literal",
                    Span::new(start, self.pos),
                ));
            };
            match byte {
                b'\n' | b'\r' => {
                    return Err(Diagnostic::new(
                        "newline in a string literal",
                        Span::new(start, self.pos),
                    ));
                }
                b'\'' => {
                    self.pos += 1;
                    if self.peek() == Some(b'\'') {
                        // A doubled quote denotes one embedded quote.
                        self.pos += 1;
                        value.push(b'\'');
                    } else {
                        return Ok(TokenKind::StringLit(value));
                    }
                }
                other => {
                    self.pos += 1;
                    value.push(other);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        lex(source.as_bytes())
            .expect("source should lex")
            .into_iter()
            .map(|token| token.kind)
            .collect()
    }

    #[test]
    fn keywords_are_case_insensitive_and_comments_are_trivia() {
        let tokens = kinds("{2:}PrOgRaM P; {hello} (* world *) BeGiN eNd.");
        assert_eq!(
            tokens,
            vec![
                TokenKind::Program,
                TokenKind::Ident("P".into()),
                TokenKind::Semicolon,
                TokenKind::Begin,
                TokenKind::End,
                TokenKind::Dot,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn doubled_quotes_inside_strings_become_one_quote() {
        let tokens = kinds("'can''t' '''' 'a'");
        assert_eq!(
            tokens,
            vec![
                TokenKind::StringLit(b"can't".to_vec()),
                TokenKind::StringLit(b"'".to_vec()),
                TokenKind::StringLit(b"a".to_vec()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn dotted_numbers_and_assignment_operators_are_lexed_separately() {
        let tokens = kinds("0..255 := <> <= >= ..");
        assert_eq!(
            tokens,
            vec![
                TokenKind::Integer(0),
                TokenKind::DotDot,
                TokenKind::Integer(255),
                TokenKind::Assign,
                TokenKind::NotEqual,
                TokenKind::LessEqual,
                TokenKind::GreaterEqual,
                TokenKind::DotDot,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn comments_inside_strings_are_not_comments() {
        let tokens = kinds("'a { b } c'");
        assert_eq!(
            tokens,
            vec![TokenKind::StringLit(b"a { b } c".to_vec()), TokenKind::Eof]
        );
    }

    #[test]
    fn token_spans_are_byte_offsets() {
        let tokens = lex(b"  hello world").unwrap();
        assert_eq!(tokens[0].span, Span::new(2, 7));
        assert_eq!(tokens[1].span, Span::new(8, 13));
    }
}
