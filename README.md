# unspiral

Untangle C declarations. `unspiral` shows the order to read them in, says what they mean in English, and gives you the matching Rust FFI type.

![unspiral explaining char *(*(*x[3])(void))[5] one step at a time](assets/demo.svg)

It also works backwards. Describe the type and get the C:

```console
$ unspiral -s cmp is an alias for a pointer to a function taking '(int, int)' and returning a bool
typedef bool (*cmp)(int, int);
```

## Install

You need [Rust](https://rustup.rs) 1.88 or later.

```sh
cargo install --git https://github.com/sami5436/unspiral
```

There are no dependencies.

## Use

Quote C so that your shell leaves the stars and brackets alone.

| Command | Result |
| --- | --- |
| `unspiral 'int *(*f)(void)'` | The diagram, the English, and the Rust |
| `unspiral x is an array of 3 pointers to int` | The same, starting from English |
| `unspiral -s '...'` | Only the translation, for scripts |
| `unspiral -r '...'` | Only the Rust |
| `unspiral < decls.txt` | One declaration per line |
| `unspiral quiz` | Multiple choice that gets harder until you miss |

The classic `cdecl` wording works too: `declare x as array 3 of pointer to int`.

When a declaration breaks the rules of C, the error points at the part that is wrong:

```console
$ unspiral 'int f(int)[3]'
error: a function cannot return an array
  int f(int)[3]
            ^^^
help: return a pointer to the array, or wrap the array in a struct
```

To use it as a library, start with `parse_c`, `to_english`, and `to_rust`. Run `cargo doc --open` for the reference.

## How it is tested

The tests generate random declarations and let real compilers judge them:

- **Meaning.** Each type is rebuilt as a chain of one-step typedefs. `clang` must agree that it matches the declaration.
- **Legality.** `unspiral` and `clang` must accept and reject the same declarations.
- **Rust.** `rustc` must compile every translation.
- **Round trips.** C and English must both parse back to the type they came from.

Each test runs 5,000 declarations. Run them with `cargo test`. You need `clang` on your `PATH`.

## Limits

- It reads C, not C++.
- It reads declarations only. Leave out initializers, struct bodies, bit-fields, and attributes.
- It does not know your typedefs. Any unknown name is taken as a type, and `int f(foo)` is read as a parameter list, but `int (foo)` declares `foo`.

## Related tools

[`cdecl`](https://github.com/paul-j-lucas/cdecl) is the original, and it covers C++ and far more of the language. [`c2e`](https://github.com/kdkasad/c2e) is another Rust tool that explains C in English, and it runs in the browser.

## License

MIT or Apache 2.0, at your option.
