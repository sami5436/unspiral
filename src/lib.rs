//! Read C declarations, explain them, and translate them to English and Rust.

mod check;
mod ctype;
mod lex;

pub use ctype::{Base, BaseName, Decl, Layer, Param, Params, Prim, Quals, Storage, Tag, Type};
pub use lex::{Error, Span};
