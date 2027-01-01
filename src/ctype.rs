//! The model: a C type is a base plus the layers wrapped around it.
//!
//! Layers are stored in reading order, outermost first, so `char *x[3]` is
//! `[Array(3), Pointer]` on top of `char`. Every output is a walk over that list.

use std::fmt::Write;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Quals {
    pub is_const: bool,
    pub is_volatile: bool,
    pub is_restrict: bool,
    pub is_atomic: bool,
}

impl Quals {
    /// Sets the qualifier named by `word`. Returns false if it is not one.
    pub(crate) fn set(&mut self, word: &str) -> bool {
        let slot = match word {
            "const" => &mut self.is_const,
            "volatile" => &mut self.is_volatile,
            "restrict" | "__restrict" | "__restrict__" => &mut self.is_restrict,
            "_Atomic" => &mut self.is_atomic,
            _ => return false,
        };
        *slot = true;
        true
    }

    pub(crate) fn words(self) -> Vec<&'static str> {
        [
            (self.is_const, "const"),
            (self.is_volatile, "volatile"),
            (self.is_restrict, "restrict"),
            (self.is_atomic, "_Atomic"),
        ]
        .into_iter()
        .filter_map(|(on, word)| on.then_some(word))
        .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prim {
    Void,
    Bool,
    Char,
    SChar,
    UChar,
    Short,
    UShort,
    Int,
    UInt,
    Long,
    ULong,
    LongLong,
    ULongLong,
    Float,
    Double,
    LongDouble,
}

impl Prim {
    pub const ALL: [Prim; 16] = [
        Prim::Void,
        Prim::Bool,
        Prim::Char,
        Prim::SChar,
        Prim::UChar,
        Prim::Short,
        Prim::UShort,
        Prim::Int,
        Prim::UInt,
        Prim::Long,
        Prim::ULong,
        Prim::LongLong,
        Prim::ULongLong,
        Prim::Float,
        Prim::Double,
        Prim::LongDouble,
    ];

    pub fn c_name(self) -> &'static str {
        match self {
            Prim::Void => "void",
            Prim::Bool => "bool",
            Prim::Char => "char",
            Prim::SChar => "signed char",
            Prim::UChar => "unsigned char",
            Prim::Short => "short",
            Prim::UShort => "unsigned short",
            Prim::Int => "int",
            Prim::UInt => "unsigned int",
            Prim::Long => "long",
            Prim::ULong => "unsigned long",
            Prim::LongLong => "long long",
            Prim::ULongLong => "unsigned long long",
            Prim::Float => "float",
            Prim::Double => "double",
            Prim::LongDouble => "long double",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Struct,
    Union,
    Enum,
}

impl Tag {
    pub(crate) fn from_word(word: &str) -> Option<Tag> {
        match word {
            "struct" => Some(Tag::Struct),
            "union" => Some(Tag::Union),
            "enum" => Some(Tag::Enum),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Tag::Struct => "struct",
            Tag::Union => "union",
            Tag::Enum => "enum",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaseName {
    Prim(Prim),
    Tagged(Tag, String),
    /// A typedef name, taken on trust.
    Named(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub quals: Quals,
    pub name: BaseName,
}

impl Base {
    pub(crate) fn is_void(&self) -> bool {
        self.name == BaseName::Prim(Prim::Void)
    }

    /// The C spelling, qualifiers first. English uses the same words.
    pub(crate) fn spelling(&self) -> String {
        let mut words = self.quals.words().join(" ");
        if !words.is_empty() {
            words.push(' ');
        }
        match &self.name {
            BaseName::Prim(prim) => words.push_str(prim.c_name()),
            BaseName::Tagged(tag, name) => {
                let _ = write!(words, "{} {name}", tag.word());
            }
            BaseName::Named(name) => words.push_str(name),
        }
        words
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layer {
    Pointer(Quals),
    /// The size as written, or `None` for `[]`.
    Array(Option<String>),
    Function(Params),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Params {
    /// `()`, which before C23 says nothing about the arguments.
    Unspecified,
    /// `(void)` is an empty list.
    List { params: Vec<Param>, variadic: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub name: Option<String>,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Type {
    pub layers: Vec<Layer>,
    pub base: Base,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Storage {
    Typedef,
    Extern,
    Static,
    Register,
    ThreadLocal,
}

impl Storage {
    pub(crate) fn from_word(word: &str) -> Option<Storage> {
        match word {
            "typedef" => Some(Storage::Typedef),
            "extern" => Some(Storage::Extern),
            "static" => Some(Storage::Static),
            "register" => Some(Storage::Register),
            "_Thread_local" | "thread_local" => Some(Storage::ThreadLocal),
            _ => None,
        }
    }

    pub(crate) fn word(self) -> &'static str {
        match self {
            Storage::Typedef => "typedef",
            Storage::Extern => "extern",
            Storage::Static => "static",
            Storage::Register => "register",
            Storage::ThreadLocal => "_Thread_local",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    pub storage: Option<Storage>,
    pub is_inline: bool,
    /// `None` for a bare type, as in a cast.
    pub name: Option<String>,
    pub ty: Type,
}

impl Decl {
    /// The declaration in C, without a semicolon.
    pub fn to_c(&self) -> String {
        let mut out = String::new();
        if let Some(storage) = self.storage {
            out.push_str(storage.word());
            out.push(' ');
        }
        if self.is_inline {
            out.push_str("inline ");
        }
        out + &type_to_c(&self.ty, self.name.as_deref())
    }
}

fn type_to_c(ty: &Type, name: Option<&str>) -> String {
    let mut inner = name.unwrap_or_default().to_string();
    let mut after_pointer = false;
    for layer in &ty.layers {
        if after_pointer && !matches!(layer, Layer::Pointer(_)) {
            inner = format!("({inner})");
        }
        match layer {
            Layer::Pointer(quals) => {
                let quals = quals.words().join(" ");
                let gap = if quals.is_empty() || inner.is_empty() { "" } else { " " };
                inner = format!("*{quals}{gap}{inner}");
            }
            Layer::Array(size) => {
                let _ = write!(inner, "[{}]", size.as_deref().unwrap_or_default());
            }
            Layer::Function(params) => inner.push_str(&params_to_c(params)),
        }
        after_pointer = matches!(layer, Layer::Pointer(_));
    }
    let base = ty.base.spelling();
    if inner.is_empty() { base } else { format!("{base} {inner}") }
}

fn params_to_c(params: &Params) -> String {
    match params {
        Params::Unspecified => "()".into(),
        Params::List { params, variadic } => {
            let mut items: Vec<String> =
                params.iter().map(|p| type_to_c(&p.ty, p.name.as_deref())).collect();
            if *variadic {
                items.push("...".into());
            }
            if items.is_empty() {
                items.push("void".into());
            }
            format!("({})", items.join(", "))
        }
    }
}
