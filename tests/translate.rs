//! Translations checked by hand, including the ones C programmers argue about.

use unspiral::{looks_like_english, parse_c, parse_english, to_english, to_rust};

fn english(c: &str) -> String {
    let parsed = parse_c(c).unwrap_or_else(|e| panic!("{c}: {e:?}"));
    parsed.iter().map(|p| to_english(&p.decl)).collect::<Vec<_>>().join("; ")
}

fn rust(c: &str) -> String {
    match to_rust(&parse_c(c).unwrap()[0].decl) {
        Ok(rust) => rust.code,
        Err(why) => format!("none: {why}"),
    }
}

fn error(c: &str) -> (String, String) {
    let e = parse_c(c).expect_err(c);
    (c.get(e.span).unwrap_or_default().into(), e.message)
}

#[test]
fn c_to_english() {
    for (c, want) in [
        ("int x", "x is an int"),
        ("int *x[3]", "x is an array of 3 pointers to int"),
        ("int (*x)[3]", "x is a pointer to an array of 3 int"),
        ("int* a, b;", "a is a pointer to int; b is an int"),
        ("const char *p", "p is a pointer to const char"),
        ("char const *p", "p is a pointer to const char"),
        ("char *const p", "p is a const pointer to char"),
        ("long unsigned int long x", "x is an unsigned long long"),
        ("(void (*)(int))", "a pointer to a function taking (int) and returning void"),
        ("typedef struct node *list", "list is an alias for a pointer to struct node"),
        (
            "static inline int f(void)",
            "static inline f is a function taking no arguments and returning an int",
        ),
        ("int f()", "f is a function taking unspecified arguments and returning an int"),
        (
            "int printf(const char *fmt, ...)",
            "printf is a function taking (fmt as a pointer to const char, ...) and returning an int",
        ),
        ("int m[ROWS][4 * 2]", "m is an array [ROWS] of arrays [4 * 2] of int"),
        (
            "void (*signal(int sig, void (*func)(int)))(int)",
            "signal is a function taking (sig as int, func as a pointer to a function taking (int) and returning void) \
             and returning a pointer to a function taking (int) and returning void",
        ),
        ("struct class virtual", "virtual is a struct class"),
        ("int is(void)", "is is a function taking no arguments and returning an int"),
        ("extern void x", "extern x is void"),
        ("int f(size_t)", "f is a function taking (size_t) and returning an int"),
        (
            "int f(widget *w)",
            "f is a function taking (w as a pointer to widget) and returning an int",
        ),
    ] {
        assert_eq!(english(c), want, "{c}");
    }
}

#[test]
fn english_to_c() {
    for (english, want) in [
        ("x is an array of 3 pointers to ints", "int *x[3]"),
        (
            "declare x as array 3 of pointer to function (void) returning pointer to char",
            "char *(*x[3])(void)",
        ),
        ("declare f as function returning int", "int f()"),
        (
            "cmp is an alias for a pointer to a function taking (int) and returning a bool",
            "typedef bool (*cmp)(int)",
        ),
        ("x is a struct pointers", "struct pointers x"),
        ("pointers is an array of 3 unsigned ints", "unsigned int pointers[3]"),
        ("a pointer to an array of 3 int", "int (*)[3]"),
        ("static x is a const pointer to const char", "static const char *const x"),
    ] {
        assert!(looks_like_english(english), "{english}");
        assert_eq!(parse_english(english).unwrap().to_c(), want, "{english}");
    }
    for c in ["int x", "a x", "const char *is", "pointer p", "struct a *is[3]"] {
        assert!(!looks_like_english(c), "{c}");
    }
}

#[test]
fn c_to_rust() {
    for (c, want) in [
        ("const char *p", "p: *const c_char"),
        ("char *const p", "p: *mut c_char"),
        ("char *const *p", "p: *const *mut c_char"),
        ("const int (*p)[3]", "p: *const [c_int; 3]"),
        ("int (*p)[3]", "p: *mut [c_int; 3]"),
        ("int f(const int m[][3])", "unsafe extern \"C\" { fn f(m: *const [c_int; 3]) -> c_int; }"),
        ("void self(void)", "unsafe extern \"C\" { #[link_name = \"self\"] fn self_(); }"),
        (
            "int f()",
            "none: `()` does not say what the arguments are. Write `(void)` if there are none",
        ),
        ("int x[010]", "x: [c_int; 8]"),
        ("int x[0x10UL]", "x: [c_int; 16]"),
        ("int (*type)(size_t n)", "r#type: Option<unsafe extern \"C\" fn(n: usize) -> c_int>"),
        (
            "int main(int argc, char *argv[])",
            "unsafe extern \"C\" { fn main(argc: c_int, argv: *mut *mut c_char) -> c_int; }",
        ),
        (
            "void each(void f(int))",
            "unsafe extern \"C\" { fn each(f: Option<unsafe extern \"C\" fn(c_int)>); }",
        ),
        ("extern const int x", "unsafe extern \"C\" { static x: c_int; }"),
        ("extern int x", "unsafe extern \"C\" { static mut x: c_int; }"),
        ("long double x", "none: Rust has no long double"),
        ("int x[]", "none: Rust has no array of unknown size"),
    ] {
        assert_eq!(rust(c), want, "{c}");
    }
    assert!(to_rust(&parse_c("volatile int *p").unwrap()[0].decl).unwrap().note.is_some());
}

#[test]
fn errors_point_at_the_problem() {
    for (c, at, message) in [
        ("int f(int)[3]", "[3]", "a function cannot return an array"),
        ("int x[3](int)", "(int)", "an array cannot hold functions"),
        ("int x[2][]", "[]", "only the first dimension of an array can be left empty"),
        ("int x[-1]", "[-1]", "an array size cannot be negative"),
        ("int x[- 1]", "[- 1]", "an array size cannot be negative"),
        ("int f(int a[static -1])", "[static -1]", "an array size cannot be negative"),
        ("int f(int a[static])", "[static]", "`static` needs a size after it"),
        ("int f(int x, int x)", "int x", "two parameters have the same name"),
        ("struct int *p", "int", "expected a name after `struct`, found `int`"),
        ("struct _Generic x", "_Generic", "expected a name after `struct`, found `_Generic`"),
        ("void x", "void", "a variable cannot be void"),
        ("int x = 3", "=", "expected the end, found `=`"),
        ("int &x", "&", "expected the end, found `&`"),
        ("int x[3", "[", "this `[` is never closed"),
        ("unsigned float x", "unsigned float", "`unsigned float` is not a C type"),
        ("*x", "*", "expected a type, found `*`"),
        ("int caf\u{e9}", "\u{e9}", "only plain ASCII is allowed here"),
        ("", "", "expected a type, but the input stops here"),
    ] {
        assert_eq!(error(c), (at.to_string(), message.to_string()), "{c}");
    }
}

#[test]
fn hostile_nesting_is_an_error() {
    for c in [
        "(".repeat(50_000),
        format!("int {}x", "*".repeat(50_000)),
        "int x".to_string() + &"(int".repeat(50_000),
        "int x".to_string() + &"[1]".repeat(50_000),
    ] {
        assert!(parse_c(&c).is_err());
    }
    let english = "x is ".to_string() + &"a pointer to ".repeat(50_000) + "int";
    assert!(parse_english(&english).is_err());
}

#[test]
fn the_deepest_allowed_type_translates() {
    let mut c = "int".to_string();
    while let Ok(parsed) = parse_c(&format!("int (*x{})({c})", "[1]".repeat(60))) {
        to_english(&parsed[0].decl);
        to_rust(&parsed[0].decl).unwrap();
        c = parsed[0].decl.to_c().replace('x', "");
    }
    assert!(c.len() > 1_000);
}
