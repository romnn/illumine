//! The built-in palettes: the colors code takes in each of code-review's built-in themes, and in
//! Dayfox and Carbon Light, two light partners for Carbonfox, read from `themes/<name>.toml`, each
//! naming its source and its license.
//!
//! A palette also carries the 16 colors of its theme's terminal, which color the output of a shell
//! session.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::Tone;

/// The palette files, in code-review's order of its built-in themes, then Dayfox and Carbon Light.
const FILES: &[&str] = &[
    include_str!("../themes/carbonfox.toml"),
    include_str!("../themes/tokyonight-night.toml"),
    include_str!("../themes/nightfox.toml"),
    include_str!("../themes/nordfox.toml"),
    include_str!("../themes/terafox.toml"),
    include_str!("../themes/duskfox.toml"),
    include_str!("../themes/one-dark.toml"),
    include_str!("../themes/catppuccin-mocha.toml"),
    include_str!("../themes/rose-pine.toml"),
    include_str!("../themes/github-dark.toml"),
    include_str!("../themes/catppuccin-latte.toml"),
    include_str!("../themes/rose-pine-dawn.toml"),
    include_str!("../themes/one-light.toml"),
    include_str!("../themes/github-light.toml"),
    include_str!("../themes/solarized-light.toml"),
    include_str!("../themes/dayfox.toml"),
    include_str!("../themes/carbon-light.toml"),
];

/// The license texts of the palettes' sources, each as its repository ships it.
const LICENSE_FILES: &[LicenseFile] = &[
    LicenseFile {
        name: "atom.txt",
        text: include_str!("../licenses/palettes/atom.txt"),
    },
    LicenseFile {
        name: "carbon.txt",
        text: include_str!("../licenses/palettes/carbon.txt"),
    },
    LicenseFile {
        name: "catppuccin.txt",
        text: include_str!("../licenses/palettes/catppuccin.txt"),
    },
    LicenseFile {
        name: "github-vscode-theme.txt",
        text: include_str!("../licenses/palettes/github-vscode-theme.txt"),
    },
    LicenseFile {
        name: "nightfox.txt",
        text: include_str!("../licenses/palettes/nightfox.txt"),
    },
    LicenseFile {
        name: "primer-primitives.txt",
        text: include_str!("../licenses/palettes/primer-primitives.txt"),
    },
    LicenseFile {
        name: "rose-pine.txt",
        text: include_str!("../licenses/palettes/rose-pine.txt"),
    },
    LicenseFile {
        name: "solarized.txt",
        text: include_str!("../licenses/palettes/solarized.txt"),
    },
    LicenseFile {
        name: "tokyonight.txt",
        text: include_str!("../licenses/palettes/tokyonight.txt"),
    },
];

/// One license text under `licenses/palettes/`, by its file name.
struct LicenseFile {
    name: &'static str,
    text: &'static str,
}

/// The names of the 16 terminal colors, in the order of their SGR codes: 30 to 37 for the first
/// eight and 90 to 97 for their bright variants.
pub const TERMINAL_COLORS: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright-black",
    "bright-red",
    "bright-green",
    "bright-yellow",
    "bright-blue",
    "bright-magenta",
    "bright-cyan",
    "bright-white",
];

/// The palettes, parsed once; a test holds that every file parses.
static PALETTES: LazyLock<Vec<Palette>> =
    LazyLock::new(|| FILES.iter().filter_map(|text| parse(text).ok()).collect());

/// An opaque sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    /// The red channel.
    pub red: u8,
    /// The green channel.
    pub green: u8,
    /// The blue channel.
    pub blue: u8,
}

impl Color {
    /// The color as `0xrrggbb`.
    #[must_use]
    pub fn rgb(self) -> u32 {
        u32::from_be_bytes([0, self.red, self.green, self.blue])
    }
}

/// Writes the color as CSS and the palette files do, `#rrggbb`.
impl fmt::Display for Color {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "#{:06x}", self.rgb())
    }
}

/// The colors of code in one theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// The name code-review's configuration and the CLI use, such as `one-light`.
    pub name: String,
    /// The name shown, such as `One Light`.
    pub title: String,
    /// Where the colors come from, such as `catppuccin/palette`.
    pub source: String,
    /// The license of the source, with its copyright where it has one, such as
    /// `MIT, Copyright (c) 2021 Catppuccin`.
    pub license: String,
    /// The full text of that license, as the source's repository ships it.
    pub license_text: &'static str,
    /// The code's background.
    pub background: Color,
    /// Plain code.
    pub text: Color,
    /// The quietest text, such as line numbers.
    pub faint: Color,
    /// The terminal's colors, in the order of [`TERMINAL_COLORS`].
    pub terminal: [Color; TERMINAL_COLORS.len()],
    /// Each tone's color, at its position in [`Tone::ALL`]; `None` only for [`Tone::Plain`].
    tones: [Option<Color>; Tone::ALL.len()],
}

impl Palette {
    /// Every built-in palette.
    #[must_use]
    pub fn all() -> &'static [Self] {
        &PALETTES
    }

    /// The built-in palette called `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<&'static Self> {
        PALETTES.iter().find(|palette| palette.name == name)
    }

    /// The color of `tone`, or `None` for [`Tone::Plain`], which takes [`Self::text`].
    #[must_use]
    pub fn color(&self, tone: Tone) -> Option<Color> {
        self.tones
            .get(usize::try_from(tone.index()).ok()?)
            .copied()
            .flatten()
    }
}

/// A palette file as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct PaletteFile {
    name: String,
    title: String,
    source: String,
    license: String,
    license_file: String,
    code: Code,
    syntax: BTreeMap<String, String>,
    terminal: BTreeMap<String, String>,
}

/// A palette file's `[code]` section.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    background: String,
    text: String,
    faint: String,
}

/// Why a palette file could not be read.
#[derive(Debug, thiserror::Error)]
enum ParseError {
    #[error("the palette file is not valid")]
    Toml(#[from] toml::de::Error),
    #[error("{key} = {value:?} is not a #rrggbb color")]
    Color { key: String, value: String },
    #[error("[{section}] {key} is missing")]
    Missing {
        section: &'static str,
        key: &'static str,
    },
    #[error("[{section}] {key} is not one of its keys")]
    Unknown { section: &'static str, key: String },
    #[error("license-file = {0:?} is not under licenses/palettes")]
    LicenseFile(String),
}

/// Parses a palette file, which colors every tone but plain and every terminal color, and nothing
/// else.
fn parse(text: &str) -> Result<Palette, ParseError> {
    let file: PaletteFile = toml::from_str(text)?;
    let license_text = LICENSE_FILES
        .iter()
        .find(|license| license.name == file.license_file)
        .ok_or_else(|| ParseError::LicenseFile(file.license_file.clone()))?
        .text;
    let color = |key: &str, value: &str| {
        parse_color(value).ok_or_else(|| ParseError::Color {
            key: key.to_owned(),
            value: value.to_owned(),
        })
    };
    if let Some(key) = file
        .syntax
        .keys()
        .find(|key| *key == Tone::Plain.key() || !Tone::ALL.iter().any(|tone| tone.key() == *key))
    {
        return Err(ParseError::Unknown {
            section: "syntax",
            key: key.clone(),
        });
    }
    let mut tones = [None; Tone::ALL.len()];
    for (slot, tone) in tones.iter_mut().zip(Tone::ALL) {
        if tone == Tone::Plain {
            continue;
        }
        let value = file.syntax.get(tone.key()).ok_or(ParseError::Missing {
            section: "syntax",
            key: tone.key(),
        })?;
        *slot = Some(color(tone.key(), value)?);
    }
    if let Some(key) = file
        .terminal
        .keys()
        .find(|key| !TERMINAL_COLORS.contains(&key.as_str()))
    {
        return Err(ParseError::Unknown {
            section: "terminal",
            key: key.clone(),
        });
    }
    let mut terminal = [Color {
        red: 0,
        green: 0,
        blue: 0,
    }; TERMINAL_COLORS.len()];
    for (slot, key) in terminal.iter_mut().zip(TERMINAL_COLORS) {
        let value = file.terminal.get(key).ok_or(ParseError::Missing {
            section: "terminal",
            key,
        })?;
        *slot = color(key, value)?;
    }
    Ok(Palette {
        background: color("background", &file.code.background)?,
        text: color("text", &file.code.text)?,
        faint: color("faint", &file.code.faint)?,
        name: file.name,
        title: file.title,
        source: file.source,
        license: file.license,
        license_text,
        terminal,
        tones,
    })
}

/// Parses a `#rrggbb` color.
fn parse_color(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some(Color { red, green, blue })
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre::{self, OptionExt as _};
    use googletest::prelude::*;

    use super::*;

    /// Every palette file parses, the names are distinct, and code-review's default theme comes
    /// first.
    #[gtest]
    fn every_palette_parses() -> eyre::Result<()> {
        for text in FILES {
            parse(text)?;
        }
        let mut names: Vec<&str> = Palette::all()
            .iter()
            .map(|palette| palette.name.as_str())
            .collect();
        expect_that!(names.len(), eq(FILES.len()));
        expect_that!(names.first(), some(eq(&"carbonfox")));
        names.sort_unstable();
        names.dedup();
        expect_that!(names.len(), eq(FILES.len()));
        Ok(())
    }

    /// Every tone but plain has a color, and colors print as they are written.
    #[gtest]
    fn every_tone_has_a_color() -> eyre::Result<()> {
        let one_light = Palette::named("one-light").ok_or_eyre("one-light is built in")?;
        for tone in Tone::ALL {
            expect_that!(
                one_light.color(tone).is_none(),
                eq(tone == Tone::Plain),
                "{tone:?}"
            );
        }
        expect_that!(one_light.background.to_string(), eq("#fafafa"));
        expect_that!(
            one_light.color(Tone::Keyword).map(Color::rgb),
            some(eq(0x00a6_26a4))
        );
        let dayfox = Palette::named("dayfox").ok_or_eyre("dayfox is built in")?;
        expect_that!(dayfox.text.to_string(), eq("#3d2b5a"));
        // Terminal colors keep the order of their SGR codes.
        let carbonfox = Palette::named("carbonfox").ok_or_eyre("carbonfox is built in")?;
        expect_that!(
            carbonfox.terminal.map(|color| color.to_string()),
            elements_are![
                eq("#282828"),
                eq("#ee5396"),
                eq("#25be6a"),
                eq("#08bdba"),
                eq("#78a9ff"),
                eq("#be95ff"),
                eq("#33b1ff"),
                eq("#dfdfe0"),
                eq("#484848"),
                eq("#f16da6"),
                eq("#46c880"),
                eq("#2dc7c4"),
                eq("#8cb6ff"),
                eq("#c8a5ff"),
                eq("#52bdff"),
                eq("#e4e4e5"),
            ]
        );
        Ok(())
    }

    /// Every palette carries the full text of its source's license: the copyright its
    /// `license` names is in it, and nothing in it ends a CSS comment, which embeds it.
    #[gtest]
    fn every_palette_carries_its_license() {
        for palette in Palette::all() {
            let named = match palette.license.split_once(", ") {
                Some((_, copyright)) => copyright,
                None => "Apache License",
            };
            expect_that!(
                palette.license_text,
                contains_substring(named),
                "{}",
                palette.name
            );
            expect_that!(
                palette.license_text,
                not(contains_substring("*/")),
                "{}",
                palette.name
            );
        }
    }

    /// A file that colors something other than a tone, or leaves one out, is refused.
    #[gtest]
    fn incomplete_palettes_are_refused() -> eyre::Result<()> {
        let one_light = FILES.get(12).ok_or_eyre("one-light is the 13th file")?;
        expect_that!(
            parse(&one_light.replace("keyword = ", "keywords = ")),
            err(matches_pattern!(ParseError::Unknown {
                section: eq(&"syntax"),
                ..
            }))
        );
        expect_that!(
            parse(&one_light.replace("tag = \"#e45649\"\n", "")),
            err(matches_pattern!(ParseError::Missing {
                section: eq(&"syntax"),
                key: eq(&"tag"),
            }))
        );
        expect_that!(
            parse(&one_light.replace("bright-white = ", "brightest-white = ")),
            err(matches_pattern!(ParseError::Unknown {
                section: eq(&"terminal"),
                key: eq("brightest-white"),
            }))
        );
        expect_that!(
            parse(&one_light.replace("\nbright-white = ", "\n# bright-white = ")),
            err(matches_pattern!(ParseError::Missing {
                section: eq(&"terminal"),
                key: eq(&"bright-white"),
            }))
        );
        expect_that!(
            parse(&one_light.replace("atom.txt", "elsewhere.txt")),
            err(matches_pattern!(ParseError::LicenseFile(eq(
                "elsewhere.txt"
            ))))
        );
        Ok(())
    }
}
