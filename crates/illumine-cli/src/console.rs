//! Shell sessions: `console` blocks, whose commands follow a `$ ` prompt and whose output keeps
//! the styles of the SGR escape sequences a captured terminal leaves in it.
//!
//! A block holds those sequences as text, or as the empty `<span data-sgr="…">` markers a site
//! generator writes in their place, such as hugo-recto's `terminal` shortcode, which the page's
//! rewriter turns back into sequences ([`sgr_sequence`]).
//! The text is read as a terminal reads it, with `anstyle-parse`: every escape sequence, and
//! every control character but tabs and line breaks, is taken out, and the SGR sequences style
//! the text after them.
//!
//! A line of that text that starts with `$ ` is a command, and so is each line after a command
//! line that ends in an unescaped `\`.
//! Its `$` is punctuation, `hl-punctuation`, and the rest is highlighted as a `bash` block is.
//! Every other line is output: its bold, dim, italic and underlined text takes the classes
//! `hl-ansi-bold` and so on, and its colors are inline styles, an indexed color `N` as
//! `var(--ansi-N)`, which `illumine css` defines for the 16 base colors, with xterm's color as
//! the fallback for the others, and a truecolor as itself.

use std::ops::Range;

use anstyle_parse::{DefaultCharAccumulator, Params, ParamsIter, Parser, Perform};
use illumine::{Color, Deadline};

use crate::page::{CLASS_PREFIX, escape, markup as highlighted};

/// The language of a shell session's block.
pub const LANGUAGE: &str = "console";

/// The prefix of the classes of a terminal's text attributes, after [`CLASS_PREFIX`].
pub const ATTRIBUTE_PREFIX: &str = "ansi-";

/// The SGR sequence whose parameters a `data-sgr` marker holds, such as `1;31`, or `None` when
/// they are not an SGR sequence's: digits, `;` and `:` only.
pub fn sgr_sequence(parameters: &str) -> Option<String> {
    parameters
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b';' | b':'))
        .then(|| format!("\x1b[{parameters}m"))
}

/// The HTML of the shell session `source`: every byte of the text a terminal shows of it,
/// escaped, its commands highlighted until `deadline` and its output in its styles.
pub fn markup(source: &str, deadline: Deadline<'_>) -> String {
    let mut parser = Parser::<DefaultCharAccumulator>::default();
    let mut screen = Screen::default();
    for byte in source.bytes() {
        parser.advance(&mut screen, byte);
    }
    let Screen {
        text, stretches, ..
    } = screen;

    let bash = illumine::resolve_token("bash");
    let mut html = String::with_capacity(text.len() * 2);
    let mut at = 0;
    while at < text.len() {
        let mut line = line_at(&text, at);
        if text
            .get(at..line.end)
            .is_some_and(|line| line.starts_with("$ "))
        {
            // A command, continued through each line after one that ends in `\`
            while text.get(..line.end).is_some_and(continues) && line.next < text.len() {
                line = line_at(&text, line.next);
            }
            let command = text.get(at + "$ ".len()..line.end).unwrap_or_default();
            html.push_str(r#"<span class=""#);
            html.push_str(CLASS_PREFIX);
            html.push_str(r#"punctuation">$</span> "#);
            html.push_str(&highlighted(
                command,
                &illumine::highlight(&bash, command, deadline),
            ));
        } else {
            // Output
            write_output(&mut html, &text, &stretches, at..line.end);
        }
        escape(&mut html, text.get(line.end..line.next).unwrap_or_default());
        at = line.next;
    }
    html
}

/// Whether a command line that ends `text` continues on the next line: it ends in a `\` that
/// is not itself escaped, as Bash reads it.
fn continues(text: &str) -> bool {
    let backslashes = text.len() - text.trim_end_matches('\\').len();
    backslashes % 2 == 1
}

/// Where a line of a text ends.
struct LineEnd {
    /// The end of its text, before its line break, `\n` or `\r\n`.
    end: usize,
    /// The start of the next line, past its line break.
    next: usize,
}

/// Where the line that starts at `at` in `text` ends.
fn line_at(text: &str, at: usize) -> LineEnd {
    let rest = text.get(at..).unwrap_or_default();
    match rest.find('\n') {
        Some(newline) => {
            let line = rest.get(..newline).unwrap_or_default();
            let line = line.strip_suffix('\r').unwrap_or(line);
            LineEnd {
                end: at + line.len(),
                next: at + newline + 1,
            }
        }
        None => LineEnd {
            end: text.len(),
            next: text.len(),
        },
    }
}

/// The style SGR sequences give a terminal's text, as far as a page draws it: reverse video,
/// blinking and the terminal's other attributes are left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct TerminalStyle {
    /// The text's color, or `None` for the default text color.
    foreground: Option<TerminalColor>,
    /// The background's color, or `None` for none.
    background: Option<TerminalColor>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
}

/// A color of a terminal's text or background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TerminalColor {
    /// The color at this index of the terminal's 256 colors.
    Indexed(u8),
    /// A truecolor.
    Exact(Color),
}

/// A stretch of a session's text, in bytes, in one style.
#[derive(Debug)]
struct Stretch {
    range: Range<usize>,
    style: TerminalStyle,
}

/// What a terminal shows of a text: the text it draws, in the styles it draws it in.
#[derive(Default)]
struct Screen {
    text: String,
    /// The style the next character takes.
    style: TerminalStyle,
    /// The text's stretches in order, adjacent ones of the same style merged.
    stretches: Vec<Stretch>,
}

impl Screen {
    /// Draws `letter` in the current style.
    fn draw(&mut self, letter: char) {
        let start = self.text.len();
        self.text.push(letter);
        let end = self.text.len();
        match self.stretches.last_mut() {
            Some(last) if last.style == self.style => last.range.end = end,
            _ => self.stretches.push(Stretch {
                range: start..end,
                style: self.style,
            }),
        }
    }
}

/// The parser's actions on the screen: characters are drawn, and SGR sequences style what
/// follows them; every other escape sequence and control character leaves nothing behind.
impl Perform for Screen {
    fn print(&mut self, letter: char) {
        // DEL and the C1 controls, such as an 8-bit CSI, arrive as characters.
        if !letter.is_control() {
            self.draw(letter);
        }
    }

    fn execute(&mut self, byte: u8) {
        if matches!(byte, b'\t' | b'\n' | b'\r') {
            self.draw(char::from(byte));
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: u8) {
        // A private marker, as in xterm's `ESC [>4;2m`, is an intermediate and makes it another
        // sequence.
        if action == b'm' && intermediates.is_empty() && !ignore {
            self.style.apply(params);
        }
    }
}

impl TerminalStyle {
    /// Applies the parameters of one SGR sequence, such as `1;31` of `ESC [1;31m`.
    ///
    /// No parameter, or an empty one, is 0, a reset.
    /// A color takes the parameters after it, `38;5;n`, or its subparameters, `38:5:n`.
    fn apply(&mut self, params: &Params) {
        if params.is_empty() {
            *self = Self::default();
        }
        let mut params = params.iter();
        while let Some(param) = params.next() {
            let Some((&code, subparameters)) = param.split_first() else {
                continue;
            };
            match code {
                0 => *self = Self::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                // `4:0` is no underline, and `4:n` an underline of style `n`.
                4 => self.underline = subparameters.first() != Some(&0),
                22 => (self.bold, self.dim) = (false, false),
                23 => self.italic = false,
                24 => self.underline = false,
                30..=37 => self.foreground = indexed(code - 30),
                38 => self.foreground = extended(subparameters, &mut params),
                39 => self.foreground = None,
                40..=47 => self.background = indexed(code - 40),
                48 => self.background = extended(subparameters, &mut params),
                49 => self.background = None,
                // An underline color, which a page does not draw, still takes its parameters.
                58 => _ = extended(subparameters, &mut params),
                90..=97 => self.foreground = indexed(code - 90 + 8),
                100..=107 => self.background = indexed(code - 100 + 8),
                _ => {}
            }
        }
    }
}

/// The indexed color `index`, below 256.
fn indexed(index: u16) -> Option<TerminalColor> {
    u8::try_from(index).ok().map(TerminalColor::Indexed)
}

/// The color after a 38 or 48: `5;n` or `2;r;g;b` in the parameters after it, or `5:n` and
/// `2:r:g:b`, or `2::r:g:b` with a color space, in its subparameters; `None`, the default color,
/// for anything else.
fn extended(subparameters: &[u16], params: &mut ParamsIter<'_>) -> Option<TerminalColor> {
    if let Some((&kind, values)) = subparameters.split_first() {
        return match (kind, values) {
            (5, &[index]) => indexed(index),
            (2, &[red, green, blue] | &[_, red, green, blue]) => exact(red, green, blue),
            _ => None,
        };
    }
    let mut next = || params.next().and_then(|param| param.first().copied());
    match next()? {
        5 => indexed(next()?),
        2 => {
            let (red, green, blue) = (next()?, next()?, next()?);
            exact(red, green, blue)
        }
        _ => None,
    }
}

/// The truecolor of these channels, each below 256.
fn exact(red: u16, green: u16, blue: u16) -> Option<TerminalColor> {
    Some(TerminalColor::Exact(Color {
        red: u8::try_from(red).ok()?,
        green: u8::try_from(green).ok()?,
        blue: u8::try_from(blue).ok()?,
    }))
}

/// Appends the part of `text` within `range` to `html`, each of its ordered `stretches` escaped
/// and in a span of its style unless it is plain.
fn write_output(html: &mut String, text: &str, stretches: &[Stretch], range: Range<usize>) {
    let first = stretches.partition_point(|stretch| stretch.range.end <= range.start);
    for stretch in stretches.get(first..).unwrap_or_default() {
        if stretch.range.start >= range.end {
            break;
        }
        let piece = text
            .get(stretch.range.start.max(range.start)..stretch.range.end.min(range.end))
            .unwrap_or_default();
        if stretch.style == TerminalStyle::default() {
            escape(html, piece);
            continue;
        }
        open_span(html, stretch.style);
        escape(html, piece);
        html.push_str("</span>");
    }
}

/// Appends the start tag of a span in `style` to `html`: the classes of its attributes and its
/// colors as an inline style.
fn open_span(html: &mut String, style: TerminalStyle) {
    let TerminalStyle {
        foreground,
        background,
        bold,
        dim,
        italic,
        underline,
    } = style;
    let attributes = [
        (bold, "bold"),
        (dim, "dim"),
        (italic, "italic"),
        (underline, "underline"),
    ];
    let classes: Vec<String> = attributes
        .into_iter()
        .filter(|&(set, _)| set)
        .map(|(_, name)| format!("{CLASS_PREFIX}{ATTRIBUTE_PREFIX}{name}"))
        .collect();
    let colors = [(foreground, "color"), (background, "background-color")];
    let declarations: Vec<String> = colors
        .into_iter()
        .filter_map(|(color, property)| Some(format!("{property}: {}", css_color(color?))))
        .collect();
    html.push_str("<span");
    if !classes.is_empty() {
        html.push_str(r#" class=""#);
        html.push_str(&classes.join(" "));
        html.push('"');
    }
    if !declarations.is_empty() {
        html.push_str(r#" style=""#);
        html.push_str(&declarations.join("; "));
        html.push('"');
    }
    html.push('>');
}

/// `color` in CSS: an indexed color as its custom property, with xterm's color as the fallback
/// past the 16 base colors, which a stylesheet always defines, and a truecolor as itself.
fn css_color(color: TerminalColor) -> String {
    match color {
        TerminalColor::Indexed(index) if index < 16 => format!("var(--ansi-{index})"),
        TerminalColor::Indexed(index) => format!("var(--ansi-{index}, {})", xterm(index)),
        TerminalColor::Exact(color) => color.to_string(),
    }
}

/// xterm's color at `index`, 16 or above: its 6×6×6 color cube from 16 to 231, then 24 grays.
fn xterm(index: u8) -> Color {
    if index >= 232 {
        let level = 8 + 10 * (index - 232);
        return Color {
            red: level,
            green: level,
            blue: level,
        };
    }
    let cube = index.saturating_sub(16);
    let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
    Color {
        red: level(cube / 36),
        green: level(cube / 6 % 6),
        blue: level(cube % 6),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use googletest::prelude::*;
    use indoc::indoc;

    use super::*;

    /// A deadline no test reaches, so debug builds' slowness never turns highlights plain.
    fn far() -> Deadline<'static> {
        Deadline::after(Duration::from_secs(600))
    }

    /// A hand-written session keeps its text: its `$` is punctuation and its command Bash, while
    /// output stays plain, even where it would be Bash.
    #[gtest]
    fn highlights_commands_and_leaves_output_plain() {
        let html = markup(
            indoc! {"
                $ bumpversion show-bump major --dry-run
                old_version=1.4.2 & <done>
                if then
            "},
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                <span class="hl-punctuation">$</span> <span class="hl-function">bumpversion</span> <span class="hl-parameter">show-bump</span> <span class="hl-parameter">major</span> <span class="hl-parameter">--dry-run</span>
                old_version=1.4.2 &amp; &lt;done&gt;
                if then
            "#})
        );
    }

    /// A command line that ends in `\` continues on the next line, which has no prompt and is
    /// highlighted with it as one command; the line after it is output again.
    #[gtest]
    fn continues_a_command_after_a_backslash() {
        let html = markup(
            indoc! {r#"
                $ docker run \
                  --name "web" \
                  nginx
                started
            "#},
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                <span class="hl-punctuation">$</span> <span class="hl-function">docker</span> <span class="hl-parameter">run</span> \
                  <span class="hl-parameter">--name</span> <span class="hl-string">&quot;web&quot;</span> \
                  <span class="hl-parameter">nginx</span>
                started
            "#})
        );

        // A `\\` at the end is an escaped backslash, which ends the command.
        let html = markup("$ echo a\\\\\nb\n", far());
        expect_that!(html, ends_with("\nb\n"));
    }

    /// An escape between a command's `\` and its CRLF line break still continues it, and every
    /// line break stays a CRLF.
    #[gtest]
    fn continues_a_command_across_an_escape_before_its_line_break() {
        let html = markup("$ ls \\\r\x1b[0m\n  -l\r\nout\r\n", far());

        let expected = indoc! {r#"
            <span class="hl-punctuation">$</span> <span class="hl-function">ls</span> \
              <span class="hl-parameter">-l</span>
            out
        "#};
        expect_that!(html, eq(&expected.replace('\n', "\r\n")));
    }

    /// The 16 base colors, as text and background colors, take their custom properties, and
    /// the attributes their classes, until a reset, also across a line break.
    #[gtest]
    fn styles_output_by_its_sgr_sequences() {
        let html = markup(
            indoc! {"
                \x1b[1;32mok\x1b[0m done \x1b[91;44mbright\x1b[39;49m plain
                \x1b[3;4mslant\x1b[23m under\x1b[24m \x1b[2mdim\x1b[22m
                \x1b[31mred
                still red\x1b[m
            "},
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                <span class="hl-ansi-bold" style="color: var(--ansi-2)">ok</span> done <span style="color: var(--ansi-9); background-color: var(--ansi-4)">bright</span> plain
                <span class="hl-ansi-italic hl-ansi-underline">slant</span><span class="hl-ansi-underline"> under</span> <span class="hl-ansi-dim">dim</span>
                <span style="color: var(--ansi-1)">red</span>
                <span style="color: var(--ansi-1)">still red</span>
            "#})
        );
    }

    /// A 256-color past the base ones falls back to xterm's color, a truecolor is itself, both
    /// forms, `38;5;n` and `38:5:n`, read alike, and a color's own parameters are not read as
    /// attributes.
    #[gtest]
    fn reads_extended_colors() {
        let html = markup(
            "\x1b[58;5;3;38;5;1ma\x1b[38;5;196mb\x1b[38;5;244mc\x1b[38;2;255;3;4md\
             \x1b[38:5:21me\x1b[38:2::1:2:3mf\x1b[0;48;5;22mg\n",
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                <span style="color: var(--ansi-1)">a</span><span style="color: var(--ansi-196, #ff0000)">b</span><span style="color: var(--ansi-244, #808080)">c</span><span style="color: #ff0304">d</span><span style="color: var(--ansi-21, #0000ff)">e</span><span style="color: #010203">f</span><span style="background-color: var(--ansi-22, #005f00)">g</span>
            "#})
        );
    }

    /// Every other escape sequence is taken out and its text kept: cursor and erase sequences,
    /// an OSC 8 hyperlink with either terminator, a private SGR-like sequence, two-byte escapes,
    /// a device control string over several lines, a prompt behind an escape, and a lone ESC at
    /// the end.
    #[gtest]
    fn takes_out_every_other_escape() {
        let html = markup(
            indoc! {"
                \x1b[2K\x1b[1Gprogress\x1b[?25h
                \x1b]8;;https://example.com\x07link\x1b]8;;\x07
                \x1b]8;;https://example.com\x1b\\st\x1b]8;;\x1b\\
                \x1b[>4;2mkeys\x1b=\x1b(Bcharset\x07\x08
                before\x1bP0pS(E)\r
                P[100,100]\x1b\\after
                \x1b[0m$ echo hi
                \x1b"},
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                progress
                link
                st
                keyscharset
                beforeafter
                <span class="hl-punctuation">$</span> <span class="hl-function">echo</span> <span class="hl-parameter">hi</span>
            "#})
        );
    }

    /// No escape sequence leaves an ESC or another control character behind, whatever byte
    /// follows its start, so none reaches a page.
    #[gtest]
    fn leaves_no_control_character() {
        let leaves_control = |html: &str| {
            html.chars()
                .any(|letter| letter.is_control() && !matches!(letter, '\t' | '\n' | '\r'))
        };
        for start in ["\x1b", "\x1b[", "\x1b[1;", "\x1b]", "\x1bP", "\x1b[38;5;"] {
            for byte in 0..=0x7f_u8 {
                let source = format!("a{start}{}b\x1b[31mc\n$ x{start}\n", char::from(byte));
                let html = markup(&source, far());
                expect_that!(
                    leaves_control(&html),
                    eq(false),
                    "{source:?} leaves {html:?}"
                );
            }
        }
        // DEL and the C1 controls, such as the 8-bit CSI and OSC, which a terminal does not
        // draw either
        for letter in '\u{7f}'..='\u{9f}' {
            let source = format!("a{letter}31mb\n$ echo {letter}1m\n");
            let html = markup(&source, far());
            expect_that!(
                leaves_control(&html),
                eq(false),
                "{source:?} leaves {html:?}"
            );
        }
    }

    /// A marker's parameters make an SGR sequence only when they are digits and separators.
    #[gtest]
    fn reads_markers_of_sgr_sequences_only() {
        expect_that!(sgr_sequence("1;38:5:2"), some(eq("\x1b[1;38:5:2m")));
        expect_that!(sgr_sequence(""), some(eq("\x1b[m")));
        expect_that!(sgr_sequence("1m\x1b[2J"), none());
        expect_that!(sgr_sequence("?25"), none());
    }
}
