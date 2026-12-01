//! The stylesheet that colors highlighted pages in a light and a dark palette.

use illumine::{Color, Palette, TERMINAL_COLORS, Tone};
use indoc::formatdoc;

use crate::console::{ANSI, PROMPT};
use crate::page::CLASS_PREFIX;

/// The stylesheet for `light` and `dark`: both palettes' sources and the full text of each
/// distinct license, in a `/*!` comment, which minifiers such as Hugo's keep, the code's
/// background, text and faint text as custom properties, each a `light-dark()` of the two
/// palettes, then one rule per tone but plain.
///
/// Headings and strong markup are bold and emphasized markup italic, as well as colored, as
/// code-review draws them.
///
/// A shell session's prompt marker takes the faint text color, and its output's terminal styles
/// take a rule each: the 16 terminal colors of both palettes, as text and as background colors,
/// then bold, dim, italic and underlined text.
#[must_use]
pub fn stylesheet(light: &Palette, dark: &Palette) -> String {
    let pair = |light: Color, dark: Color| format!("light-dark({light}, {dark})");
    let mut licenses = vec![light.license_text];
    if dark.license_text != light.license_text {
        licenses.push(dark.license_text);
    }
    let licenses: Vec<&str> = licenses.into_iter().map(str::trim_end).collect();
    let licenses = licenses.join("\n\n");
    let mut css = formatdoc! {"
        /*! Code colors of {light_title} and {dark_title}, from illumine's palettes; written by
           `illumine css {light_name} {dark_name}`.
           {light_title}: {light_source} ({light_license}).
           {dark_title}: {dark_source} ({dark_license}).

        {licenses}

        */
        :root {{
          --code-background: {background};
          --code-text: {text};
          --code-faint: {faint};
        }}
    ",
        light_title = light.title,
        dark_title = dark.title,
        light_name = light.name,
        dark_name = dark.name,
        light_source = light.source,
        light_license = light.license,
        dark_source = dark.source,
        dark_license = dark.license,
        background = pair(light.background, dark.background),
        text = pair(light.text, dark.text),
        faint = pair(light.faint, dark.faint),
    };
    css.push('\n');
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
    for ((name, light_color), dark_color) in TERMINAL_COLORS
        .into_iter()
        .zip(light.terminal)
        .zip(dark.terminal)
    {
        let color = pair(light_color, dark_color);
        css.push_str(&formatdoc! {"
            .{CLASS_PREFIX}{ANSI}{name} {{ color: {color}; }}
            .{CLASS_PREFIX}{ANSI}bg-{name} {{ background-color: {color}; }}
        "});
    }
    css.push_str(&formatdoc! {"
        .{CLASS_PREFIX}{PROMPT} {{ color: var(--code-faint); }}
        .{CLASS_PREFIX}{ANSI}bold {{ font-weight: bold; }}
        .{CLASS_PREFIX}{ANSI}dim {{ opacity: 0.7; }}
        .{CLASS_PREFIX}{ANSI}italic {{ font-style: italic; }}
        .{CLASS_PREFIX}{ANSI}underline {{ text-decoration: underline; }}
    "});
    css
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre::{self, OptionExt as _};
    use googletest::prelude::*;

    use super::*;

    /// Every tone but plain gets a rule of both palettes' colors, markup keeps its weight and
    /// slant, and the code's own colors are custom properties.
    #[gtest]
    fn every_tone_has_a_rule() -> eyre::Result<()> {
        let light = Palette::named("one-light").ok_or_eyre("one-light is built in")?;
        let dark = Palette::named("one-dark").ok_or_eyre("one-dark is built in")?;
        let css = stylesheet(light, dark);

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
        expect_that!(
            css,
            contains_substring(
                ".hl-heading { color: light-dark(#e45649, #e06c75); font-weight: bold; }"
            )
        );
        // Terminal colors color text and backgrounds, in both palettes' terminal colors.
        expect_that!(
            css,
            contains_substring(".hl-ansi-red { color: light-dark(#e45649, #e86671); }")
        );
        expect_that!(
            css,
            contains_substring(
                ".hl-ansi-bg-bright-blue { background-color: light-dark(#4078f2, #61afef); }"
            )
        );
        expect_that!(
            css,
            contains_substring(".hl-ansi-bold { font-weight: bold; }")
        );
        expect_that!(
            css,
            contains_substring(".hl-prompt { color: var(--code-faint); }")
        );
        expect_that!(
            css,
            contains_substring(
                ".hl-emphasis { color: light-dark(#a626a4, #c678dd); font-style: italic; }"
            )
        );
        expect_that!(css, not(contains_substring(".hl-plain")));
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

                Copyright (c) 2016 GitHub Inc."})
        );
        // Both palettes share Atom's license, whose text appears once, inside the comment.
        let header = css.split_once("*/").map_or("", |(header, _)| header);
        expect_that!(
            header.matches("Copyright (c) 2016 GitHub Inc.").count(),
            eq(3)
        );
        let catppuccin = stylesheet(
            Palette::named("catppuccin-latte").ok_or_eyre("latte is built in")?,
            Palette::named("catppuccin-mocha").ok_or_eyre("mocha is built in")?,
        );
        expect_that!(
            catppuccin.matches("Permission is hereby granted").count(),
            eq(1)
        );
        let mixed = stylesheet(
            Palette::named("dayfox").ok_or_eyre("dayfox is built in")?,
            Palette::named("tokyonight-night").ok_or_eyre("tokyonight is built in")?,
        );
        expect_that!(
            mixed,
            contains_substring("Copyright (c) 2021 James Simpson")
        );
        expect_that!(mixed, contains_substring("Apache License"));
        // One rule per tone but plain, the prompt's, two per terminal color and four for the
        // terminal's text attributes.
        expect_that!(
            css.matches(".hl-").count(),
            eq(Tone::ALL.len() - 1 + 1 + 2 * TERMINAL_COLORS.len() + 4)
        );
        Ok(())
    }
}
