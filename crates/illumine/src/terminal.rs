//! The built-in terminal themes: Ghostty's collection, the colors a terminal draws text in, read
//! from `terminal-themes.txt`.

use std::sync::LazyLock;

use crate::Color;
use crate::palette::parse_color;

/// Ghostty's theme collection, one theme per line after its header (see the file).
const TABLE: &str = include_str!("../terminal-themes.txt");

/// The themes, parsed once; a test holds that every line parses.
static THEMES: LazyLock<Vec<TerminalTheme>> =
    LazyLock::new(|| TABLE.lines().filter_map(parse).collect());

/// The colors of one terminal theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalTheme {
    /// The name Ghostty gives it, such as `GitHub Dark High Contrast`.
    pub name: &'static str,
    /// The default text color.
    pub foreground: Color,
    /// The background color.
    pub background: Color,
    /// The 16 base colors: 0 to 7, which SGR 30 to 37 select, and their bright variants 8 to 15,
    /// which SGR 90 to 97 select.
    pub palette: [Color; 16],
}

impl TerminalTheme {
    /// Where the themes come from.
    pub const SOURCE: &str = "Ghostty's theme collection, iTerm2-Color-Schemes at \
                              release-20261116-150709-494b809";

    /// The themes' license, by its SPDX name and copyright.
    pub const LICENSE: &str = "MIT, Copyright (c) 2011 to Present Mark Badolato";

    /// The full text of the themes' license.
    pub const LICENSE_TEXT: &str = include_str!("../licenses/terminal-themes.txt");

    /// Every built-in theme.
    #[must_use]
    pub fn all() -> &'static [Self] {
        &THEMES
    }

    /// The built-in theme called `name`, exactly as Ghostty names it.
    #[must_use]
    pub fn named(name: &str) -> Option<&'static Self> {
        THEMES.iter().find(|theme| theme.name == name)
    }
}

/// Parses one line of the table: a name, a tab, then 18 `#rrggbb` colors, the foreground, the
/// background and the 16 base colors; `None` for a comment.
fn parse(line: &'static str) -> Option<TerminalTheme> {
    if line.starts_with('#') {
        return None;
    }
    let (name, colors) = line.split_once('\t')?;
    let colors: Vec<Color> = colors.split(' ').map(parse_color).collect::<Option<_>>()?;
    let [foreground, background, palette @ ..] = colors.as_slice() else {
        return None;
    };
    Some(TerminalTheme {
        name,
        foreground: *foreground,
        background: *background,
        palette: palette.try_into().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre::{self, OptionExt as _};
    use googletest::prelude::*;

    use super::*;

    /// Every line of the table but its header parses, and the names are distinct.
    #[gtest]
    fn every_theme_parses() {
        let lines = TABLE.lines().filter(|line| !line.starts_with('#')).count();
        expect_that!(TerminalTheme::all().len(), eq(lines));
        expect_that!(lines, eq(914));
        let mut names: Vec<&str> = TerminalTheme::all()
            .iter()
            .map(|theme| theme.name)
            .collect();
        names.sort_unstable();
        names.dedup();
        expect_that!(names.len(), eq(lines));
    }

    /// A theme's colors keep the order of the table: foreground, background, then the palette
    /// from black to bright white.
    #[gtest]
    fn colors_keep_their_order() -> eyre::Result<()> {
        let theme = TerminalTheme::named("GitHub Dark High Contrast")
            .ok_or_eyre("GitHub Dark High Contrast is built in")?;
        expect_that!(theme.foreground.to_string(), eq("#f0f3f6"));
        expect_that!(theme.background.to_string(), eq("#0a0c10"));
        expect_that!(
            theme.palette.map(|color| color.to_string()),
            elements_are![
                eq("#7a828e"),
                eq("#ff9492"),
                eq("#26cd4d"),
                eq("#f0b72f"),
                eq("#71b7ff"),
                eq("#cb9eff"),
                eq("#39c5cf"),
                eq("#d9dee3"),
                eq("#9ea7b3"),
                eq("#ffb1af"),
                eq("#4ae168"),
                eq("#f7c843"),
                eq("#91cbff"),
                eq("#dbb7ff"),
                eq("#56d4dd"),
                eq("#ffffff"),
            ]
        );
        expect_that!(TerminalTheme::named("github dark high contrast"), none());
        Ok(())
    }
}
