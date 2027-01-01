# unspiral

A Rust CLI and library that translates C declarations to English and Rust FFI types, and English to C. No dependencies.

- Test: `cargo test` (needs `clang` on `PATH`). Lint: `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check`.
- If output changes, regenerate the README image: `cargo run -q --example svg > assets/demo.svg`. CI compares them.
- `src/ctype.rs` is the model: a base type plus a list of layers in reading order. Every output is a walk over that list.
- `src/check.rs` holds the legality rules for both the C and the English parser.
- `tests/oracle.rs` judges random declarations with clang and rustc. Add hand-checked cases to `tests/translate.rs`.
- No em dashes in code, docs, or commits.
