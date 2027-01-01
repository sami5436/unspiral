//! Recursive descent over C declarators.

use crate::check::{Place, check};
use crate::ctype::*;
use crate::lex::{Error, Span, Tok, Token, lex};

const MAX_DEPTH: usize = 64;

/// A declaration plus the source text each part came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub decl: Decl,
    /// Storage words and the name.
    pub name_spans: Vec<Span>,
    /// Runs parallel to `decl.ty.layers`.
    pub layer_spans: Vec<Span>,
    pub base_spans: Vec<Span>,
}

pub(crate) struct Specifiers {
    pub storage: Option<Storage>,
    pub is_inline: bool,
    pub base: Base,
    pub storage_spans: Vec<Span>,
    pub base_spans: Vec<Span>,
}

impl Specifiers {
    pub(crate) fn base_span(&self) -> Span {
        self.base_spans[0].start..self.base_spans[self.base_spans.len() - 1].end
    }
}

#[derive(Default)]
struct Declarator {
    name: Option<(String, Span)>,
    layers: Vec<Layer>,
    spans: Vec<Span>,
}

/// Parses one C declaration, which may declare several names: `int *a, b;`.
///
/// A parenthesised type such as `(void (*)(int))` is read as a cast.
pub fn parse_c(src: &str) -> Result<Vec<Parsed>, Error> {
    let mut p = Parser::new(src)?;
    let is_cast = p.eat('(');
    let specs = p.specifiers()?;
    let mut out = Vec::new();
    loop {
        let declarator = p.declarator()?;
        let place = Place::TopLevel { storage: specs.storage, named: declarator.name.is_some() };
        check(&declarator.layers, &declarator.spans, &specs.base, &specs.base_span(), &place)?;
        let is_function = matches!(declarator.layers.first(), Some(Layer::Function(_)));
        if specs.is_inline && !is_function {
            return Err(Error::new(specs.storage_spans[0].clone(), "only functions can be inline"));
        }
        let mut name_spans = specs.storage_spans.clone();
        let name = declarator.name.map(|(name, span)| {
            name_spans.push(span);
            name
        });
        if name.is_none() && !specs.storage_spans.is_empty() {
            return Err(Error::new(p.here(), "expected a name to declare"));
        }
        out.push(Parsed {
            decl: Decl {
                storage: specs.storage,
                is_inline: specs.is_inline,
                name,
                ty: Type { layers: declarator.layers, base: specs.base.clone() },
            },
            name_spans,
            layer_spans: declarator.spans,
            base_spans: specs.base_spans.clone(),
        });
        if is_cast || !p.eat(',') {
            break;
        }
    }
    if out.len() > 1 && out.iter().any(|parsed| parsed.decl.name.is_none()) {
        return Err(Error::new(p.here(), "expected a name to declare"));
    }
    if is_cast {
        p.expect(')')?;
    }
    p.eat(';');
    p.end()?;
    Ok(out)
}

pub(crate) struct Parser<'a> {
    src: &'a str,
    pub(crate) tokens: Vec<Token<'a>>,
    pub(crate) at: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(src: &'a str) -> Result<Self, Error> {
        Ok(Parser { src, tokens: lex(src)?, at: 0, depth: 0 })
    }

    pub(crate) fn peek_at(&self, ahead: usize) -> Option<Tok<'a>> {
        self.tokens.get(self.at + ahead).map(|(tok, _)| *tok)
    }

    pub(crate) fn peek(&self) -> Option<Tok<'a>> {
        self.peek_at(0)
    }

    pub(crate) fn here(&self) -> Span {
        let end = self.src.trim_end().len();
        self.tokens.get(self.at).map_or(end..end + 1, |(_, span)| span.clone())
    }

    /// Consumes the next token and returns its span.
    pub(crate) fn bump(&mut self) -> Span {
        let span = self.here();
        self.at += 1;
        span
    }

    /// Consumes the next token, joining it to the last span if only space separates them.
    fn bump_into(&mut self, spans: &mut Vec<Span>) {
        let span = self.bump();
        match spans.last_mut() {
            Some(last) if self.src[last.end..span.start].trim().is_empty() => last.end = span.end,
            _ => spans.push(span),
        }
    }

    pub(crate) fn eat(&mut self, punct: char) -> bool {
        let hit = self.peek() == Some(Tok::Punct(punct));
        self.at += usize::from(hit);
        hit
    }

    pub(crate) fn expect(&mut self, punct: char) -> Result<(), Error> {
        if self.eat(punct) { Ok(()) } else { Err(self.unexpected(&format!("expected `{punct}`"))) }
    }

    pub(crate) fn end(&self) -> Result<(), Error> {
        if self.peek().is_none() { Ok(()) } else { Err(self.unexpected("expected the end")) }
    }

    /// Runs `f` one nesting level down, so hostile input cannot overflow the stack.
    pub(crate) fn nested<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        if self.depth == MAX_DEPTH {
            return Err(Error::new(self.here(), "this is nested too deeply"));
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    pub(crate) fn unexpected(&self, wanted: &str) -> Error {
        let span = self.here();
        let Some(tok) = self.peek() else {
            return Error::new(span, format!("{wanted}, but the input stops here"));
        };
        let error = Error::new(span.clone(), format!("{wanted}, found `{}`", &self.src[span]));
        match tok {
            Tok::Punct('=') => error.help("leave out the initializer"),
            Tok::Punct('&') => error.help("references are C++, and this reads C"),
            Tok::Punct('{') => error.help("leave out the body"),
            Tok::Punct(':') => error.help("bit-fields and C++ scopes are not supported"),
            _ => error,
        }
    }

    pub(crate) fn specifiers(&mut self) -> Result<Specifiers, Error> {
        let mut quals = Quals::default();
        let mut storage = None;
        let mut is_inline = false;
        let mut name = None;
        let mut words: Vec<&str> = Vec::new();
        let mut storage_spans = Vec::new();
        let mut base_spans = Vec::new();

        while let Some(Tok::Word(word)) = self.peek() {
            let span = self.here();
            if let Some(found) = Storage::from_word(word) {
                if storage.replace(found).is_some() {
                    return Err(Error::new(span, "only one storage class is allowed"));
                }
                self.bump_into(&mut storage_spans);
                continue;
            }
            if matches!(word, "inline" | "__inline" | "__inline__") {
                is_inline = true;
                self.bump_into(&mut storage_spans);
                continue;
            }
            if let Some(tag) = Tag::from_word(word) {
                if name.is_some() || !words.is_empty() {
                    return Err(Error::new(span, "this already has a type"));
                }
                self.bump_into(&mut base_spans);
                let tag_name = match self.peek() {
                    Some(Tok::Word(tag_name)) if !is_reserved(tag_name) => tag_name,
                    _ => return Err(self.unexpected(&format!("expected a name after `{word}`"))),
                };
                self.bump_into(&mut base_spans);
                name = Some(BaseName::Tagged(tag, tag_name.into()));
                continue;
            }
            if quals.set(word) {
                if word == "_Atomic" && self.peek_at(1) == Some(Tok::Punct('(')) {
                    return Err(Error::new(span, "`_Atomic(type)` is not supported")
                        .help("write it as a qualifier: `_Atomic int x`"));
                }
            } else if is_prim_word(word) {
                if name.is_some() {
                    return Err(Error::new(span, "this already has a type"));
                }
                words.push(word);
            } else if is_unsupported(word) {
                return Err(Error::new(span, format!("`{word}` is not supported")));
            } else if name.is_none() && words.is_empty() {
                name = Some(BaseName::Named(word.into()));
            } else {
                break;
            }
            self.bump_into(&mut base_spans);
        }

        let name = match name {
            Some(name) => name,
            None if words.is_empty() => return Err(self.unexpected("expected a type")),
            None => match prim_from_words(&words) {
                Some(prim) => BaseName::Prim(prim),
                None => {
                    let span = base_spans[0].start..base_spans[base_spans.len() - 1].end;
                    return Err(Error::new(span, format!("`{}` is not a C type", words.join(" "))));
                }
            },
        };
        Ok(Specifiers { storage, is_inline, base: Base { quals, name }, storage_spans, base_spans })
    }

    fn declarator(&mut self) -> Result<Declarator, Error> {
        self.nested(|p| {
            if p.peek() != Some(Tok::Punct('*')) {
                return p.direct_declarator();
            }
            let mut span = p.bump();
            let mut quals = Quals::default();
            while let Some(Tok::Word(word)) = p.peek()
                && quals.set(word)
            {
                span.end = p.bump().end;
            }
            // Everything further right binds tighter than this star.
            let mut inner = p.declarator()?;
            inner.layers.push(Layer::Pointer(quals));
            inner.spans.push(span);
            Ok(inner)
        })
    }

    fn direct_declarator(&mut self) -> Result<Declarator, Error> {
        let mut out = Declarator::default();
        if self.at_group() {
            self.expect('(')?;
            out = self.declarator()?;
            self.expect(')')?;
        } else if let Some(Tok::Word(word)) = self.peek() {
            if is_reserved(word) {
                return Err(self.unexpected("expected a name"));
            }
            out.name = Some((word.into(), self.bump()));
        }
        loop {
            let start = self.here().start;
            let layer = match self.peek() {
                Some(Tok::Punct('[')) => self.array()?,
                Some(Tok::Punct('(')) => {
                    Layer::Function(self.nested(|p| p.param_list(Self::param))?)
                }
                _ => return Ok(out),
            };
            out.layers.push(layer);
            out.spans.push(start..self.tokens[self.at - 1].1.end);
        }
    }

    /// Tells `(*f)` and `(x)`, which group, from `(int)` and `()`, which call.
    ///
    /// Without a symbol table `(foo)` is ambiguous. It is read as a name.
    fn at_group(&self) -> bool {
        if self.peek() != Some(Tok::Punct('(')) {
            return false;
        }
        match self.peek_at(1) {
            Some(Tok::Punct('*' | '(' | '[')) => true,
            Some(Tok::Word(word)) => {
                !is_reserved(word)
                    && !is_known_typedef(word)
                    && matches!(self.peek_at(2), Some(Tok::Punct(')' | '[' | '(')))
            }
            _ => false,
        }
    }

    pub(crate) fn array(&mut self) -> Result<Layer, Error> {
        let open = self.bump();
        let mut depth = 1;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::Punct('[') => depth += 1,
                Tok::Punct(']') => depth -= 1,
                Tok::Punct(';' | '{' | '}') => return Err(self.unexpected("expected `]`")),
                _ => {}
            }
            let span = self.bump();
            if depth == 0 {
                let size = self.src[open.end..span.start].trim();
                return Ok(Layer::Array((!size.is_empty()).then(|| size.into())));
            }
        }
        Err(Error::new(open, "this `[` is never closed"))
    }

    /// Reads `(...)`, leaving the syntax of each parameter to `param`.
    pub(crate) fn param_list(
        &mut self,
        param: impl Fn(&mut Self) -> Result<Param, Error>,
    ) -> Result<Params, Error> {
        self.expect('(')?;
        if self.eat(')') {
            return Ok(Params::Unspecified);
        }
        let mut params: Vec<Param> = Vec::new();
        let mut variadic = false;
        if self.peek() == Some(Tok::Word("void")) && self.peek_at(1) == Some(Tok::Punct(')')) {
            self.bump();
        } else {
            loop {
                if self.peek() == Some(Tok::Ellipsis) {
                    self.bump();
                    variadic = true;
                    break;
                }
                let start = self.here().start;
                let next = param(self)?;
                if next.name.is_some() && params.iter().any(|p| p.name == next.name) {
                    let span = start..self.tokens[self.at - 1].1.end;
                    return Err(Error::new(span, "two parameters have the same name"));
                }
                params.push(next);
                if !self.eat(',') {
                    break;
                }
            }
        }
        if !self.eat(')') {
            return Err(self.unexpected("expected `,` or `)`"));
        }
        Ok(Params::List { params, variadic })
    }

    fn param(&mut self) -> Result<Param, Error> {
        let specs = self.specifiers()?;
        let register_only = matches!(specs.storage, None | Some(Storage::Register));
        if specs.is_inline || !register_only {
            return Err(Error::new(
                specs.storage_spans[0].clone(),
                "a parameter cannot have this storage class",
            ));
        }
        let declarator = self.declarator()?;
        check(
            &declarator.layers,
            &declarator.spans,
            &specs.base,
            &specs.base_span(),
            &Place::Param,
        )?;
        Ok(Param {
            name: declarator.name.map(|(name, _)| name),
            ty: Type { layers: declarator.layers, base: specs.base },
        })
    }
}

fn is_prim_word(word: &str) -> bool {
    matches!(
        word,
        "void"
            | "bool"
            | "_Bool"
            | "char"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
    )
}

fn is_unsupported(word: &str) -> bool {
    matches!(
        word,
        "_Complex"
            | "_Imaginary"
            | "_Noreturn"
            | "_Alignas"
            | "alignas"
            | "typeof"
            | "auto"
            | "constexpr"
            | "_BitInt"
            | "__attribute__"
            | "__declspec"
    )
}

pub(crate) fn is_reserved(word: &str) -> bool {
    is_prim_word(word)
        || is_unsupported(word)
        || Quals::default().set(word)
        || Storage::from_word(word).is_some()
        || Tag::from_word(word).is_some()
        || matches!(
            word,
            "inline"
                | "sizeof"
                | "return"
                | "if"
                | "else"
                | "for"
                | "while"
                | "do"
                | "switch"
                | "case"
                | "default"
                | "break"
                | "continue"
                | "goto"
                | "_Generic"
                | "_Static_assert"
                | "_Alignof"
        )
}

/// Names that are types in practice, for telling `int (size_t)` from `int (x)`.
fn is_known_typedef(word: &str) -> bool {
    word.ends_with("_t") || word == "FILE" || word == "va_list"
}

/// C lets these words come in any order: `long unsigned int long` is fine.
fn prim_from_words(words: &[&str]) -> Option<Prim> {
    let count = |wanted: &str| words.iter().filter(|w| **w == wanted).count();
    let (signed, unsigned) = (count("signed"), count("unsigned"));
    let (short, long, int) = (count("short"), count("long"), count("int"));
    if signed + unsigned > 1 || int > 1 {
        return None;
    }
    let core: Vec<&str> = words
        .iter()
        .copied()
        .filter(|w| !matches!(*w, "signed" | "unsigned" | "short" | "long" | "int"))
        .collect();
    let pick = |plain, other| Some(if unsigned == 1 { other } else { plain });
    match (core.as_slice(), short, long) {
        ([], 0, 0) => pick(Prim::Int, Prim::UInt),
        ([], 1, 0) => pick(Prim::Short, Prim::UShort),
        ([], 0, 1) => pick(Prim::Long, Prim::ULong),
        ([], 0, 2) => pick(Prim::LongLong, Prim::ULongLong),
        (["char"], 0, 0) if int == 0 => match (signed, unsigned) {
            (1, _) => Some(Prim::SChar),
            (_, 1) => Some(Prim::UChar),
            _ => Some(Prim::Char),
        },
        ([other], 0, long) if int + signed + unsigned == 0 => match (*other, long) {
            ("void", 0) => Some(Prim::Void),
            ("bool" | "_Bool", 0) => Some(Prim::Bool),
            ("float", 0) => Some(Prim::Float),
            ("double", 0) => Some(Prim::Double),
            ("double", 1) => Some(Prim::LongDouble),
            _ => None,
        },
        _ => None,
    }
}
