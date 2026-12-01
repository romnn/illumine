//! The `console` language: a shell session, its commands after a `$ ` prompt and the output they
//! print, styled by the SGR escape sequences a captured terminal leaves in it.
//!
//! The text is first read as a terminal reads it, with `anstyle-parse`: every escape sequence,
//! and every control character but tabs and line breaks, is taken out, and the SGR sequences
//! style the text after them.
//! The commands are then found in the lines of that text, so a prompt or a continuation hidden
//! behind an escape still counts, and highlighted as Bash in place of the styles of their text.

use anstyle_parse::{DefaultCharAccumulator, Params, ParamsIter, Parser, Perform};

use super::languages::Languages;
use super::{Color, Deadline, Run, Runs, Tone, tree, tree_language};

/// The name a document gives a shell session, as GitHub's Linguist and Pygments name it.
pub(super) const NAME: &str = "console";

/// The style SGR escape sequences give a terminal's text, as far as a page can draw it.
///
/// Reverse video, blinking and the terminal's other attributes are left out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct TerminalStyle {
    /// The text's color, or `None` for the default text color.
    pub foreground: Option<TerminalColor>,
    /// The background's color, or `None` for none.
    pub background: Option<TerminalColor>,
    /// Bold text, SGR 1.
    pub bold: bool,
    /// Dim text, SGR 2.
    pub dim: bool,
    /// Italic text, SGR 3.
    pub italic: bool,
    /// Underlined text, SGR 4.
    pub underline: bool,
}

/// A color of a terminal's text or background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TerminalColor {
    /// One of the 16 standard colors, by its index in [`crate::TERMINAL_COLORS`], below 16.
    ///
    /// A palette gives it, so it follows the reader's light or dark theme as a terminal's theme
    /// does.
    Standard(u8),
    /// A color the output chose exactly, with a 256-color index past the standard ones or as
    /// truecolor, which is the same in every theme.
    Exact(Color),
}

/// A shell session as it shows: its text without escapes, and its runs in bytes of that text.
pub(super) struct Session {
    pub(super) text: String,
    pub(super) runs: Vec<Run>,
}

/// Highlights the shell session `source` until `deadline`: its output in the styles of its SGR
/// sequences, and its commands as Bash.
pub(super) fn highlight(languages: &Languages, source: &str, deadline: Deadline<'_>) -> Session {
    let mut parser = Parser::<DefaultCharAccumulator>::default();
    let mut screen = Screen::default();
    for byte in source.bytes() {
        parser.advance(&mut screen, byte);
    }
    let Screen { text, runs, .. } = screen;

    let bash = tree_language(languages, "bash").map(|(_, language)| language);
    // Each command's whole range, its prompt included, and its own runs, which replace the
    // output styles over that range.
    let mut commands = Vec::new();
    let mut command_runs = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let mut line = line_at(&text, at);
        if text
            .get(at..line.end)
            .is_some_and(|line| line.starts_with("$ "))
        {
            // A command, continued through each line after one that ends in `\`
            let start = at + "$ ".len();
            while text
                .get(..line.end)
                .is_some_and(|text| text.ends_with('\\'))
                && line.next < text.len()
            {
                line = line_at(&text, line.next);
            }
            commands.push(at..line.end);
            command_runs.push(Run {
                range: at..at + 1,
                style: Tone::Punctuation.into(),
            });
            let command = text.get(start..line.end).unwrap_or_default();
            let bash_runs =
                bash.map_or_default(|bash| tree::highlight(languages, bash, command, deadline));
            command_runs.extend(bash_runs.into_iter().map(|run| Run {
                range: start + run.range.start..start + run.range.end,
                style: run.style,
            }));
        }
        at = line.next;
    }
    Session {
        runs: tree::overlay(runs.into_vec(), commands, command_runs),
        text,
    }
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

/// What a terminal shows of a text: the text it draws, in the styles it draws it in.
#[derive(Default)]
struct Screen {
    text: String,
    /// The style the next character takes.
    style: TerminalStyle,
    runs: Runs,
}

impl Screen {
    /// Draws `letter` in the current style.
    fn draw(&mut self, letter: char) {
        let start = self.text.len();
        self.text.push(letter);
        self.runs.push(start..self.text.len(), self.style);
    }
}

/// The parser's actions on the screen: characters are drawn, and SGR sequences style what
/// follows them; every other escape sequence and control character leaves nothing behind.
impl Perform for Screen {
    fn print(&mut self, letter: char) {
        self.draw(letter);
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
                30..=37 => self.foreground = standard(code - 30),
                38 => self.foreground = extended(subparameters, &mut params),
                39 => self.foreground = None,
                40..=47 => self.background = standard(code - 40),
                48 => self.background = extended(subparameters, &mut params),
                49 => self.background = None,
                90..=97 => self.foreground = standard(code - 90 + 8),
                100..=107 => self.background = standard(code - 100 + 8),
                _ => {}
            }
        }
    }
}

/// The standard color at `index`, below 16.
fn standard(index: u16) -> Option<TerminalColor> {
    u8::try_from(index).ok().map(TerminalColor::Standard)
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

/// The 256-color at `index`: a standard color below 16, and above it xterm's 6×6×6 color cube
/// from 16 to 231, then 24 grays.
fn indexed(index: u16) -> Option<TerminalColor> {
    let index = u8::try_from(index).ok()?;
    if index < 16 {
        return Some(TerminalColor::Standard(index));
    }
    let color = if index >= 232 {
        let level = 8 + 10 * (index - 232);
        Color {
            red: level,
            green: level,
            blue: level,
        }
    } else {
        let cube = index - 16;
        let level = |step: u8| if step == 0 { 0 } else { 55 + 40 * step };
        Color {
            red: level(cube / 36),
            green: level(cube / 6 % 6),
            blue: level(cube % 6),
        }
    };
    Some(TerminalColor::Exact(color))
}

/// The truecolor of these channels, each below 256.
fn exact(red: u16, green: u16, blue: u16) -> Option<TerminalColor> {
    Some(TerminalColor::Exact(Color {
        red: u8::try_from(red).ok()?,
        green: u8::try_from(green).ok()?,
        blue: u8::try_from(blue).ok()?,
    }))
}
