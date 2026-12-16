//! HTML for [`illumine`]'s highlighting, and the stylesheet that colors it.
//!
//! [`code`] writes a text and the spans [`illumine::highlight`] gives it as HTML: every byte of
//! the text, escaped, with each run in `<span class="hl-<tone>">`, where `<tone>` is the key of
//! its [`illumine::Tone`], such as `hl-keyword` or `hl-string`.
//! [`shell_session`] writes a shell session, whose commands are highlighted as Bash and whose
//! output keeps the styles of a terminal's escape sequences.
//! [`stylesheet`] colors both in a light and a dark palette and terminal theme, with CSS's
//! `light-dark()`.
//!
//! The HTML is what goes inside a `<code>` element; the page around it is the caller's.
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//!
//! use illumine::{Deadline, Palette, TerminalTheme};
//! use illumine_html::Pair;
//!
//! let source = "let answer = 42;";
//! let syntax = illumine::resolve_token("rust");
//! let lines = illumine::highlight(&syntax, source, Deadline::after(Duration::from_secs(1)));
//! let html = format!("<pre><code>{}</code></pre>", illumine_html::code(source, &lines));
//! assert!(html.contains(r#"<span class="hl-keyword">let</span>"#));
//!
//! let css = illumine_html::stylesheet(
//!     Pair {
//!         light: Palette::named("github-light").ok_or("no such palette")?,
//!         dark: Palette::named("github-dark").ok_or("no such palette")?,
//!     },
//!     Pair {
//!         light: TerminalTheme::default_light(),
//!         dark: TerminalTheme::default_dark(),
//!     },
//! );
//! assert!(css.contains(".hl-keyword { color: light-dark("));
//! # Ok::<_, Box<dyn std::error::Error>>(())
//! ```

use illumine::Span;

mod session;
mod stylesheet;

pub use session::shell_session;
pub use stylesheet::{Pair, stylesheet};

/// The prefix of a token's class, before its tone's key.
pub const CLASS_PREFIX: &str = "hl-";

/// The prefix of the classes of a terminal's text attributes, after [`CLASS_PREFIX`], such as
/// `hl-ansi-bold`.
pub const ATTRIBUTE_PREFIX: &str = "ansi-";

/// The HTML of `text`, escaped, every byte of it, with the runs of `lines`, one entry per line
/// as [`illumine::highlight`] gives them, wrapped in spans of their tones' classes.
#[must_use]
pub fn code(text: &str, lines: &[Vec<Span>]) -> String {
    let mut html = String::with_capacity(text.len() * 2);
    for (number, line) in text.split_inclusive('\n').enumerate() {
        let mut at = 0;
        for (range, tone) in lines.get(number).into_iter().flatten() {
            // Runs are ordered, end within the line and fall on character boundaries; one that
            // does not leaves the rest of the line plain rather than out of order.
            let (Some(before), Some(token)) = (line.get(at..range.start), line.get(range.clone()))
            else {
                break;
            };
            escape(&mut html, before);
            html.push_str(r#"<span class=""#);
            html.push_str(CLASS_PREFIX);
            html.push_str(tone.key());
            html.push_str(r#"">"#);
            escape(&mut html, token);
            html.push_str("</span>");
            at = range.end;
        }
        escape(&mut html, line.get(at..).unwrap_or_default());
    }
    html
}

/// Appends `text` to `html`, its markup characters and quotes escaped.
fn escape(html: &mut String, text: &str) {
    for letter in text.chars() {
        match letter {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            _ => html.push(letter),
        }
    }
}
