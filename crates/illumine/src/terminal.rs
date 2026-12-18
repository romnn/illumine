//! The built-in terminal themes, the colors a terminal draws text in: Ghostty's collection, read
//! from `terminal-themes.txt`, and illumine's own `default`.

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
    /// The name Ghostty gives it, such as `GitHub Dark High Contrast`, or [`Self::DEFAULT`].
    pub name: &'static str,
    /// How a stylesheet's notice names it: the name, and for `default` also what it is.
    pub title: &'static str,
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

    /// The name of illumine's own theme, which has a light and a dark variant. No theme in
    /// Ghostty's collection has it, in any case.
    pub const DEFAULT: &str = "default";

    /// The built-in theme of Ghostty's collection called `name`, exactly as Ghostty names it.
    #[must_use]
    pub fn named(name: &str) -> Option<&'static Self> {
        THEMES.iter().find(|theme| theme.name == name)
    }

    /// The light variant of `default`: Ghostty's Ayu Light, whose soft colors suit a light code
    /// background, with a deeper red and yellow so errors and warnings stand out.
    #[must_use]
    pub fn default_light() -> &'static Self {
        &DEFAULT_LIGHT
    }

    /// The dark variant of `default`: Ghostty's GitHub Dark High Contrast.
    #[must_use]
    pub fn default_dark() -> &'static Self {
        &DEFAULT_DARK
    }
}

/// Ayu Light with red and bright red `#d12f1b`, Xcode Light's red, yellow `#cb9000`, Alabaster's,
/// and bright yellow `#e99816`, between Alabaster's yellow and Ayu Light's bright yellow.
static DEFAULT_LIGHT: TerminalTheme = TerminalTheme {
    name: TerminalTheme::DEFAULT,
    title: "default (Ayu Light with a deeper red and yellow)",
    palette: [
        rgb(0x00, 0x00, 0x00),
        rgb(0xd1, 0x2f, 0x1b),
        rgb(0x6c, 0xbf, 0x43),
        rgb(0xcb, 0x90, 0x00),
        rgb(0x31, 0x99, 0xe1),
        rgb(0x9e, 0x75, 0xc7),
        rgb(0x46, 0xba, 0x94),
        rgb(0xba, 0xba, 0xba),
        rgb(0x68, 0x68, 0x68),
        rgb(0xd1, 0x2f, 0x1b),
        rgb(0x86, 0xb3, 0x00),
        rgb(0xe9, 0x98, 0x16),
        rgb(0x39, 0x9e, 0xe6),
        rgb(0xa3, 0x7a, 0xcc),
        rgb(0x4c, 0xbf, 0x99),
        rgb(0xd1, 0xd1, 0xd1),
    ],
};

/// GitHub Dark High Contrast's colors.
static DEFAULT_DARK: TerminalTheme = TerminalTheme {
    name: TerminalTheme::DEFAULT,
    title: "default (GitHub Dark High Contrast)",
    palette: [
        rgb(0x7a, 0x82, 0x8e),
        rgb(0xff, 0x94, 0x92),
        rgb(0x26, 0xcd, 0x4d),
        rgb(0xf0, 0xb7, 0x2f),
        rgb(0x71, 0xb7, 0xff),
        rgb(0xcb, 0x9e, 0xff),
        rgb(0x39, 0xc5, 0xcf),
        rgb(0xd9, 0xde, 0xe3),
        rgb(0x9e, 0xa7, 0xb3),
        rgb(0xff, 0xb1, 0xaf),
        rgb(0x4a, 0xe1, 0x68),
        rgb(0xf7, 0xc8, 0x43),
        rgb(0x91, 0xcb, 0xff),
        rgb(0xdb, 0xb7, 0xff),
        rgb(0x56, 0xd4, 0xdd),
        rgb(0xff, 0xff, 0xff),
    ],
};

/// The color of these channels.
const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    Color { red, green, blue }
}

/// Parses one line of the table: a name, a tab, then 18 `#rrggbb` colors, the foreground, the
/// background and the 16 base colors, of which a page needs only the base colors, since a
/// block's surface keeps the code palette's colors; `None` for a comment.
fn parse(line: &'static str) -> Option<TerminalTheme> {
    if line.starts_with('#') {
        return None;
    }
    let (name, colors) = line.split_once('\t')?;
    let colors: Vec<Color> = colors.split(' ').map(parse_color).collect::<Option<_>>()?;
    let [_foreground, _background, palette @ ..] = colors.as_slice() else {
        return None;
    };
    Some(TerminalTheme {
        name,
        title: name,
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
        expect_that!(THEMES.len(), eq(lines));
        expect_that!(lines, eq(914));
        let mut names: Vec<&str> = THEMES.iter().map(|theme| theme.name).collect();
        names.sort_unstable();
        names.dedup();
        expect_that!(names.len(), eq(lines));
    }

    /// A theme's base colors keep the order of the table, from black to bright white, after its
    /// foreground and background.
    #[gtest]
    fn colors_keep_their_order() -> eyre::Result<()> {
        let theme = TerminalTheme::named("GitHub Dark High Contrast")
            .ok_or_eyre("the GitHub Dark High Contrast theme is built in")?;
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

    /// `default` is no name in Ghostty's collection, in any case.
    #[gtest]
    fn default_is_illumines_own_name() {
        expect_that!(
            THEMES
                .iter()
                .find(|theme| theme.name.eq_ignore_ascii_case(TerminalTheme::DEFAULT)),
            none()
        );
    }

    /// `default`'s light variant is Ayu Light but for its red and yellow, and its dark variant is
    /// GitHub Dark High Contrast.
    #[gtest]
    fn default_derives_from_ghostty_themes() -> eyre::Result<()> {
        let mut light = TerminalTheme::named("Ayu Light")
            .ok_or_eyre("the Ayu Light theme is built in")?
            .palette;
        light[1] = rgb(0xd1, 0x2f, 0x1b);
        light[9] = rgb(0xd1, 0x2f, 0x1b);
        light[3] = rgb(0xcb, 0x90, 0x00);
        light[11] = rgb(0xe9, 0x98, 0x16);
        expect_that!(TerminalTheme::default_light().palette, eq(light));
        let dark = TerminalTheme::named("GitHub Dark High Contrast")
            .ok_or_eyre("the GitHub Dark High Contrast theme is built in")?;
        expect_that!(TerminalTheme::default_dark().palette, eq(dark.palette));
        Ok(())
    }
}
