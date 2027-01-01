use std::ops::Range;

/// Byte range into the source. Sources are ASCII, so bytes are columns too.
pub type Span = Range<usize>;

/// A rejected input, with the place to point at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub span: Span,
    pub message: String,
    pub help: Option<String>,
}

impl Error {
    pub(crate) fn new(span: Span, message: impl Into<String>) -> Error {
        Error { span, message: message.into(), help: None }
    }

    pub(crate) fn help(mut self, help: impl Into<String>) -> Error {
        self.help = Some(help.into());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tok<'a> {
    Word(&'a str),
    Number(&'a str),
    Ellipsis,
    Punct(char),
}

pub(crate) type Token<'a> = (Tok<'a>, Span);

pub(crate) fn lex(src: &str) -> Result<Vec<Token<'_>>, Error> {
    let bytes = src.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let byte = bytes[at];
        if byte.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        let tok = if is_word(byte) {
            while at < bytes.len() && is_word(bytes[at]) {
                at += 1;
            }
            let text = &src[start..at];
            if byte.is_ascii_digit() { Tok::Number(text) } else { Tok::Word(text) }
        } else if src[start..].starts_with("...") {
            at += 3;
            Tok::Ellipsis
        } else if byte.is_ascii_graphic() {
            at += 1;
            Tok::Punct(byte as char)
        } else {
            let len = src[start..].chars().next().map_or(1, char::len_utf8);
            return Err(Error::new(start..start + len, "only plain ASCII is allowed here"));
        };
        tokens.push((tok, start..at));
    }
    Ok(tokens)
}
