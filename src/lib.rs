//! Read C declarations, explain them, and translate them to English and Rust.
//!
//! ```
//! let parsed = unspiral::parse_c("int (*ops[4])(int)").unwrap();
//! assert_eq!(
//!     unspiral::to_english(&parsed[0].decl),
//!     "ops is an array of 4 pointers to functions taking (int) and returning an int"
//! );
//! ```

mod check;
mod ctype;
mod english;
mod lex;
mod parse;
pub mod quiz;
mod render;
mod rust;

pub use ctype::{Base, BaseName, Decl, Layer, Param, Params, Prim, Quals, Storage, Tag, Type};
pub use english::{looks_like_english, parse_english, to_english};
pub use lex::{Error, Span};
pub use parse::{Parsed, parse_c};
pub use render::{Palette, diagram, error_report};
pub use rust::{RustDecl, to_rust};
