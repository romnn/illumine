//! HTML for [`illumine`]'s highlighting, and the stylesheet that colors it.
//!
//! [`code`] writes a text and the spans [`illumine::highlight`] gives it as HTML: every byte of
//! the text, escaped, with each run in `<span class="hl-<tone>">`, where `<tone>` is the key of
//! its [`illumine::Tone`], such as `hl-keyword` or `hl-string`.
//! [`shell_session`] writes a shell session, whose commands are highlighted as Bash and whose
//! output keeps the styles of a terminal's escape sequences.
//! Output styles take the classes `hl-ansi-bold`, `hl-ansi-dim`, `hl-ansi-italic` and
//! `hl-ansi-underline`.
//! [`stylesheet()`] colors both in a light and a dark palette and terminal theme, with CSS's
//! `light-dark()`.
//!
//! The HTML is what goes inside a `<code>` element; the page around it is the caller's.
//!
//! Like [`illumine`], this crate needs illumine's `[patch.crates-io]` section at the root of the
//! workspace that builds it, as [`illumine`]'s documentation describes.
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
//! let highlighted =
//!     illumine::highlight(&syntax, source, Deadline::after(Duration::from_secs(10)));
//! let html = format!(
//!     "<pre><code>{}</code></pre>",
//!     illumine_html::code(source, &highlighted.lines)
//! );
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
const CLASS_PREFIX: &str = "hl-";

/// The prefix of the classes of a terminal's text attributes, after [`CLASS_PREFIX`].
const ATTRIBUTE_PREFIX: &str = "ansi-";

/// The HTML of `text` with the runs of `lines` wrapped in spans of their tones' classes.
///
/// `lines` holds one entry per line of `text`, as [`illumine::highlight`] gives them: each run's
/// range is in bytes of its line, line break included.
/// Every byte of `text` is kept, escaped.
/// A run that is out of order, ends past its line or splits a character leaves the rest of its
/// line plain.
#[must_use]
pub fn code(text: &str, lines: &[Vec<Span>]) -> String {
    let mut html = String::with_capacity(text.len() * 2);
    for (number, line) in text.split_inclusive('\n').enumerate() {
        let mut at = 0;
        for (range, tone) in lines.get(number).into_iter().flatten() {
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
