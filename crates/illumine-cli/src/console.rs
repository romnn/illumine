//! Shell sessions: the `console` language, whose blocks show commands after a `$ ` prompt and the
//! output they print, colored by the ANSI escapes a captured terminal leaves in it.
//!
//! A line whose text starts with `$ ` is a command, and so is every line after a command line that
//! ends in `\`.
//! A command is highlighted as a `bash` block is, after its prompt marker in a class of its own,
//! `hl-prompt`.
//! Every other line is output: its text, styled by the SGR escapes in it as a terminal styles it,
//! in `hl-ansi-*` classes (see [`Style`]).
//! Every escape sequence is taken out of the text, so none reaches the page.

use illumine::{Deadline, TERMINAL_COLORS};

use crate::page::{CLASS_PREFIX, escape, markup as highlighted};

/// The names a block gives a shell session: GitHub's for its `ShellSession` language, from
/// Linguist, and `shell-session`.
const NAMES: &[&str] = &["console", "shellsession", "sh-session", "shell-session"];

/// The class of the prompt marker, after [`CLASS_PREFIX`].
pub const PROMPT: &str = "prompt";

/// The prefix of the classes of terminal styles, after [`CLASS_PREFIX`].
pub const ANSI: &str = "ansi-";

/// The escape character that starts every terminal escape sequence.
const ESC: char = '\x1b';

/// The SGR sequence that resets every style.
pub const RESET: &str = "\x1b[0m";

/// Whether a block's language names a shell session.
pub fn is_session(language: &str) -> bool {
    NAMES.iter().any(|name| name.eq_ignore_ascii_case(language))
}

/// The HTML of the shell session `source`, every byte of its text but the escape sequences in it,
/// escaped, its commands highlighted until `deadline`.
pub fn markup(source: &str, deadline: Deadline<'_>) -> String {
    let bash = illumine::resolve_token("bash");
    let mut html = String::with_capacity(source.len() * 2);
    // The style carries over from line to line, as a terminal's does.
    let mut style = Style::default();
    // The text of the command so far, without its prompt, while it continues onto the next line.
    let mut command: Option<String> = None;
    for line in source.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let end = line.get(body.len()..).unwrap_or_default();
        let runs = style.read(body);
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        if let Some(command) = command.as_mut() {
            // A continued command
            command.push_str(&text);
            command.push_str(end);
        } else if let Some(rest) = text.strip_prefix("$ ") {
            // A new command
            html.push_str(r#"<span class=""#);
            html.push_str(CLASS_PREFIX);
            html.push_str(PROMPT);
            html.push_str(r#"">$</span> "#);
            command = Some(format!("{rest}{end}"));
        } else {
            // Output
            for run in &runs {
                run.write(&mut html);
            }
            escape(&mut html, end);
            continue;
        }
        if !text.ends_with('\\')
            && let Some(command) = command.take()
        {
            html.push_str(&highlighted(
                &command,
                &illumine::highlight(&bash, &command, deadline),
            ));
        }
    }
    // A last command line that ends in `\`
    if let Some(command) = command {
        html.push_str(&highlighted(
            &command,
            &illumine::highlight(&bash, &command, deadline),
        ));
    }
    html
}

/// The SGR sequence that selects the style of the classes of an output span [`markup`] wrote,
/// such as `\x1b[1;31m` for `hl-ansi-bold hl-ansi-red`, or `None` when they name no style.
pub fn sgr(classes: &str) -> Option<String> {
    let color = |name: &str| TERMINAL_COLORS.iter().position(|color| *color == name);
    let codes: Vec<String> = classes
        .split_whitespace()
        .filter_map(|class| class.strip_prefix(CLASS_PREFIX)?.strip_prefix(ANSI))
        .filter_map(|name| {
            let code = match name {
                "bold" => 1,
                "dim" => 2,
                "italic" => 3,
                "underline" => 4,
                _ => match name.strip_prefix("bg-") {
                    Some(background) => background_code(color(background)?),
                    None => foreground_code(color(name)?),
                },
            };
            Some(code.to_string())
        })
        .collect();
    (!codes.is_empty()).then(|| format!("\x1b[{}m", codes.join(";")))
}

/// The SGR code of the text color at `index` in [`TERMINAL_COLORS`]: 30 to 37, then 90 to 97.
fn foreground_code(index: usize) -> usize {
    if index < 8 {
        30 + index
    } else {
        90 + index - 8
    }
}

/// The SGR code of the background color at `index` in [`TERMINAL_COLORS`]: 40 to 47, then 100
/// to 107.
fn background_code(index: usize) -> usize {
    foreground_code(index) + 10
}

/// The text style the SGR escapes select, as far as a page can draw it: the text's weight, slant
/// and underline, and its color and background, each one of the 16 terminal colors, or the
/// default color.
///
/// The 256 colors of `38;5;n` and `48;5;n` select a terminal color for `n` below 16, and the
/// default color otherwise, as truecolor's `38;2;r;g;b` and `48;2;r;g;b` do: such a fixed color
/// would ignore the palette and the reader's light or dark theme.
/// Other attributes, such as reverse video and blinking, are left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Style {
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
    /// The index of the text's color in [`TERMINAL_COLORS`], or `None` for the default color.
    foreground: Option<usize>,
    /// The index of the background's color in [`TERMINAL_COLORS`], or `None` for none.
    background: Option<usize>,
}

/// A stretch of a line's text, without escapes, in one style.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    text: String,
    style: Style,
}

impl Style {
    /// Reads `line`, one line without its line break, into runs of text in their styles, starting
    /// in this style and applying each SGR sequence in it, and leaves this style as the line ends.
    ///
    /// Every escape sequence is taken out of the text, as ECMA-48 delimits it:
    ///
    /// - a control sequence, `ESC [`, through its final byte;
    /// - a control string, such as an OSC 8 hyperlink's `ESC ]`, through its terminator, BEL or
    ///   `ESC \`, or else the end of the line;
    /// - any other escape, through its final byte.
    ///
    /// A sequence that breaks off ends where it breaks off, and the text after it stays.
    fn read(&mut self, line: &str) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        let mut push = |text: &str, style: Style| {
            if text.is_empty() {
                return;
            }
            match runs.last_mut() {
                Some(last) if last.style == style => last.text.push_str(text),
                _ => runs.push(Run {
                    text: text.to_owned(),
                    style,
                }),
            }
        };
        let mut rest = line;
        while let Some((text, sequence)) = rest.split_once(ESC) {
            push(text, *self);
            let length = escape_length(sequence);
            // An SGR sequence: digits and separators between `[` and `m`, without the private
            // markers of sequences such as xterm's `ESC [>4;2m`.
            if let Some(parameters) = sequence
                .get(..length)
                .and_then(|sequence| sequence.strip_prefix('['))
                .and_then(|sequence| sequence.strip_suffix('m'))
                .filter(|parameters| {
                    parameters
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || matches!(byte, b';' | b':'))
                })
            {
                self.apply(parameters);
            }
            rest = sequence.get(length..).unwrap_or_default();
        }
        push(rest, *self);
        runs
    }

    /// Applies the parameters of one SGR sequence, such as `1;31` of `ESC [1;31m`.
    ///
    /// An empty parameter is 0, a reset, and one with `:` subparameters is skipped.
    fn apply(&mut self, parameters: &str) {
        let mut codes = parameters
            .split(';')
            .map(|code| match code {
                "" => Some(0),
                code => code.parse::<usize>().ok(),
            })
            .map(|code| code.unwrap_or(usize::MAX));
        while let Some(code) = codes.next() {
            match code {
                0 => *self = Self::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                4 => self.underline = true,
                22 => (self.bold, self.dim) = (false, false),
                23 => self.italic = false,
                24 => self.underline = false,
                30..=37 => self.foreground = Some(code - 30),
                38 => self.foreground = extended(&mut codes),
                39 => self.foreground = None,
                40..=47 => self.background = Some(code - 40),
                48 => self.background = extended(&mut codes),
                49 => self.background = None,
                90..=97 => self.foreground = Some(code - 90 + 8),
                100..=107 => self.background = Some(code - 100 + 8),
                _ => {}
            }
        }
    }

    /// The classes of this style, such as `hl-ansi-bold` and `hl-ansi-red`.
    fn classes(self) -> Vec<String> {
        let flags = [
            (self.bold, "bold"),
            (self.dim, "dim"),
            (self.italic, "italic"),
            (self.underline, "underline"),
        ];
        let colors = [(self.foreground, ""), (self.background, "bg-")];
        flags
            .into_iter()
            .filter(|&(set, _)| set)
            .map(|(_, name)| format!("{CLASS_PREFIX}{ANSI}{name}"))
            .chain(colors.into_iter().filter_map(|(index, kind)| {
                let name = TERMINAL_COLORS.get(index?)?;
                Some(format!("{CLASS_PREFIX}{ANSI}{kind}{name}"))
            }))
            .collect()
    }
}

impl Run {
    /// Appends this run to `html`, escaped, in a span of its style's classes unless it has none.
    fn write(&self, html: &mut String) {
        let classes = self.style.classes();
        if classes.is_empty() {
            escape(html, &self.text);
            return;
        }
        html.push_str(r#"<span class=""#);
        html.push_str(&classes.join(" "));
        html.push_str(r#"">"#);
        escape(html, &self.text);
        html.push_str("</span>");
    }
}

/// The color the parameters after a 38 or 48 select, taking them from `codes`: `5;n` is the
/// terminal color `n` for `n` below 16, and every other color, `5;n` above it and `2;r;g;b`
/// alike, is the default color.
fn extended(codes: &mut impl Iterator<Item = usize>) -> Option<usize> {
    match codes.next()? {
        5 => codes.next().filter(|&index| index < TERMINAL_COLORS.len()),
        2 => {
            codes.by_ref().take(3).for_each(drop);
            None
        }
        _ => None,
    }
}

/// The length of the escape sequence `sequence` starts with, after its ESC; see [`Style::read`].
fn escape_length(sequence: &str) -> usize {
    let bytes = sequence.as_bytes();
    // The number of bytes from `from` on that fall in `range`.
    let count = |from: usize, range: std::ops::RangeInclusive<u8>| {
        bytes
            .get(from..)
            .unwrap_or_default()
            .iter()
            .take_while(|&&byte| range.contains(&byte))
            .count()
    };
    // Through a final byte in `finals` at `at`, else up to it.
    let through = |at: usize, finals: std::ops::RangeInclusive<u8>| {
        at + usize::from(bytes.get(at).is_some_and(|byte| finals.contains(byte)))
    };
    match bytes.first() {
        // A control sequence: parameter bytes, intermediate bytes and a final byte.
        Some(b'[') => {
            let parameters = 1 + count(1, 0x30..=0x3f);
            through(parameters + count(parameters, 0x20..=0x2f), 0x40..=0x7e)
        }
        // A control string: OSC, DCS, SOS, PM or APC.
        Some(b']' | b'P' | b'X' | b'^' | b'_') => {
            let body = sequence.get(1..).unwrap_or_default();
            match body.find(['\x07', ESC]) {
                Some(end) if body.get(end..).is_some_and(|end| end.starts_with('\x07')) => end + 2,
                Some(end) if body.get(end..).is_some_and(|end| end.starts_with("\x1b\\")) => {
                    end + 3
                }
                // An ESC that is no terminator starts the next sequence.
                Some(end) => end + 1,
                None => sequence.len(),
            }
        }
        // Any other escape: intermediate bytes and a final byte.
        Some(_) => through(count(0, 0x20..=0x2f), 0x30..=0x7e),
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use googletest::prelude::*;
    use indoc::indoc;

    use super::*;

    /// A deadline no test reaches.
    fn far() -> Deadline<'static> {
        Deadline::after(Duration::from_secs(600))
    }

    /// GitHub's names for a shell session select it, in any case, and nothing else does.
    #[gtest]
    fn names_a_session() {
        for name in [
            "console",
            "shellsession",
            "sh-session",
            "shell-session",
            "Console",
        ] {
            expect_that!(is_session(name), eq(true), "{name}");
        }
        for name in ["bash", "sh", "shell", "text", "consoles"] {
            expect_that!(is_session(name), eq(false), "{name}");
        }
    }

    /// A prompt line's marker takes its own class and its command the classes a `bash` block
    /// gives it, while output stays plain, even where it would be Bash.
    #[gtest]
    fn highlights_commands_and_leaves_output_plain() {
        let html = markup(
            indoc! {"
                $ bumpversion show-bump major --dry-run
                old_version=1.4.2
                if then
            "},
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                <span class="hl-prompt">$</span> <span class="hl-function">bumpversion</span> <span class="hl-parameter">show-bump</span> <span class="hl-parameter">major</span> <span class="hl-parameter">--dry-run</span>
                old_version=1.4.2
                if then
            "#})
        );
    }

    /// A command line that ends in `\` continues on the next line, which has no prompt and is
    /// highlighted with it as one command, its words the first line's arguments; the line after
    /// it is output again.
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
                <span class="hl-prompt">$</span> <span class="hl-function">docker</span> <span class="hl-parameter">run</span> \
                  <span class="hl-parameter">--name</span> <span class="hl-string">&quot;web&quot;</span> \
                  <span class="hl-parameter">nginx</span>
                started
            "#})
        );
    }

    /// SGR escapes in output become spans of their classes and leave no escape behind: colors,
    /// bright colors and backgrounds, attributes and their resets, and a style that carries
    /// over a line break.
    #[gtest]
    fn styles_output_by_its_sgr_escapes() {
        let html = markup(
            "\x1b[1;32mok\x1b[0m done \x1b[91;44mbright\x1b[39;49m plain\n\
             \x1b[3;4mslant\x1b[23m under\x1b[24m \x1b[2mdim\x1b[22m\n\
             \x1b[31mred\nstill red\x1b[m\n",
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                <span class="hl-ansi-bold hl-ansi-green">ok</span> done <span class="hl-ansi-bright-red hl-ansi-bg-blue">bright</span> plain
                <span class="hl-ansi-italic hl-ansi-underline">slant</span><span class="hl-ansi-underline"> under</span> <span class="hl-ansi-dim">dim</span>
                <span class="hl-ansi-red">red</span>
                <span class="hl-ansi-red">still red</span>
            "#})
        );
    }

    /// The 256 colors below 16 are the terminal's colors; the rest, and truecolor, are the
    /// default color, and their parameters are not read as attributes of their own.
    #[gtest]
    fn reads_extended_colors() {
        let html = markup(
            "\x1b[38;5;1ma\x1b[38;5;196mb\x1b[1;38;2;255;3;4mc\x1b[48;5;12;4md\x1b[38:5:1me\n",
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                <span class="hl-ansi-red">a</span>b<span class="hl-ansi-bold">c</span><span class="hl-ansi-bold hl-ansi-underline hl-ansi-bg-bright-blue">de</span>
            "#})
        );
    }

    /// Every other escape sequence is taken out, its text kept: cursor and erase sequences,
    /// an OSC 8 hyperlink with either terminator, a private SGR-like sequence, two-byte escapes,
    /// sequences that break off and a lone ESC at the end.
    #[gtest]
    fn strips_every_other_escape() {
        let source = "\x1b[2K\x1b[1Gprogress\x1b[?25h \
            \x1b]8;;https://example.com\x07link\x1b]8;;\x07 \
            \x1b]8;;https://example.com\x1b\\st\x1b]8;;\x1b\\ \
            \x1b[>4;2mkeys\x1b=\x1b(Bcharset \x1b[12é\x1b\n\
            \x1b]0;title never ends\n\
            $ \x1b[1mecho\x1b[0m hi\n";
        let html = markup(source, far());

        expect_that!(html, not(contains_substring("\x1b")));
        expect_that!(
            html,
            eq(indoc! {r#"
                progress link st keyscharset é

                <span class="hl-prompt">$</span> <span class="hl-function">echo</span> <span class="hl-parameter">hi</span>
            "#})
        );
    }

    /// The classes of an output span give back the escape that styles it, and other classes
    /// give none.
    #[gtest]
    fn writes_the_escape_of_a_style_back() {
        expect_that!(
            sgr("hl-ansi-bold hl-ansi-bright-red hl-ansi-bg-black"),
            some(eq("\x1b[1;91;40m"))
        );
        expect_that!(sgr("hl-prompt"), none());
        expect_that!(sgr("hl-ansi-purple"), none());
    }
}
