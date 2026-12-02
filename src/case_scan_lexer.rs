//! OpenFOAM dictionary text split into tokens the way OpenFOAM's own reader
//! splits it (`ISstream::read`), for [`super`]'s checks. Nothing is
//! evaluated: directives, macros and code blocks are returned as tokens.
//!
//! The rules followed:
//! - Whitespace separates tokens; `//` comments run to the end of the line,
//!   `/* … */` comments to the first `*/` (they do not nest).
//! - A string runs from `"` to the next `"` that is not escaped. A backslash
//!   toggles escaping, so `\"` is a quote inside the string and `\\"` ends
//!   it. A backslash before a line break continues the string; a bare line
//!   break inside a string is an error to OpenFOAM, and here it ends the
//!   string so the next line is read as entries again.
//! - `#{` starts a code block that runs to the first `#}`.
//! - `#name` is a directive and `$name` or `${…}` a macro, only at the start
//!   where a token starts; inside a word, `#` is part of the word.
//! - `;`, `{`, `}`, `(`, `)`, `[`, `]` and a `/` that starts no comment are
//!   punctuation; anything else up to them or whitespace is a word.
use std::borrow::Cow;

/// One token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok<'a> {
    /// A word or number as written.
    Word(&'a str),
    /// A quoted string, escapes worked out.
    Str(Cow<'a, str>),
    /// `#name`, with the `#`.
    Directive(&'a str),
    /// `$name` or `${…}`, with the `$`.
    Macro(&'a str),
    /// A `#{ … #}` block.
    Code,
    /// Punctuation.
    Punct(char),
}

/// A token and where it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token<'a> {
    pub tok: Tok<'a>,
    /// 1-based line.
    pub line: usize,
    /// Byte offset of its first character.
    pub start: usize,
}

pub struct Lexer<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
    line: usize,
}

/// Whether `c` ends a word (OpenFOAM's `word::valid`, and list brackets).
fn ends_word(c: u8) -> bool {
    c.is_ascii_whitespace()
        || matches!(
            c,
            b'"' | b'\'' | b';' | b'{' | b'}' | b'(' | b')' | b'[' | b']' | b'/'
        )
        || c == 0x0b
}

impl<'a> Lexer<'a> {
    pub fn new(text: &'a str) -> Self {
        Lexer {
            text,
            bytes: text.as_bytes(),
            at: 0,
            line: 1,
        }
    }

    /// Where the next token would start reading.
    pub fn offset(&self) -> usize {
        self.at
    }

    /// Skips to byte `to` (not backwards), counting lines.
    pub fn skip_to(&mut self, to: usize) {
        let to = to.min(self.bytes.len());
        if to > self.at {
            self.line += self.bytes[self.at..to]
                .iter()
                .filter(|b| **b == b'\n')
                .count();
            self.at = to;
        }
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.at + offset).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let c = self.peek(0)?;
        self.at += 1;
        if c == b'\n' {
            self.line += 1;
        }
        Some(c)
    }

    /// Whitespace and comments.
    fn skip_blank(&mut self) {
        while let Some(c) = self.peek(0) {
            if c.is_ascii_whitespace() || c == 0x0b {
                self.bump();
            } else if c == b'/' && self.peek(1) == Some(b'/') {
                while let Some(c) = self.peek(0) {
                    if c == b'\n' {
                        break;
                    }
                    self.bump();
                }
            } else if c == b'/' && self.peek(1) == Some(b'*') {
                self.bump();
                self.bump();
                loop {
                    match self.bump() {
                        None => break,
                        Some(b'*') if self.peek(0) == Some(b'/') => {
                            self.bump();
                            break;
                        }
                        _ => {}
                    }
                }
            } else {
                break;
            }
        }
    }

    fn word_end(&self, from: usize) -> usize {
        let mut end = from;
        while end < self.bytes.len() && !ends_word(self.bytes[end]) {
            end += 1;
        }
        end
    }

    fn string(&mut self) -> Cow<'a, str> {
        // At the opening quote.
        self.bump();
        let start = self.at;
        let mut escaped = false;
        let mut plain = true;
        let end;
        loop {
            match self.peek(0) {
                None => {
                    end = self.at;
                    break;
                }
                Some(b'\\') => {
                    escaped = !escaped;
                    plain = false;
                    self.bump();
                }
                Some(b'"') if escaped => {
                    escaped = false;
                    self.bump();
                }
                Some(b'"') => {
                    end = self.at;
                    self.bump();
                    break;
                }
                Some(b'\n') if escaped => {
                    escaped = false;
                    self.bump();
                }
                Some(b'\n') => {
                    end = self.at;
                    break;
                }
                Some(_) => {
                    escaped = false;
                    self.bump();
                }
            }
        }
        let raw = &self.text[start..end];
        if plain {
            return Cow::Borrowed(raw);
        }
        // `\"` is a quote, a backslash before a line break joins the lines;
        // other backslashes stay (OpenFOAM keeps them).
        let mut out = String::with_capacity(raw.len());
        let mut chars = raw.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\\' && matches!(chars.peek(), Some('"') | Some('\n')) {
                if chars.next() == Some('"') {
                    out.push('"');
                }
                continue;
            }
            out.push(c);
        }
        Cow::Owned(out)
    }
}

impl<'a> Iterator for Lexer<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        self.skip_blank();
        let c = self.peek(0)?;
        let start = self.at;
        let line = self.line;
        let tok = match c {
            b'"' => Tok::Str(self.string()),
            b'#' if self.peek(1) == Some(b'{') => {
                self.bump();
                self.bump();
                loop {
                    match self.bump() {
                        None => break,
                        Some(b'#') if self.peek(0) == Some(b'}') => {
                            self.bump();
                            break;
                        }
                        _ => {}
                    }
                }
                Tok::Code
            }
            b'$' if self.peek(1) == Some(b'{') => {
                self.bump();
                let mut depth = 0usize;
                while let Some(c) = self.bump() {
                    match c {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                Tok::Macro(&self.text[start..self.at])
            }
            b'#' | b'$' => {
                let end = self.word_end(start + 1);
                if end == start + 1 {
                    self.bump();
                    Tok::Punct(c as char)
                } else {
                    self.skip_to(end);
                    let text = &self.text[start..end];
                    if c == b'#' {
                        Tok::Directive(text)
                    } else {
                        Tok::Macro(text)
                    }
                }
            }
            c if ends_word(c) => {
                self.bump();
                Tok::Punct(c as char)
            }
            _ => {
                let end = self.word_end(start);
                // Not on a character boundary only past a non-ASCII byte;
                // delimiters are ASCII, so `end` always is one.
                self.skip_to(end);
                Tok::Word(&self.text[start..end])
            }
        };
        Some(Token { tok, line, start })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(text: &str) -> Vec<Tok<'_>> {
        Lexer::new(text).map(|t| t.tok).collect()
    }

    #[test]
    fn strings_follow_openfoam_s_escapes() {
        // \" stays inside the string; \\ then " ends it.
        assert_eq!(
            toks(r#"a "x\" // y" libs;"#),
            [
                Tok::Word("a"),
                Tok::Str(Cow::Owned("x\" // y".into())),
                Tok::Word("libs"),
                Tok::Punct(';'),
            ]
        );
        assert_eq!(
            toks(r#""x\\" libs"#),
            [Tok::Str(Cow::Borrowed(r"x\\")), Tok::Word("libs")]
        );
        // A bare line break ends a string: the next line is entries again.
        assert_eq!(
            toks("\"open\nlibs"),
            [Tok::Str(Cow::Borrowed("open")), Tok::Word("libs")]
        );
        // A backslash before the line break continues it.
        assert_eq!(
            toks("\"a\\\nlibs\" b"),
            [Tok::Str(Cow::Owned("alibs".into())), Tok::Word("b")]
        );
    }

    #[test]
    fn comments_directives_macros_and_code_blocks() {
        let text =
            "/* a \" b */ x // \"\n#calc \"1\";\n$FOAM_CASE ${a.b}\n#{ int x; // }\n #} y#z $ #";
        let found: Vec<(Tok, usize)> = Lexer::new(text).map(|t| (t.tok, t.line)).collect();
        assert_eq!(
            found,
            [
                (Tok::Word("x"), 1),
                (Tok::Directive("#calc"), 2),
                (Tok::Str(Cow::Borrowed("1")), 2),
                (Tok::Punct(';'), 2),
                (Tok::Macro("$FOAM_CASE"), 3),
                (Tok::Macro("${a.b}"), 3),
                (Tok::Code, 4),
                (Tok::Word("y#z"), 5),
                (Tok::Punct('$'), 5),
                (Tok::Punct('#'), 5),
            ]
        );
    }

    #[test]
    fn keywords_split_from_their_brackets() {
        assert_eq!(
            toks("{type coded;}libs(\"a\")"),
            [
                Tok::Punct('{'),
                Tok::Word("type"),
                Tok::Word("coded"),
                Tok::Punct(';'),
                Tok::Punct('}'),
                Tok::Word("libs"),
                Tok::Punct('('),
                Tok::Str(Cow::Borrowed("a")),
                Tok::Punct(')'),
            ]
        );
    }
}
