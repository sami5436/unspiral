use std::io::{BufRead, IsTerminal, Write, stdin, stdout};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use unspiral::quiz::{Rng, question};
use unspiral::{
    Palette, diagram, error_report, looks_like_english, parse_c, parse_english, to_english, to_rust,
};

const USAGE: &str = "\
Untangle C declarations.

Usage:
  unspiral 'char *(*(*x[3])(void))[5]'        explain a C declaration
  unspiral x is an array of 3 pointers to int write one from English
  unspiral                                    read one per line
  unspiral quiz                               see how far you get

Options:
  -s, --short    print only the translation
  -r, --rust     print only the Rust
  -h, --help     print this
  -V, --version  print the version

Quote C so your shell leaves the stars and brackets alone.
Set NO_COLOR to turn color off.
";

#[derive(Clone, Copy, PartialEq)]
enum Output {
    Full,
    Short,
    Rust,
}

fn main() -> ExitCode {
    let mut output = Output::Full;
    let mut words = Vec::new();
    for arg in std::env::args_os().skip(1) {
        let Ok(arg) = arg.into_string() else {
            eprintln!("error: arguments must be UTF-8");
            return ExitCode::from(2);
        };
        match arg.as_str() {
            "-h" | "--help" => {
                emit(USAGE);
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                emit(concat!("unspiral ", env!("CARGO_PKG_VERSION"), "\n"));
                return ExitCode::SUCCESS;
            }
            "-s" | "--short" => output = Output::Short,
            "-r" | "--rust" => output = Output::Rust,
            flag if flag.starts_with('-') => {
                eprintln!("error: unknown option `{flag}`\n\n{USAGE}");
                return ExitCode::from(2);
            }
            _ => words.push(arg),
        }
    }

    if words == ["quiz"] {
        return quiz(palette(stdout().is_terminal()));
    }
    if words.is_empty() {
        return read_lines(output);
    }
    explain(&words.join(" "), output)
}

fn palette(is_terminal: bool) -> Palette {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    if is_terminal && !no_color { Palette::Ansi } else { Palette::Plain }
}

/// Writes to stdout. A closed pipe, as in `unspiral ... | head -1`, is not an error.
fn emit(text: &str) {
    let _ = stdout().write_all(text.as_bytes()).and_then(|()| stdout().flush());
}

fn read_lines(output: Output) -> ExitCode {
    let interactive = stdin().is_terminal() && stdout().is_terminal();
    let mut status = ExitCode::SUCCESS;
    let mut lines = stdin().lock().lines();
    loop {
        if interactive {
            emit("unspiral> ");
        }
        match lines.next() {
            None => break,
            Some(Err(error)) => {
                eprintln!("error: {error}");
                return ExitCode::FAILURE;
            }
            Some(Ok(line)) if line.trim().is_empty() => {}
            Some(Ok(line)) => {
                if explain(&line, output) != ExitCode::SUCCESS && !interactive {
                    status = ExitCode::FAILURE;
                }
            }
        }
    }
    status
}

fn explain(input: &str, output: Output) -> ExitCode {
    // One line with single-width columns, so the marks line up.
    let input = input.trim().replace(|c: char| c.is_whitespace(), " ");
    match translate(&input, output) {
        Ok(text) => {
            emit(&text);
            ExitCode::SUCCESS
        }
        Err(report) => {
            eprint!("{report}");
            ExitCode::FAILURE
        }
    }
}

fn translate(input: &str, output: Output) -> Result<String, String> {
    let report = |error| error_report(input, &error, palette(std::io::stderr().is_terminal()));
    let from_english = looks_like_english(input);
    let source =
        if from_english { parse_english(input).map_err(report)?.to_c() } else { input.to_string() };
    let parsed = parse_c(&source).map_err(|e| error_report(&source, &e, Palette::Plain))?;
    if from_english && output == Output::Short {
        return Ok(source + ";\n");
    }

    let palette = palette(stdout().is_terminal());
    let mut out = String::new();
    for item in &parsed {
        let rust = to_rust(&item.decl);
        match output {
            Output::Short => out += &(to_english(&item.decl) + "\n"),
            Output::Rust => {
                let rust = rust.map_err(|why| format!("error: {why}\n"))?;
                out += &(rust.code + "\n");
            }
            Output::Full => {
                out += &format!("\n{}\n", diagram(&source, item, palette));
                let label = palette.paint("2", "Rust");
                out += &match rust {
                    Ok(rust) => {
                        let note = rust.note.map(|n| format!("        {n}\n")).unwrap_or_default();
                        format!("  {label}  {}\n{note}", rust.code)
                    }
                    Err(why) => format!("  {label}  none: {why}\n"),
                };
            }
        }
    }
    if output == Output::Full {
        out.push('\n');
    }
    Ok(out)
}

fn quiz(palette: Palette) -> ExitCode {
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64);
    let mut rng = Rng::new(seed);
    let mut lines = stdin().lock().lines();
    let mut streak = 0;
    loop {
        let question = question(&mut rng, streak);
        let c = question.decl.to_c();
        emit(&format!("\n  {}\n\n", palette.paint("1", &c)));
        for (i, choice) in question.choices.iter().enumerate() {
            emit(&format!("  {}. {choice}\n", i + 1));
        }
        let picked = loop {
            emit("\n  1 to 4, or q to stop: ");
            let line = match lines.next() {
                None => break None,
                Some(Ok(line)) => line,
                Some(Err(error)) => {
                    eprintln!("error: {error}");
                    return ExitCode::FAILURE;
                }
            };
            match line.trim() {
                "q" => break None,
                line => {
                    if let Ok(n @ 1..=4) = line.parse::<usize>() {
                        break Some(n - 1);
                    }
                }
            }
        };
        if picked == Some(question.answer) {
            streak += 1;
            emit(&format!("  Right. Streak: {streak}\n"));
            continue;
        }
        if picked.is_some()
            && let Ok(parsed) = parse_c(&c)
        {
            emit(&format!(
                "\n  Not quite. Read it like this:\n\n{}",
                diagram(&c, &parsed[0], palette)
            ));
        }
        emit(&format!("\n  Final streak: {streak}\n"));
        return ExitCode::SUCCESS;
    }
}
