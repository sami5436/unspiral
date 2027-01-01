//! Random declarations, judged by clang and rustc instead of by this crate.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::PathBuf;
use std::process::Command;

use unspiral::quiz::{Rng, question, random_decl, random_unchecked};
use unspiral::{Decl, Layer, Params, Type, parse_c, parse_english, to_english, to_rust};

const COUNT: usize = 5_000;

fn decls(seed: u64, make: fn(&mut Rng, usize, usize) -> Decl) -> Vec<Decl> {
    let mut rng = Rng::new(seed);
    (0..COUNT).map(|i| make(&mut rng, i % 6, 2)).collect()
}

/// Compiles `source` and returns the zero-based lines that had errors.
fn bad_lines(file: &str, source: &str) -> BTreeSet<usize> {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(file);
    std::fs::write(&path, source).unwrap();
    let out = Command::new("clang")
        .args(["-std=c11", "-fsyntax-only", "-w", "-ferror-limit=0"])
        .arg(&path)
        .output()
        .expect("these tests need clang on PATH");
    let log = String::from_utf8_lossy(&out.stderr);
    let lines: BTreeSet<usize> = log
        .lines()
        .filter(|line| line.contains(" error: "))
        .filter_map(|line| line.split_once(file)?.1.split(':').nth(1)?.parse::<usize>().ok())
        .map(|line| line - 1)
        .collect();
    assert_eq!(out.status.success(), lines.is_empty(), "{log}");
    lines
}

/// Spells a type as a chain of typedefs, one layer each, so no declarator syntax is involved.
fn typedef_chain(ty: &Type, id: &mut usize, out: &mut String) -> String {
    let mut fresh = || {
        *id += 1;
        format!("t{id}")
    };
    let mut last = fresh();
    let base = Type { layers: Vec::new(), base: ty.base.clone() };
    let base = Decl { storage: None, is_inline: false, name: None, ty: base }.to_c();
    let _ = write!(out, "typedef {base} {last}; ");
    for layer in ty.layers.iter().rev() {
        let params = match layer {
            Layer::Function(Params::List { params, .. }) if !params.is_empty() => {
                let names: Vec<_> = params.iter().map(|p| typedef_chain(&p.ty, id, out)).collect();
                names.join(", ")
            }
            _ => "void".into(),
        };
        *id += 1;
        let next = format!("t{id}");
        let _ = match layer {
            Layer::Pointer(q) if q.is_const => write!(out, "typedef {last} *const {next}; "),
            Layer::Pointer(_) => write!(out, "typedef {last} *{next}; "),
            Layer::Array(n) => write!(out, "typedef {last} {next}[{}]; ", n.as_deref().unwrap()),
            Layer::Function(_) => write!(out, "typedef {last} {next}({params}); "),
        };
        last = next;
    }
    last
}

#[test]
fn clang_agrees_on_what_each_declaration_means() {
    let mut id = 0;
    let mut source = String::new();
    for (i, mut decl) in decls(1, random_decl).into_iter().enumerate() {
        decl.name = Some(format!("x{i}"));
        let mut line = String::new();
        let chained = typedef_chain(&decl.ty, &mut id, &mut line);
        // Declaring a name twice is an error in C unless both types match.
        let _ = writeln!(source, "{line}extern {chained} x{i}; extern {};", decl.to_c());
    }
    let bad = bad_lines("meaning.c", &source);
    let first = bad.first().map(|&i| source.lines().nth(i).unwrap());
    assert!(bad.is_empty(), "{} mismatches, first: {first:?}", bad.len());
}

#[test]
fn clang_agrees_on_what_is_legal() {
    let decls: Vec<String> = decls(2, random_unchecked)
        .into_iter()
        .enumerate()
        .map(|(i, mut decl)| {
            decl.name = Some(format!("x{i}"));
            decl.to_c()
        })
        .collect();
    let bad = bad_lines("legal.c", &decls.iter().map(|c| format!("{c};\n")).collect::<String>());
    assert!(bad.len() > COUNT / 10 && bad.len() < COUNT, "the mix should have both kinds");
    for (i, c) in decls.iter().enumerate() {
        assert_eq!(parse_c(c).is_err(), bad.contains(&i), "clang disagrees about `{c}`");
    }
}

#[test]
fn round_trips_through_c_and_english() {
    for decl in decls(3, random_decl) {
        let c = decl.to_c();
        assert_eq!(parse_c(&c).unwrap()[0].decl, decl, "{c}");
        let english = to_english(&decl);
        assert_eq!(parse_english(&english).as_ref(), Ok(&decl), "{english}");
    }
}

#[test]
fn rustc_accepts_every_translation() {
    let mut source = String::from("#![allow(warnings)]\nuse core::ffi::*;\n");
    let mut translated = 0;
    for (i, mut decl) in decls(4, random_decl).into_iter().enumerate() {
        decl.name = Some(format!("x{i}"));
        let Ok(rust) = to_rust(&decl) else { continue };
        translated += 1;
        let _ = match decl.ty.layers.first() {
            Some(Layer::Function(_)) => writeln!(source, "{}", rust.code),
            _ => writeln!(source, "struct S{i} {{ {} }}", rust.code),
        };
    }
    assert_eq!(translated, COUNT);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join("translated.rs");
    std::fs::write(&path, source).unwrap();
    let out = Command::new("rustc")
        .args(["--edition=2024", "--crate-type=lib", "--emit=metadata", "--out-dir"])
        .args([&dir, &path])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn quiz_questions_have_one_right_answer() {
    let mut rng = Rng::new(5);
    for level in 0..200 {
        let q = question(&mut rng, level % 12);
        assert_eq!(q.choices.len(), 4);
        assert_eq!(q.choices[q.answer], to_english(&q.decl));
        assert_eq!(q.choices.iter().collect::<BTreeSet<_>>().len(), 4);
    }
}
