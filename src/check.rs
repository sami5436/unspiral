//! Rules about which layers can sit next to each other.

use crate::ctype::{Base, BaseName, Layer, Storage};
use crate::lex::{Error, Span};

/// Every translation recurses once per layer, so this bounds the stack.
const MAX_LAYERS: usize = 64;

pub(crate) enum Place {
    TopLevel { storage: Option<Storage>, named: bool },
    Param,
}

/// `spans` runs parallel to `layers`.
pub(crate) fn check(
    layers: &[Layer],
    spans: &[Span],
    base: &Base,
    base_span: &Span,
    place: &Place,
) -> Result<(), Error> {
    if let Some(span) = spans.get(MAX_LAYERS) {
        return Err(Error::new(span.clone(), "this is nested too deeply"));
    }
    for (pair, span) in layers.windows(2).zip(spans.iter().skip(1)) {
        let (message, help) = match (&pair[0], &pair[1]) {
            (Layer::Function(_), Layer::Array(_)) => (
                "a function cannot return an array",
                "return a pointer to the array, or wrap the array in a struct",
            ),
            (Layer::Function(_), Layer::Function(_)) => (
                "a function cannot return a function",
                "return a pointer to the function: `(*f(...))(...)`",
            ),
            (Layer::Array(_), Layer::Function(_)) => {
                ("an array cannot hold functions", "hold pointers to functions: `(*name[N])(...)`")
            }
            (Layer::Array(_), Layer::Array(None)) => (
                "only the first dimension of an array can be left empty",
                "give this dimension a size",
            ),
            (Layer::Pointer(quals), Layer::Function(_)) if quals.is_restrict => {
                ("a pointer to a function cannot be restrict", "remove `restrict`")
            }
            _ => continue,
        };
        return Err(Error::new(span.clone(), message).help(help));
    }

    for (i, (layer, span)) in layers.iter().zip(spans).enumerate() {
        let Layer::Array(Some(size)) = layer else { continue };
        let is_special = |w: &str| matches!(w, "static" | "const" | "volatile" | "restrict");
        let special: Vec<&str> = size.split_whitespace().take_while(|w| is_special(w)).collect();
        if !special.is_empty() && !(matches!(place, Place::Param) && i == 0) {
            return Err(Error::new(
                span.clone(),
                "`static` and qualifiers in `[]` only work in a parameter's first dimension",
            ));
        }
        if special.contains(&"static") && size.split_whitespace().all(is_special) {
            return Err(Error::new(span.clone(), "`static` needs a size after it"));
        }
        let bound: String = size.split_whitespace().skip_while(|w| is_special(w)).collect();
        let negated = bound.strip_prefix('-').unwrap_or_default();
        if !negated.is_empty() && negated.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::new(span.clone(), "an array size cannot be negative"));
        }
        if size == "*" && !matches!(place, Place::Param) {
            return Err(Error::new(span.clone(), "`[*]` only works in a parameter"));
        }
    }

    if base.quals.is_restrict && !matches!(base.name, BaseName::Named(_)) {
        return Err(Error::new(base_span.clone(), "`restrict` only applies to pointers")
            .help("put it after the star: `int *restrict p`"));
    }
    if base.is_void() {
        let message = match (layers.last(), place) {
            (Some(Layer::Array(_)), _) => "an array cannot hold void",
            (None, Place::Param) => "a parameter cannot be void",
            (None, Place::TopLevel { storage, named: true })
                if !matches!(storage, Some(Storage::Typedef | Storage::Extern)) =>
            {
                "a variable cannot be void"
            }
            _ => return Ok(()),
        };
        return Err(Error::new(base_span.clone(), message).help("did you mean `void *`?"));
    }
    Ok(())
}
