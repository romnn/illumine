//! Shell sessions: the `console` language, whose blocks show commands after a `$ ` prompt and the
//! output they print, colored by the ANSI escapes a captured terminal leaves in it.
//!
//! A line whose text starts with `$ ` is a command, and so is every line after a command line that
//! ends in `\`.
//! A command is highlighted as a `bash` block is, after its prompt marker in a class of its own,
//! `hl-prompt`.
//! Every other line is output: its text, styled by the SGR escapes in it as a terminal styles it,
//! in `hl-ansi-*` classes (see [`Style`]).
//! Every escape sequence is taken out of the text first, so none reaches the page, and the lines,
//! prompts and continuations are those of the text a terminal shows.

use std::ops::RangeInclusive;

use illumine::{Deadline, TERMINAL_COLORS};

use crate::page::{CLASS_PREFIX, escape, markup as highlighted};

/// The names a block gives a shell session: GitHub's for its `ShellSession` language, from
/// Linguist, and Chroma's for its Bash Session lexer, the one-word spellings of `bash session`.
const NAMES: &[&str] = &[
    "console",
    "shellsession",
    "sh-session",
    "shell-session",
    "bash-session",
];

/// The class of the prompt marker, after [`CLASS_PREFIX`].
pub const PROMPT: &str = "prompt";

/// The prefix of the classes of terminal styles, after [`CLASS_PREFIX`].
pub const ANSI: &str = "ansi-";

/// The escape character that starts every terminal escape sequence.
const ESC: char = '\x1b';

/// Whether a block's language names a shell session.
pub fn is_session(language: &str) -> bool {
    NAMES.iter().any(|name| name.eq_ignore_ascii_case(language))
}

/// The HTML of the shell session `source`, every byte of its text but the escape sequences in it,
/// escaped, its commands highlighted until `deadline`.
pub fn markup(source: &str, deadline: Deadline<'_>) -> String {
    let bash = illumine::resolve_token("bash");
    let command_html =
        |command: &str| highlighted(command, &illumine::highlight(&bash, command, deadline));
    let mut html = String::with_capacity(source.len() * 2);
    // The text of the command so far, without its prompt, while it continues onto the next line.
    let mut command: Option<String> = None;
    for line in lines(read(source)) {
        let text: String = line.runs.iter().map(|run| run.text.as_str()).collect();
        if let Some(command) = command.as_mut() {
            // A continued command
            command.push_str(&text);
            command.push_str(line.end);
        } else if let Some(rest) = text.strip_prefix("$ ") {
            // A new command
            html.push_str(r#"<span class=""#);
            html.push_str(CLASS_PREFIX);
            html.push_str(PROMPT);
            html.push_str(r#"">$</span> "#);
            command = Some(format!("{rest}{end}", end = line.end));
        } else {
            // Output
            for run in &line.runs {
                run.write(&mut html);
            }
            html.push_str(line.end);
            continue;
        }
        if !text.ends_with('\\')
            && let Some(command) = command.take()
        {
            html.push_str(&command_html(&command));
        }
    }
    // A last command line that ends in `\`
    if let Some(command) = command {
        html.push_str(&command_html(&command));
    }
    html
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

/// A stretch of text, without escapes, in one style.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    text: String,
    style: Style,
}

/// One line of a session's text, in runs, and its line break, if any.
struct Line {
    runs: Vec<Run>,
    end: &'static str,
}

/// Reads `source` into runs of text in their styles, applying each SGR sequence in it to the style
/// of the text after it, from the default style on.
///
/// Every escape sequence is taken out of the text:
///
/// - a control sequence, `ESC [`, through its parameters and its final byte;
/// - a control string, OSC `ESC ]`, such as a hyperlink's, or DCS, SOS, PM or APC, through its
///   terminator `ESC \`, or BEL for an OSC, on any line; one cut short by another ESC, or by none,
///   ends there or at the end of its line, whichever comes first;
/// - any other escape, through its final byte.
///
/// A sequence broken off by a byte it cannot hold ends there, and that byte is text again.
fn read(source: &str) -> Vec<Run> {
    let mut style = Style::default();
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
    let mut rest = source;
    while let Some((text, sequence)) = rest.split_once(ESC) {
        push(text, style);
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
            style.apply(parameters);
        }
        rest = sequence.get(length..).unwrap_or_default();
    }
    push(rest, style);
    runs
}

/// The length of the escape sequence `sequence` starts with, after its ESC; see [`read`].
fn escape_length(sequence: &str) -> usize {
    let bytes = sequence.as_bytes();
    let holds = |at: usize, range: RangeInclusive<u8>| {
        bytes.get(at).is_some_and(|byte| range.contains(byte))
    };
    match bytes.first() {
        Some(b'[') => {
            // Parameter bytes, intermediate bytes, then a final byte
            let mut at = 1;
            while holds(at, 0x30..=0x3f) {
                at += 1;
            }
            while holds(at, 0x20..=0x2f) {
                at += 1;
            }
            if holds(at, 0x40..=0x7e) {
                at += 1;
            }
            at
        }
        Some(&kind @ (b']' | b'P' | b'X' | b'^' | b'_')) => {
            let body = sequence.get(1..).unwrap_or_default();
            let ends: &[char] = if kind == b']' { &['\x07', ESC] } else { &[ESC] };
            let line_end = body.find('\n').unwrap_or(body.len());
            let length = match body.find(ends) {
                // The terminator `ESC \`, on any line
                Some(end) if body.get(end..).is_some_and(|end| end.starts_with("\x1b\\")) => {
                    end + 2
                }
                // An OSC's BEL, on any line
                Some(end) if body.get(end..).is_some_and(|end| end.starts_with('\x07')) => end + 1,
                // An ESC that cancels the string and starts the next sequence, within the line
                Some(end) => end.min(line_end),
                // No end: through the end of the line
                None => line_end,
            };
            1 + length
        }
        Some(_) => {
            // Intermediate bytes, then a final byte
            let mut at = 0;
            while holds(at, 0x20..=0x2f) {
                at += 1;
            }
            if holds(at, 0x30..=0x7e) {
                at += 1;
            }
            at
        }
        None => 0,
    }
}

/// Cuts `runs` into lines at their line breaks, `\n` or `\r\n`, which leave the runs.
fn lines(runs: Vec<Run>) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut line = Vec::new();
    for Run { text, style } in runs {
        for piece in text.split_inclusive('\n') {
            let Some(piece) = piece.strip_suffix('\n') else {
                line.push(Run {
                    text: piece.to_owned(),
                    style,
                });
                continue;
            };
            line.push(Run {
                text: piece.to_owned(),
                style,
            });
            lines.push(end_line(std::mem::take(&mut line), "\n"));
        }
    }
    if !line.is_empty() {
        lines.push(end_line(line, ""));
    }
    lines
}

/// The line of `runs` that ends in `end`, a `\r` at the end of its text joining the line break.
fn end_line(mut runs: Vec<Run>, end: &'static str) -> Line {
    runs.retain(|run| !run.text.is_empty());
    let carriage_return = end == "\n"
        && runs.last_mut().is_some_and(|last| {
            let ends = last.text.ends_with('\r');
            if ends {
                last.text.pop();
            }
            ends
        });
    runs.retain(|run| !run.text.is_empty());
    Line {
        runs,
        end: if carriage_return { "\r\n" } else { end },
    }
}

impl Style {
    /// Applies the parameters of one SGR sequence, such as `1;31` of `ESC [1;31m`.
    ///
    /// An empty parameter is 0, a reset.
    /// A color takes its own parameters after it, `38;5;n`, or as subparameters, `38:5:n`.
    fn apply(&mut self, parameters: &str) {
        let mut parameters = parameters.split(';');
        while let Some(parameter) = parameters.next() {
            let mut parts = parameter.split(':').map(number);
            let code = parts.next().unwrap_or(0);
            let subparameters = parameter.contains(':');
            let mut color = |parts: &mut dyn Iterator<Item = usize>| {
                if subparameters {
                    extended(parts)
                } else {
                    extended(&mut parameters.by_ref().map(number))
                }
            };
            match code {
                0 => *self = Self::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                // `4:0` is no underline, and `4:n` an underline of style `n`
                4 => self.underline = parts.next() != Some(0),
                22 => (self.bold, self.dim) = (false, false),
                23 => self.italic = false,
                24 => self.underline = false,
                30..=37 => self.foreground = Some(code - 30),
                38 => self.foreground = color(&mut parts),
                39 => self.foreground = None,
                40..=47 => self.background = Some(code - 40),
                48 => self.background = color(&mut parts),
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

/// An SGR parameter's number: 0 when it is empty, and one no code has when it is out of range.
fn number(parameter: &str) -> usize {
    match parameter {
        "" => 0,
        parameter => parameter.parse().unwrap_or(usize::MAX),
    }
}

/// The color the parameters after a 38 or 48 select, taking them from `parameters`: `5;n` is the
/// terminal color `n` for `n` below 16, and every other color, `5;n` above it and `2;r;g;b`
/// alike, is the default color.
fn extended(parameters: &mut dyn Iterator<Item = usize>) -> Option<usize> {
    match parameters.next()? {
        5 => parameters
            .next()
            .filter(|&index| index < TERMINAL_COLORS.len()),
        2 => {
            parameters.take(3).for_each(drop);
            None
        }
        _ => None,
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
    /// default color, and their parameters are not read as attributes of their own; the colon
    /// form `38:5:n` reads as `38;5;n`.
    #[gtest]
    fn reads_extended_colors() {
        let html = markup(
            "\x1b[38;5;1ma\x1b[38;5;196mb\x1b[1;38;2;255;3;4mc\x1b[48;5;12;4md\x1b[38:5:1me\n",
            far(),
        );

        expect_that!(
            html,
            eq(indoc! {r#"
                <span class="hl-ansi-red">a</span>b<span class="hl-ansi-bold">c</span><span class="hl-ansi-bold hl-ansi-underline hl-ansi-bg-bright-blue">d</span><span class="hl-ansi-bold hl-ansi-underline hl-ansi-red hl-ansi-bg-bright-blue">e</span>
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

    /// A control string ends at its terminator, on a later line too, so a multiline DCS leaves
    /// none of its payload, while BEL ends only an OSC.
    #[gtest]
    fn strips_a_control_string_over_lines() {
        let html = markup(
            "before\x1bP0pS(E)\r\nP[100,100]V[200,200]\x1b\\after\n\x1bPq\x07still\x1b\\done\n",
            far(),
        );

        expect_that!(html, eq("beforeafter\ndone\n"));
    }

    /// An escape between a command's `\\` and its CRLF line break still continues it.
    #[gtest]
    fn continues_a_command_across_an_escape_before_its_line_break() {
        let html = markup("$ ls \\\r\x1b[0m\n  -l\r\nout\r\n", far());

        // Every line break stays a CRLF.
        let expected = indoc! {r#"
            <span class="hl-prompt">$</span> <span class="hl-function">ls</span> \
              <span class="hl-parameter">-l</span>
            out
        "#};
        expect_that!(html, eq(&expected.replace('\n', "\r\n")));
    }
}
