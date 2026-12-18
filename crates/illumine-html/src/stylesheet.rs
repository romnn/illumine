//! The stylesheet that colors highlighted code in a light and a dark palette, and shell
//! sessions' output in a light and a dark terminal theme.

use std::fmt::Write as _;

use illumine::{Color, Palette, TerminalTheme, Tone};
use indoc::{formatdoc, writedoc};

use crate::{ATTRIBUTE_PREFIX, CLASS_PREFIX};

/// A light and a dark theme of one kind.
#[derive(Debug, Clone, Copy)]
pub struct Pair<T> {
    /// The theme of light mode.
    pub light: T,
    /// The theme of dark mode.
    pub dark: T,
}

/// The stylesheet that colors [`code`](crate::code) in the `code` palettes and
/// [`shell_session`](crate::shell_session)s' output in the `terminal` themes.
///
/// It holds, in order:
///
/// - the themes' sources and the full text of each distinct license, in a `/*!` comment, which
///   minifiers keep;
/// - the code's background, text and faint text, `--code-background`, `--code-text` and
///   `--code-faint`, and the terminal's 16 base colors, `--ansi-0` to `--ansi-15`, as custom
///   properties on `:root`, each a `light-dark()` of the two themes;
/// - one rule per tone but plain, which takes the text color, and one per terminal text
///   attribute.
///
/// The page sets `color-scheme` to pick the mode, and styles its code blocks with the custom
/// properties.
/// The comment names the palettes and terminal themes as an `illumine css` command line, where
/// `default` stands for the light variant in light mode and the dark one in dark mode.
/// Headings and strong markup are bold and emphasized markup italic, as well as colored.
#[must_use]
pub fn stylesheet(code: Pair<&Palette>, terminal: Pair<&TerminalTheme>) -> String {
    let pair = |light: Color, dark: Color| format!("light-dark({light}, {dark})");
    let Pair { light, dark } = code;
    let mut licenses = vec![light.license_text];
    for license in [dark.license_text, TerminalTheme::LICENSE_TEXT] {
        if !licenses.contains(&license) {
            licenses.push(license);
        }
    }
    let licenses: Vec<&str> = licenses.into_iter().map(str::trim_end).collect();
    let licenses = licenses.join("\n\n");
    // A notice copied from a source file may hold `*/`, which would end the comment early.
    let notice = formatdoc! {r#"
        Code colors of {light_title} and {dark_title}, from illumine's palettes, and terminal
           colors of {terminal_light_title} and {terminal_dark_title}, from Ghostty's themes; written by
           `illumine css {light_name} {dark_name} --terminal light="{terminal_light}" --terminal dark="{terminal_dark}"`.
           {light_title}: {light_source} ({light_license}).
           {dark_title}: {dark_source} ({dark_license}).
           {terminal_light_title} and {terminal_dark_title}: {terminal_source} ({terminal_license}).

        {licenses}
    "#,
        light_title = light.title,
        dark_title = dark.title,
        light_name = light.name,
        dark_name = dark.name,
        light_source = light.source,
        light_license = light.license,
        dark_source = dark.source,
        dark_license = dark.license,
        terminal_light_title = terminal.light.title,
        terminal_dark_title = terminal.dark.title,
        terminal_light = terminal.light.name,
        terminal_dark = terminal.dark.name,
        terminal_source = TerminalTheme::SOURCE,
        terminal_license = TerminalTheme::LICENSE,
    }
    .replace("*/", "* /");
    let mut css = formatdoc! {"
        /*! {notice}
        */
        :root {{
          --code-background: {background};
          --code-text: {text};
          --code-faint: {faint};
    ",
        background = pair(light.background, dark.background),
        text = pair(light.text, dark.text),
        faint = pair(light.faint, dark.faint),
    };
    let base_colors = terminal
        .light
        .palette
        .into_iter()
        .zip(terminal.dark.palette);
    css.extend(
        base_colors
            .enumerate()
            .map(|(index, (light, dark))| format!("  --ansi-{index}: {};\n", pair(light, dark))),
    );
    css.push_str("}\n\n");
    // Plain code takes the text color, so it has no rule.
    css.extend(Tone::ALL.into_iter().filter_map(|tone| {
        let color = pair(light.color(tone)?, dark.color(tone)?);
        let treatment = match tone {
            Tone::Heading | Tone::Strong => " font-weight: bold;",
            Tone::Emphasis => " font-style: italic;",
            _ => "",
        };
        Some(format!(
            ".{CLASS_PREFIX}{key} {{ color: {color};{treatment} }}\n",
            key = tone.key(),
        ))
    }));
    let prefix = format!("{CLASS_PREFIX}{ATTRIBUTE_PREFIX}");
    let _ = writedoc! {css, "
        .{prefix}bold {{ font-weight: bold; }}
        .{prefix}dim {{ opacity: 0.7; }}
        .{prefix}italic {{ font-style: italic; }}
        .{prefix}underline {{ text-decoration: underline; }}
    "};
    css
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre::{self, OptionExt as _};
    use googletest::prelude::*;

    use super::*;

    /// The default terminal themes.
    fn terminal() -> Pair<&'static TerminalTheme> {
        Pair {
            light: TerminalTheme::default_light(),
            dark: TerminalTheme::default_dark(),
        }
    }

    /// The stylesheet of the built-in palettes `light` and `dark` and the default terminal
    /// themes.
    fn named(light: &str, dark: &str) -> eyre::Result<String> {
        let code = Pair {
            light: Palette::named(light).ok_or_eyre("the light palette is built in")?,
            dark: Palette::named(dark).ok_or_eyre("the dark palette is built in")?,
        };
        Ok(stylesheet(code, terminal()))
    }

    /// Every tone but plain gets a rule of both palettes' colors, markup keeps its weight and
    /// slant, the code's own colors and the terminal's base colors are custom properties, and
    /// the terminal's text attributes get a rule each.
    #[gtest]
    fn every_tone_has_a_rule() -> eyre::Result<()> {
        let css = named("one-light", "one-dark")?;

        expect_that!(
            css,
            contains_substring("--code-background: light-dark(#fafafa, #282c34);")
        );
        expect_that!(
            css,
            contains_substring(".hl-keyword { color: light-dark(#a626a4, #c678dd); }")
        );
        expect_that!(
            css,
            contains_substring(".hl-parameter { color: light-dark(#e45649,")
        );
        expect_that!(css, contains_substring("font-weight: bold; }"));
        expect_that!(
            css,
            contains_substring(
                ".hl-emphasis { color: light-dark(#a626a4, #c678dd); font-style: italic; }"
            )
        );
        expect_that!(css, not(contains_substring(".hl-plain")));
        // The terminal's base colors pair both terminal themes, from black to bright white.
        expect_that!(
            css,
            contains_substring("  --ansi-0: light-dark(#000000, #7a828e);\n")
        );
        expect_that!(
            css,
            contains_substring(indoc::indoc! {"
                  --ansi-15: light-dark(#d1d1d1, #ffffff);
                }"})
        );
        expect_that!(css.matches("  --ansi-").count(), eq(16));
        expect_that!(
            css,
            contains_substring(".hl-ansi-bold { font-weight: bold; }")
        );
        expect_that!(
            css,
            contains_substring(
                "default (Ayu Light with a deeper red and yellow) and default (GitHub Dark High Contrast): Ghostty's theme collection"
            )
        );
        // The stylesheet carries the palettes' notices, in a comment minifiers keep.
        expect_that!(
            css,
            starts_with("/*! Code colors of One Light and One Dark")
        );
        expect_that!(
            css,
            contains_substring(indoc::indoc! {"
                One Light: Atom's One Light syntax theme, packages/one-light-syntax/styles/colors.less (MIT, Copyright (c) 2016 GitHub Inc.).
                   One Dark: Atom's One Dark syntax theme, as onedark.nvim and Zed ship it (MIT, Copyright (c) 2016 GitHub Inc.).
                   default (Ayu Light with a deeper red and yellow) and default (GitHub Dark High Contrast): Ghostty's theme collection, iTerm2-Color-Schemes at release-20261116-150709-494b809 (MIT, Copyright (c) 2011 to Present Mark Badolato).

                Copyright (c) 2016 GitHub Inc."})
        );
        // Both palettes share Atom's license, whose text appears once, inside the comment.
        let header = css.split_once("*/").map_or("", |(header, _)| header);
        expect_that!(
            header.matches("Copyright (c) 2016 GitHub Inc.").count(),
            eq(3)
        );
        // The palettes' shared license appears once, and the terminal themes' once.
        let catppuccin = named("catppuccin-latte", "catppuccin-mocha")?;
        expect_that!(
            catppuccin.matches("Permission is hereby granted").count(),
            eq(2)
        );
        expect_that!(catppuccin, contains_substring("Mark Badolato"));
        let mixed = named("dayfox", "tokyonight-night")?;
        expect_that!(
            mixed,
            contains_substring("Copyright (c) 2021 James Simpson")
        );
        expect_that!(mixed, contains_substring("Apache License"));
        // One rule per tone but plain, and four for the terminal's text attributes
        expect_that!(css.matches(".hl-").count(), eq(Tone::ALL.len() - 1 + 4));
        Ok(())
    }

    /// A notice copied from a C source file keeps its stylesheet's comment whole: the `*/` in it
    /// cannot end the comment before the rules.
    #[gtest]
    fn a_notice_cannot_end_the_comment() -> eyre::Result<()> {
        let mut light = Palette::named("one-light")
            .ok_or_eyre("the light palette is built in")?
            .clone();
        light.license_text = "/* Copyright (c) 2026 Someone */";
        let dark = Palette::named("one-dark").ok_or_eyre("the dark palette is built in")?;
        let css = stylesheet(
            Pair {
                light: &light,
                dark,
            },
            terminal(),
        );

        let (comment, rules) = css.split_once("*/").unwrap_or_default();
        expect_that!(
            comment,
            contains_substring("Copyright (c) 2026 Someone * /")
        );
        expect_that!(rules, starts_with("\n:root {"));
        Ok(())
    }
}
