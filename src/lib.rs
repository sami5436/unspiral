//! Read C declarations, explain them, and translate them to English and Rust.

mod check;
mod ctype;
mod english;
mod lex;
mod parse;
mod rust;

pub use ctype::{Base, BaseName, Decl, Layer, Param, Params, Prim, Quals, Storage, Tag, Type};
pub use english::{looks_like_english, parse_english, to_english};
pub use lex::{Error, Span};
pub use parse::{Parsed, parse_c};
pub use rust::{RustDecl, to_rust};
