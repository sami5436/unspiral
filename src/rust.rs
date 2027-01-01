//! Translation to the Rust you would write at an FFI boundary.

use crate::ctype::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RustDecl {
    pub code: String,
    /// Something the Rust type cannot carry over.
    pub note: Option<&'static str>,
}

/// Translates a declaration, or says why Rust has no equivalent.
pub fn to_rust(decl: &Decl) -> Result<RustDecl, &'static str> {
    let layers = &decl.ty.layers[..];
    let base = &decl.ty.base;
    let name = decl.name.as_deref().map(identifier);

    let code = match (layers, decl.storage, name) {
        ([Layer::Function(_), ..], Some(Storage::Typedef), _)
        | ([Layer::Function(_), ..], _, None) => {
            return Err("Rust only has pointers to functions, not function types");
        }
        ([Layer::Function(params), rest @ ..], _, Some(name)) => {
            let signature = signature(params, rest, base, &name)?;
            format!("unsafe extern \"C\" {{ {}{signature}; }}", link_name(decl, &name))
        }
        (_, Some(Storage::Typedef), Some(name)) => format!("type {name} = {};", ty(layers, base)?),
        (_, Some(Storage::Extern), Some(name)) => {
            let mutability = if is_const(layers, base) { "" } else { "mut " };
            format!(
                "unsafe extern \"C\" {{ {}static {mutability}{name}: {}; }}",
                link_name(decl, &name),
                ty(layers, base)?
            )
        }
        (_, _, Some(name)) => format!("{name}: {}", ty(layers, base)?),
        (_, _, None) => ty(layers, base)?,
    };
    let note = has_volatile(&decl.ty).then_some(
        "Rust types cannot be volatile. Use ptr::read_volatile and ptr::write_volatile.",
    );
    Ok(RustDecl { code, note })
}

fn ty(layers: &[Layer], base: &Base) -> Result<String, &'static str> {
    let Some((layer, rest)) = layers.split_first() else {
        return base_name(base);
    };
    match layer {
        Layer::Pointer(quals) => {
            if quals.is_atomic {
                return Err(ATOMIC);
            }
            pointer_to(rest, base)
        }
        Layer::Array(size) => {
            let size = size.as_deref().ok_or("Rust has no array of unknown size")?;
            Ok(format!("[{}; {}]", ty(rest, base)?, array_size(size)?))
        }
        Layer::Function(_) => Err("Rust only has pointers to functions, not function types"),
    }
}

fn pointer_to(layers: &[Layer], base: &Base) -> Result<String, &'static str> {
    if let Some((Layer::Function(params), returns)) = layers.split_first() {
        let signature = signature(params, returns, base, "")?;
        // C function pointers can be null. Rust ones cannot, so Option supplies it.
        return Ok(format!("Option<unsafe extern \"C\" {signature}>"));
    }
    let kind = if is_const(layers, base) { "const" } else { "mut" };
    Ok(format!("*{kind} {}", ty(layers, base)?))
}

fn signature(
    params: &Params,
    returns: &[Layer],
    base: &Base,
    name: &str,
) -> Result<String, &'static str> {
    let Params::List { params, variadic } = params else {
        return Err("`()` does not say what the arguments are. Write `(void)` if there are none");
    };
    let mut items = Vec::new();
    for param in params {
        let ty = param_ty(&param.ty)?;
        items.push(match &param.name {
            Some(name) => format!("{}: {ty}", identifier(name)),
            None if name.is_empty() => ty,
            None => format!("_: {ty}"),
        });
    }
    if *variadic {
        items.push("...".into());
    }
    let arrow = if returns.is_empty() && base.is_void() {
        String::new()
    } else {
        format!(" -> {}", ty(returns, base)?)
    };
    let gap = if name.is_empty() { "" } else { " " };
    Ok(format!("fn{gap}{name}({}){arrow}", items.join(", ")))
}

/// C quietly turns array and function parameters into pointers.
fn param_ty(param: &Type) -> Result<String, &'static str> {
    match param.layers.split_first() {
        Some((Layer::Array(_), element)) => pointer_to(element, &param.base),
        Some((Layer::Function(_), _)) => pointer_to(&param.layers, &param.base),
        _ => ty(&param.layers, &param.base),
    }
}

/// Whether the value these layers describe is const. An array is as const as its elements.
fn is_const(layers: &[Layer], base: &Base) -> bool {
    match layers.iter().find(|layer| !matches!(layer, Layer::Array(_))) {
        Some(Layer::Pointer(quals)) => quals.is_const,
        Some(_) => false,
        None => base.quals.is_const,
    }
}

fn has_volatile(ty: &Type) -> bool {
    ty.base.quals.is_volatile
        || ty.layers.iter().any(|layer| match layer {
            Layer::Pointer(quals) => quals.is_volatile,
            Layer::Function(Params::List { params, .. }) => {
                params.iter().any(|p| has_volatile(&p.ty))
            }
            _ => false,
        })
}

const ATOMIC: &str = "Rust spells atomics as separate types, such as AtomicI32";

fn base_name(base: &Base) -> Result<String, &'static str> {
    if base.quals.is_atomic {
        return Err(ATOMIC);
    }
    let name = match &base.name {
        BaseName::Tagged(_, name) => return Ok(identifier(name)),
        BaseName::Named(name) => match name.as_str() {
            "int8_t" => "i8",
            "int16_t" => "i16",
            "int32_t" => "i32",
            "int64_t" => "i64",
            "uint8_t" => "u8",
            "uint16_t" => "u16",
            "uint32_t" => "u32",
            "uint64_t" => "u64",
            "size_t" | "uintptr_t" => "usize",
            "ssize_t" | "ptrdiff_t" | "intptr_t" => "isize",
            other => return Ok(identifier(other)),
        },
        BaseName::Prim(prim) => match prim {
            Prim::Void => "c_void",
            Prim::Bool => "bool",
            Prim::Char => "c_char",
            Prim::SChar => "c_schar",
            Prim::UChar => "c_uchar",
            Prim::Short => "c_short",
            Prim::UShort => "c_ushort",
            Prim::Int => "c_int",
            Prim::UInt => "c_uint",
            Prim::Long => "c_long",
            Prim::ULong => "c_ulong",
            Prim::LongLong => "c_longlong",
            Prim::ULongLong => "c_ulonglong",
            Prim::Float => "c_float",
            Prim::Double => "c_double",
            Prim::LongDouble => return Err("Rust has no long double"),
        },
    };
    Ok(name.into())
}

/// A C literal keeps its value: `010` is 8, `0x10UL` is 16. A plain name passes through.
fn array_size(size: &str) -> Result<String, &'static str> {
    if !size.starts_with(|c: char| c.is_ascii_digit()) {
        let is_name = size.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        return if is_name { Ok(identifier(size)) } else { Err(SIZE) };
    }
    let digits = size.trim_end_matches(['u', 'U', 'l', 'L']);
    let lower = digits.to_ascii_lowercase();
    let value = if let Some(hex) = lower.strip_prefix("0x") {
        u64::from_str_radix(hex, 16)
    } else if let Some(bits) = lower.strip_prefix("0b") {
        u64::from_str_radix(bits, 2)
    } else if lower.len() > 1 && lower.starts_with('0') {
        u64::from_str_radix(&lower, 8)
    } else {
        lower.parse()
    };
    value.map(|n| n.to_string()).map_err(|_| SIZE)
}

const SIZE: &str = "this array size is a C expression, so it needs translating by hand";

/// Keeps the C symbol when Rust forced the item to take another name.
fn link_name(decl: &Decl, rust_name: &str) -> String {
    match &decl.name {
        Some(name) if rust_name.trim_start_matches("r#") != name => {
            format!("#[link_name = \"{name}\"] ")
        }
        _ => String::new(),
    }
}

fn identifier(name: &str) -> String {
    match name {
        "self" | "Self" | "super" | "crate" | "_" => format!("{name}_"),
        "as" | "async" | "await" | "dyn" | "fn" | "impl" | "in" | "let" | "loop" | "match"
        | "mod" | "move" | "mut" | "pub" | "ref" | "trait" | "true" | "false" | "type"
        | "unsafe" | "use" | "where" | "abstract" | "become" | "box" | "final" | "gen"
        | "macro" | "override" | "priv" | "try" | "typeof" | "unsized" | "virtual" | "yield"
        | "break" | "const" | "continue" | "else" | "enum" | "extern" | "for" | "if" | "return"
        | "static" | "struct" | "while" => {
            format!("r#{name}")
        }
        _ => name.into(),
    }
}
