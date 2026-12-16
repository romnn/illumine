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
    let lines = illumine::highlight(&syntax, SOURCE, Deadline::after(Duration::from_secs(10)));

    for (number, line) in SOURCE.split_inclusive('\n').enumerate() {
        let mut at = 0;
        // Each span is a range in bytes of its line and the tone its text takes.
        for (range, tone) in lines.get(number).into_iter().flatten() {
            let (Some(before), Some(token)) = (line.get(at..range.start), line.get(range.clone()))
            else {
                break;
            };
            print!("{before}");
            match palette.color(*tone) {
                Some(Color { red, green, blue }) => {
                    print!("\x1b[38;2;{red};{green};{blue}m{token}\x1b[39m");
                }
                // Plain text takes the terminal's own color.
                None => print!("{token}"),
            }
            at = range.end;
        }
        print!("{}", line.get(at..).unwrap_or_default());
    }
    Ok(())
}
