//! English in both directions. What `to_english` writes, `parse_english` reads.

use crate::check::{Place, check};
use crate::ctype::*;
use crate::lex::{Error, Span, Tok, lex};
use crate::parse::{Parser, is_reserved};

/// One sentence describing the declaration.
pub fn to_english(decl: &Decl) -> String {
    phrases(decl).join(" ")
}

/// The sentence in pieces: the name if there is one, each layer, then the base.
pub(crate) fn phrases(decl: &Decl) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(name) = &decl.name {
        let inline = if decl.is_inline { "inline " } else { "" };
        out.push(match decl.storage {
            Some(Storage::Typedef) => format!("{name} is an alias for"),
            Some(storage) => format!("{} {inline}{name} is", storage.word()),
            None => format!("{inline}{name} is"),
        });
    }
    out.extend(type_phrases(&decl.ty, true));
    out
}

fn type_phrases(ty: &Type, article_on_bare_base: bool) -> Vec<String> {
    let mut plural = false;
    let mut out: Vec<String> = Vec::new();
    for layer in &ty.layers {
        let (one, many, rest) = match layer {
            Layer::Pointer(_) => ("a", "pointers", " to".to_string()),
            Layer::Array(None) => ("an", "arrays", " of".into()),
            Layer::Array(Some(n)) if is_count(n) => ("an", "arrays", format!(" of {n}")),
            Layer::Array(Some(n)) => ("an", "arrays", format!(" [{n}] of")),
            Layer::Function(params) => {
                ("a", "functions", format!(" taking {} and returning", params_english(params)))
            }
        };
        let quals = match layer {
            Layer::Pointer(quals) => quals.words().iter().map(|w| format!("{w} ")).collect(),
            _ => String::new(),
        };
        out.push(if plural {
            format!("{quals}{many}{rest}")
        } else {
            format!("{one} {quals}{}{rest}", &many[..many.len() - 1])
        });
        plural = match layer {
            Layer::Pointer(_) => plural,
            Layer::Array(_) => true,
            Layer::Function(_) => false,
        };
    }
    let base = ty.base.spelling();
    let wants_article = match ty.layers.last() {
        None => article_on_bare_base,
        Some(layer) => matches!(layer, Layer::Function(_)),
    };
    out.push(if wants_article && !ty.base.is_void() {
        format!("{} {base}", article(&base))
    } else {
        base
    });
    out
}

fn is_count(size: &str) -> bool {
    size.bytes().all(|b| b.is_ascii_digit())
}

fn article(word: &str) -> &'static str {
    let vowel = word.starts_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U']);
    let sounds_like_you = ["uint", "union", "user", "usize"].iter().any(|p| word.starts_with(p));
    if vowel && !sounds_like_you { "an" } else { "a" }
}

fn params_english(params: &Params) -> String {
    let Params::List { params, variadic } = params else {
        return "unspecified arguments".into();
    };
    if params.is_empty() && !variadic {
        return "no arguments".into();
    }
    let mut items: Vec<String> = params
        .iter()
        .map(|param| {
            let ty = type_phrases(&param.ty, false).join(" ");
            match &param.name {
                Some(name) => format!("{name} as {ty}"),
                None => ty,
            }
        })
        .collect();
    if *variadic {
        items.push("...".into());
    }
    format!("({})", items.join(", "))
}

/// Guesses whether the input is a description and not C.
pub fn looks_like_english(src: &str) -> bool {
    let Ok(tokens) = lex(src) else { return false };
    let word = |i: usize| match tokens.get(i) {
        Some((Tok::Word(word), _)) => Some(*word),
        _ => None,
    };
    let names_a_layer = |i| {
        matches!(
            word(i),
            Some("pointer" | "pointers" | "array" | "arrays" | "function" | "functions")
        )
    };
    let start =
        (0..3).find(|i| !matches!(word(*i), Some("static" | "extern" | "inline" | "register")));
    let named = start.is_some_and(|i| {
        word(i).is_some_and(|name| !is_reserved(name))
            && matches!(word(i + 1), Some("is" | "as"))
            && word(i + 2).is_some()
    });
    word(0) == Some("declare")
        || named
        || (names_a_layer(0) && matches!(word(1), Some("to" | "of" | "taking" | "returning")))
        || (matches!(word(0), Some("a" | "an")) && (1..5).any(names_a_layer))
}

/// Parses a description such as `x is an array of 3 pointers to char`.
///
/// Also reads the classic form, `declare x as array 3 of pointer to char`.
pub fn parse_english(src: &str) -> Result<Decl, Error> {
    let mut p = Parser::new(src)?;
    p.eat_word("declare");

    let mut storage = None;
    let mut is_inline = false;
    while let Some(Tok::Word(word)) = p.peek() {
        if let Some(found) = Storage::from_word(word) {
            storage = Some(found);
        } else if word == "inline" {
            is_inline = true;
        } else {
            break;
        }
        p.bump();
    }
    let name_span = p.here();
    let name = p.name_before_is()?;
    if p.peek_at(1) == Some(Tok::Word("alias")) {
        p.article();
        p.bump();
        p.expect_word("for")?;
        storage = Some(Storage::Typedef);
    }
    if name.is_none() && (storage.is_some() || is_inline) {
        return Err(p.unexpected("expected `NAME is`"));
    }
    let ty = p.english_type(&Place::TopLevel { storage, named: name.is_some() })?;
    if is_inline && !matches!(ty.layers.first(), Some(Layer::Function(_))) {
        return Err(Error::new(name_span, "only functions can be inline"));
    }
    p.end()?;
    Ok(Decl { storage, is_inline, name, ty })
}

fn singular(word: &str) -> &str {
    match word {
        "pointers" | "arrays" | "functions" | "ints" | "chars" | "floats" | "doubles" | "longs"
        | "shorts" | "bools" => &word[..word.len() - 1],
        _ => word,
    }
}

impl Parser<'_> {
    fn eat_word(&mut self, word: &str) -> bool {
        let hit = self.peek() == Some(Tok::Word(word));
        self.at += usize::from(hit);
        hit
    }

    /// Lets a base type be plural, as in `3 ints` or `3 unsigned longs`.
    fn singular_base(&mut self) {
        for (tok, _) in &mut self.tokens[self.at..] {
            let Tok::Word(word) = tok else { return };
            *word = singular(word);
            if !is_reserved(word) {
                return;
            }
        }
    }

    fn expect_word(&mut self, word: &str) -> Result<(), Error> {
        if self.eat_word(word) {
            Ok(())
        } else {
            Err(self.unexpected(&format!("expected `{word}`")))
        }
    }

    /// Skips `a` or `an`, unless it is a typedef name with nothing after it.
    fn article(&mut self) {
        let is_article = matches!(self.peek(), Some(Tok::Word("a" | "an")));
        if is_article && matches!(self.peek_at(1), Some(Tok::Word(next)) if next != "and") {
            self.bump();
        }
    }

    fn name_before_is(&mut self) -> Result<Option<String>, Error> {
        let Some(Tok::Word(name)) = self.peek() else { return Ok(None) };
        if !matches!(self.peek_at(1), Some(Tok::Word("is" | "as"))) {
            return Ok(None);
        }
        if is_reserved(name) {
            return Err(self.unexpected("expected a name"));
        }
        self.at += 2;
        Ok(Some(name.into()))
    }

    fn english_type(&mut self, place: &Place) -> Result<Type, Error> {
        self.nested(|p| {
            let mut layers = Vec::new();
            let mut spans: Vec<Span> = Vec::new();
            loop {
                p.article();
                let start = p.here().start;
                let Some(layer) = p.english_layer()? else { break };
                layers.push(layer);
                spans.push(start..p.tokens[p.at - 1].1.end);
            }
            p.singular_base();
            let specs = p.specifiers()?;
            if let Some(span) = specs.storage_spans.first() {
                return Err(Error::new(
                    span.clone(),
                    "storage goes before the name: `static x is ...`",
                ));
            }
            check(&layers, &spans, &specs.base, &specs.base_span(), place)?;
            Ok(Type { layers, base: specs.base })
        })
    }

    /// Reads one layer, or returns `None` at the base type.
    fn english_layer(&mut self) -> Result<Option<Layer>, Error> {
        let start = self.at;
        let mut quals = Quals::default();
        while let Some(Tok::Word(word)) = self.peek()
            && quals.set(word)
        {
            self.bump();
        }
        let is_qualified = self.at != start;
        let noun = match self.peek() {
            Some(Tok::Word(word)) => singular(word),
            _ => "",
        };
        match noun {
            "pointer" => {
                self.bump();
                self.expect_word("to")?;
                Ok(Some(Layer::Pointer(quals)))
            }
            "array" | "function" if is_qualified => {
                Err(self.unexpected("only a pointer or a base type can be qualified"))
            }
            "array" => {
                self.bump();
                self.english_array().map(Some)
            }
            "function" => {
                self.bump();
                let params = self.nested(Self::english_params)?;
                self.eat_word("and");
                self.expect_word("returning")?;
                Ok(Some(Layer::Function(params)))
            }
            _ => {
                self.at = start;
                Ok(None)
            }
        }
    }

    /// `array of 3`, `array 3 of`, `array [N] of` or `array of`.
    fn english_array(&mut self) -> Result<Layer, Error> {
        let layer = match self.peek() {
            Some(Tok::Punct('[')) => self.array()?,
            Some(Tok::Number(n)) => {
                self.bump();
                Layer::Array(Some(n.into()))
            }
            _ => {
                self.expect_word("of")?;
                let Some(Tok::Number(n)) = self.peek() else { return Ok(Layer::Array(None)) };
                self.bump();
                return Ok(Layer::Array(Some(n.into())));
            }
        };
        self.expect_word("of")?;
        Ok(layer)
    }

    fn english_params(&mut self) -> Result<Params, Error> {
        self.eat_word("taking");
        if self.eat_word("no") {
            self.expect_word("arguments")?;
            return Ok(Params::List { params: Vec::new(), variadic: false });
        }
        if self.eat_word("unspecified") {
            self.expect_word("arguments")?;
            return Ok(Params::Unspecified);
        }
        if !self.eat('(') {
            return Ok(Params::Unspecified);
        }
        let mut params = Vec::new();
        let mut variadic = false;
        if self.eat(')') {
            return Ok(Params::Unspecified);
        }
        if self.peek() == Some(Tok::Word("void")) && self.peek_at(1) == Some(Tok::Punct(')')) {
            self.bump();
        } else {
            loop {
                if self.peek() == Some(Tok::Ellipsis) {
                    self.bump();
                    variadic = true;
                    break;
                }
                let name = self.name_before_is()?;
                params.push(Param { name, ty: self.english_type(&Place::Param)? });
                if !self.eat(',') {
                    break;
                }
            }
        }
        self.expect(')')?;
        Ok(Params::List { params, variadic })
    }
}
