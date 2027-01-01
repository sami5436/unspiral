//! Read C declarations, explain them, and translate them to English and Rust.

mod ctype;

pub use ctype::{Base, BaseName, Decl, Layer, Param, Params, Prim, Quals, Storage, Tag, Type};
