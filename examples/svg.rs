//! Renders the README image from real output: `cargo run --example svg > assets/demo.svg`

use unspiral::{Palette, diagram, parse_c, to_rust};

const SOURCE: &str = "char *(*(*x[3])(void))[5]";
const COLUMN: f32 = 9.0;
const LINE: usize = 24;

fn main() {
    let parsed = &parse_c(SOURCE).unwrap()[0];
    let rust = to_rust(&parsed.decl).unwrap().code;
    let screen = format!(
        "$ unspiral '{SOURCE}'\n\n{}\n  {}  {rust}",
        diagram(SOURCE, parsed, Palette::Ansi),
        Palette::Ansi.paint("2", "Rust")
    );
    let lines: Vec<&str> = screen.lines().collect();
    let (width, height) = (780, lines.len() * LINE + 32);
    println!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" role=\"img\" \
         aria-label=\"unspiral explaining {SOURCE} one step at a time\">\n\
         <rect width=\"{width}\" height=\"{height}\" rx=\"10\" fill=\"#16181d\"/>\n\
         <g font-family=\"ui-monospace, SFMono-Regular, Menlo, Consolas, monospace\" font-size=\"15\">"
    );
    for (row, line) in lines.iter().enumerate() {
        draw(line, 32 + row * LINE);
    }
    println!("</g>\n</svg>");
}

/// Places each run of one color at its exact column, whatever font the reader has.
fn draw(line: &str, y: usize) {
    let mut column = 0;
    let mut color = "#d7dae0";
    for (i, run) in line.split("\x1b[").enumerate() {
        let text = match run.split_once('m') {
            Some((code, text)) if i > 0 => {
                color = css(code);
                text
            }
            _ => run,
        };
        let count = text.chars().count();
        if !text.trim().is_empty() {
            let lead = text.chars().take_while(|c| *c == ' ').count();
            let shown = text.trim();
            let x = 20.0 + (column + lead) as f32 * COLUMN;
            let length = shown.chars().count() as f32 * COLUMN;
            let escaped = shown.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            println!(
                "<text x=\"{x}\" y=\"{y}\" textLength=\"{length}\" fill=\"{color}\">{escaped}</text>"
            );
        }
        column += count;
    }
}

fn css(code: &str) -> &'static str {
    match code {
        "1;36" => "#56d4dd",
        "1;33" => "#e8c26a",
        "1;35" => "#d68fe0",
        "1;32" => "#8ccf7e",
        "1;34" => "#7aa8f7",
        "1;31" => "#f0808a",
        "2" => "#8b909c",
        _ => "#d7dae0",
    }
}
