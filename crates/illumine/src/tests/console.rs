//! Shell sessions: commands highlighted as Bash, output styled by its SGR escape sequences, and
//! no escape left in the text.

use super::*;

/// The shell session `source` highlighted: its text as it shows, and each line's styled
/// stretches, as that text and their style.
fn session(source: &str) -> (String, Vec<Vec<(String, Style)>>) {
    let highlighted = highlight_in(Languages::standard(), &Syntax::Console, source, far());
    let lines = highlighted
        .text
        .lines()
        .zip(&highlighted.lines)
        .map(|(line, spans)| {
            spans
                .iter()
                .map(|(range, style)| (line[range.clone()].to_owned(), *style))
                .collect()
        })
        .collect();
    (highlighted.text.into_owned(), lines)
}

/// A styled stretch of a line, to compare with [`session`]'s.
fn styled(text: &str, style: impl Into<Style>) -> (String, Style) {
    (text.to_owned(), style.into())
}

/// The terminal style with `foreground` and nothing else.
fn colored(foreground: TerminalColor) -> TerminalStyle {
    TerminalStyle {
        foreground: Some(foreground),
        ..TerminalStyle::default()
    }
}

/// The standard terminal color `name`, as [`TERMINAL_COLORS`] names it.
fn standard(name: &str) -> TerminalColor {
    let index = TERMINAL_COLORS
        .iter()
        .position(|color| *color == name)
        .unwrap();
    TerminalColor::Standard(u8::try_from(index).unwrap())
}

/// The exact color `#rrggbb`.
fn exact(red: u8, green: u8, blue: u8) -> TerminalColor {
    TerminalColor::Exact(Color { red, green, blue })
}

/// A fence's `console` is a shell session.
#[test]
fn console_names_a_session() {
    assert_eq!(resolve_token("console"), Syntax::Console);
    assert_eq!(resolve_token(" console "), Syntax::Console);
}

/// A hand-written session keeps its text: its `$` is punctuation and its command Bash, while
/// output stays plain, even where it would be Bash.
#[test]
fn highlights_commands_and_leaves_output_plain() {
    let source = indoc! {"
        $ bumpversion show-bump major --dry-run
        old_version=1.4.2
        if then
    "};
    let (text, lines) = session(source);

    assert_eq!(text, source);
    assert_eq!(
        lines,
        [
            vec![
                styled("$", Tone::Punctuation),
                styled("bumpversion", Tone::Function),
                styled("show-bump", Tone::Parameter),
                styled("major", Tone::Parameter),
                styled("--dry-run", Tone::Parameter),
            ],
            vec![],
            vec![],
        ]
    );
}

/// A command line that ends in `\` continues on the next line, which has no prompt and is
/// highlighted with it as one command; the line after it is output again.
#[test]
fn continues_a_command_after_a_backslash() {
    let (_, lines) = session(indoc! {r#"
        $ docker run \
          --name "web" \
          nginx
        started
    "#});

    assert_eq!(
        lines,
        [
            vec![
                styled("$", Tone::Punctuation),
                styled("docker", Tone::Function),
                styled("run", Tone::Parameter),
            ],
            vec![
                styled("--name", Tone::Parameter),
                styled(r#""web""#, Tone::String),
            ],
            vec![styled("nginx", Tone::Parameter)],
            vec![],
        ]
    );
}

/// An escape between a command's `\` and its CRLF line break still continues it, and every
/// line break stays a CRLF.
#[test]
fn continues_a_command_across_an_escape_before_its_line_break() {
    let (text, lines) = session("$ ls \\\r\x1b[0m\n  -l\r\nout\r\n");

    assert_eq!(text, "$ ls \\\r\n  -l\r\nout\r\n");
    assert_eq!(
        lines,
        [
            vec![styled("$", Tone::Punctuation), styled("ls", Tone::Function),],
            vec![styled("-l", Tone::Parameter)],
            vec![],
        ]
    );
}

/// The 16 standard colors, as text and background colors, and the attributes take the styles
/// their SGR codes select, until a reset, also across a line break.
#[test]
fn styles_output_by_its_sgr_sequences() {
    let (text, lines) = session(indoc! {"
        \x1b[1;32mok\x1b[0m done \x1b[91;44mbright\x1b[39;49m plain
        \x1b[3;4mslant\x1b[23m under\x1b[24m \x1b[2mdim\x1b[22m
        \x1b[31mred
        still red\x1b[m
    "});

    assert_eq!(
        text,
        indoc! {"
            ok done bright plain
            slant under dim
            red
            still red
        "}
    );
    let red = colored(standard("red"));
    assert_eq!(
        lines,
        [
            vec![
                styled(
                    "ok",
                    TerminalStyle {
                        bold: true,
                        ..colored(standard("green"))
                    }
                ),
                styled(
                    "bright",
                    TerminalStyle {
                        background: Some(standard("blue")),
                        ..colored(standard("bright-red"))
                    }
                ),
            ],
            vec![
                styled(
                    "slant",
                    TerminalStyle {
                        italic: true,
                        underline: true,
                        ..TerminalStyle::default()
                    }
                ),
                styled(
                    " under",
                    TerminalStyle {
                        underline: true,
                        ..TerminalStyle::default()
                    }
                ),
                styled(
                    "dim",
                    TerminalStyle {
                        dim: true,
                        ..TerminalStyle::default()
                    }
                ),
            ],
            vec![styled("red", red)],
            vec![styled("still red", red)],
        ]
    );
}

/// A 256-color below 16 is a standard color, and above it the exact color of xterm's palette;
/// a truecolor is exact; both forms, `38;5;n` and `38:5:n`, read alike, and a color's own
/// parameters are not read as attributes.
#[test]
fn keeps_extended_colors_exact() {
    let (text, lines) = session(
        "\x1b[38;5;1ma\x1b[38;5;196mb\x1b[38;5;244mc\x1b[38;2;255;3;4md\
         \x1b[38:5:21me\x1b[38:2::1:2:3mf\x1b[0;48;5;22mg\n",
    );

    assert_eq!(text, "abcdefg\n");
    assert_eq!(
        lines,
        [vec![
            styled("a", colored(standard("red"))),
            styled("b", colored(exact(0xff, 0, 0))),
            styled("c", colored(exact(0x80, 0x80, 0x80))),
            styled("d", colored(exact(255, 3, 4))),
            styled("e", colored(exact(0, 0, 0xff))),
            styled("f", colored(exact(1, 2, 3))),
            styled(
                "g",
                TerminalStyle {
                    background: Some(exact(0, 0x5f, 0)),
                    ..TerminalStyle::default()
                }
            ),
        ]]
    );
}

/// Every other escape sequence is taken out and its text kept: cursor and erase sequences,
/// an OSC 8 hyperlink with either terminator, a private SGR-like sequence, two-byte escapes,
/// a device control string over several lines, a prompt behind an escape, and a lone ESC at
/// the end.
#[test]
fn takes_out_every_other_escape() {
    let (text, lines) = session(indoc! {"
        \x1b[2K\x1b[1Gprogress\x1b[?25h
        \x1b]8;;https://example.com\x07link\x1b]8;;\x07
        \x1b]8;;https://example.com\x1b\\st\x1b]8;;\x1b\\
        \x1b[>4;2mkeys\x1b=\x1b(Bcharset\x07\x08
        before\x1bP0pS(E)\r
        P[100,100]\x1b\\after
        \x1b[0m$ echo hi
        \x1b"});

    assert_eq!(
        text,
        indoc! {"
            progress
            link
            st
            keyscharset
            beforeafter
            $ echo hi
        "}
    );
    assert_eq!(
        lines,
        [
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            vec![
                styled("$", Tone::Punctuation),
                styled("echo", Tone::Function),
                styled("hi", Tone::Parameter),
            ],
        ]
    );
}

/// No escape sequence leaves an ESC or another control character behind, whatever byte
/// follows its start, so none reaches a page.
#[test]
fn leaves_no_control_character() {
    for start in ["\x1b", "\x1b[", "\x1b[1;", "\x1b]", "\x1bP", "\x1b[38;5;"] {
        for byte in 0..=0x7f_u8 {
            let source = format!("a{start}{}b\x1b[31mc\n", char::from(byte));
            let (text, _) = session(&source);
            assert!(
                !text
                    .chars()
                    .any(|letter| letter.is_control() && !matches!(letter, '\t' | '\n' | '\r')),
                "{source:?} leaves {text:?}"
            );
        }
    }
}
