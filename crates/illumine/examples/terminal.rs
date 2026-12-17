//! Prints a Rust snippet highlighted in 24-bit color, from the spans [`illumine::highlight`] gives
//! and the colors of a [`illumine::Palette`]: all a terminal or graphical interface needs.
//!
//! Run it with `cargo run -p illumine --example terminal`.

use std::time::Duration;

use color_eyre::eyre::{self, OptionExt as _};
use illumine::{Color, Deadline, Palette};

const SOURCE: &str = indoc::indoc! {r#"
    /// Greets `name`.
    fn greet(name: &str) -> String {
        format!("Hello, {name}!")
    }
"#};

fn main() -> eyre::Result<()> {
    let palette = Palette::named("github-dark").ok_or_eyre("github-dark is a built-in palette")?;
    let syntax = illumine::resolve_token("rust");
    let highlighted =
        illumine::highlight(&syntax, SOURCE, Deadline::after(Duration::from_secs(10)));

    for (line, spans) in SOURCE.split_inclusive('\n').zip(&highlighted.lines) {
        let mut at = 0;
        // Each span is a range in bytes of its line and the tone its text takes; the text
        // between spans is plain and keeps the terminal's own color.
        for (range, tone) in spans {
            let (Some(before), Some(token)) = (line.get(at..range.start), line.get(range.clone()))
            else {
                break;
            };
            let Color { red, green, blue } = palette.color(*tone).unwrap_or(palette.text);
            print!("{before}\x1b[38;2;{red};{green};{blue}m{token}\x1b[39m");
            at = range.end;
        }
        print!("{}", line.get(at..).unwrap_or_default());
    }
    Ok(())
}
