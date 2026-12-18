//! The third-party notices of everything illumine embeds, which binaries that contain it ship.

use std::fmt::Write as _;

use indoc::{formatdoc, writedoc};

use crate::table::{HELIX, LICENSES, License, QUERIES_LICENSE};
use crate::{Palette, TerminalTheme};

/// A crate illumine links whose code a binary contains, and its license.
struct Linked {
    name: &'static str,
    git: &'static str,
    text: &'static str,
}

/// The tree-sitter runtime and the linked grammar crates, all under the MIT license; the texts
/// are those each repository ships.
const LINKED: &[Linked] = &[
    Linked {
        name: "tree-sitter",
        git: "https://github.com/romnn/tree-sitter",
        text: include_str!("../licenses/tree-sitter.txt"),
    },
    Linked {
        name: "tree-sitter-go",
        git: "https://github.com/tree-sitter/tree-sitter-go",
        text: include_str!("../licenses/tree-sitter-go.txt"),
    },
    Linked {
        name: "tree-sitter-json",
        git: "https://github.com/tree-sitter/tree-sitter-json",
        text: include_str!("../licenses/tree-sitter-json.txt"),
    },
    Linked {
        name: "tree-sitter-md",
        git: "https://github.com/tree-sitter-grammars/tree-sitter-markdown",
        text: include_str!("../licenses/tree-sitter-md.txt"),
    },
    Linked {
        name: "tree-sitter-python",
        git: "https://github.com/tree-sitter/tree-sitter-python",
        text: include_str!("../licenses/tree-sitter-python.txt"),
    },
    Linked {
        name: "tree-sitter-rust",
        git: "https://github.com/tree-sitter/tree-sitter-rust",
        text: include_str!("../licenses/tree-sitter-rust.txt"),
    },
    Linked {
        name: "tree-sitter-tmux",
        git: "https://github.com/Freed-Wu/tree-sitter-tmux",
        text: include_str!("../licenses/tree-sitter-tmux.txt"),
    },
    Linked {
        name: "tree-sitter-toml-ng",
        git: "https://github.com/tree-sitter-grammars/tree-sitter-toml",
        text: include_str!("../licenses/tree-sitter-toml-ng.txt"),
    },
    Linked {
        name: "tree-sitter-typescript",
        git: "https://github.com/tree-sitter/tree-sitter-typescript",
        text: include_str!("../licenses/tree-sitter-typescript.txt"),
    },
];

/// The notices of everything illumine embeds, as the repository's `THIRD-PARTY-NOTICES` holds
/// them: Helix's queries and their license, the MPL-2.0, which also covers tree-house; the
/// tree-sitter runtime and the linked grammar crates; the grammars build.rs compiles; the bat
/// syntaxes two-face bundles; where the palettes' colors come from; and the terminal themes.
///
/// A binary that contains illumine ships them, as illumine's own release archives do.
#[must_use]
pub fn notices() -> String {
    let mut text = formatdoc! {"
        Third-party notices of illumine

        illumine highlights a curated set of languages with tree-sitter grammars and the
        highlighting queries of Helix (https://github.com/helix-editor/helix), which are subject
        to the terms of the Mozilla Public License, v. 2.0 (https://mozilla.org/MPL/2.0/).
        illumine embeds them unmodified from runtime/queries/ in Helix's repository at commit
        {HELIX}, which is their source. Their license follows.
    "};
    text.push_str(&acknowledgement(&QUERIES_LICENSE));
    let _ = writedoc! {text, "

        illumine parses and highlights with tree-house, romnn's fork of Helix's tree-house
        (https://github.com/romnn/tree-house), unmodified, under the same Mozilla Public License,
        v. 2.0. Its source is that repository's main branch at the commit the build's Cargo.lock
        names.

        illumine links the tree-sitter runtime of romnn's fork of tree-sitter and these grammar
        crates, at the versions the build's Cargo.lock names. illumine highlights tmux with
        queries of its own, derived from tree-sitter-tmux's and under its license. Their licenses
        follow, each under the crate's repository.
    "};
    for linked in LINKED {
        let _ = writedoc! {text, "

            {name}: {git} (MIT)

            {body}
        ",
            name = linked.name,
            git = linked.git,
            body = linked.text.trim_end(),
        };
    }
    let _ = writedoc! {text, "

        illumine compiles these grammars from the revisions Helix pins, apart from jinja's, which
        is illumine's fork of cathaysia/tree-sitter-jinja without Jinja's optional line syntax,
        under upstream's license. illumine highlights Jinja with queries of its own, derived from
        the jinja grammar's and under its license, the Apache License, Version 2.0. Their
        licenses follow, each under the grammar's repository and revision.
    "};
    for license in LICENSES {
        text.push_str(&acknowledgement(license));
    }
    let _ = writedoc! {text, "

        Every other text is highlighted with the syntax definitions the bat project curates
        (https://github.com/sharkdp/bat), as two-face bundles them. Their licenses follow, each
        under the path of its syntax in bat's repository.
    "};
    for license in two_face::acknowledgement::listing().for_syntaxes() {
        let _ = writedoc! {text, "

            {path}

            {body}
        ",
            path = license.rel_path.display(),
            body = license.text.trim_end(),
        };
    }
    let _ = writedoc! {text, "

        The palettes in themes/, which color highlighted code, take their colors from these
        themes, each group under the license whose text follows it:
    "};
    let mut licenses: Vec<&str> = Vec::new();
    for palette in Palette::all() {
        if !licenses.contains(&palette.license_text) {
            licenses.push(palette.license_text);
        }
    }
    for license in licenses {
        text.push('\n');
        for palette in Palette::all()
            .iter()
            .filter(|palette| palette.license_text == license)
        {
            let _ = writedoc! {text, "
                {title}: {source} ({license})
            ",
                title = palette.title,
                source = palette.source,
                license = palette.license,
            };
        }
        let _ = writedoc! {text, "

            {body}
        ",
            body = license.trim_end(),
        };
    }
    let _ = writedoc! {text, "

        The terminal themes in terminal-themes.txt, which color what a terminal shows, are
        {source} (https://github.com/mbadolato/iTerm2-Color-Schemes), as Ghostty ships them
        ({license}):

        {body}
    ",
        source = TerminalTheme::SOURCE,
        license = TerminalTheme::LICENSE,
        body = TerminalTheme::LICENSE_TEXT.trim_end(),
    };
    text
}

/// The notice of one compiled grammar or of Helix's queries.
fn acknowledgement(license: &License) -> String {
    formatdoc! {"

        {name}: {git} at {rev} ({spdx})

        {body}
    ",
        name = license.name,
        git = license.git,
        rev = license.rev,
        spdx = license.spdx,
        body = license.text.trim_end(),
    }
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre;
    use googletest::prelude::*;

    use super::*;

    /// The repository's `THIRD-PARTY-NOTICES`, which archives of the CLI ship.
    const COMMITTED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../THIRD-PARTY-NOTICES");

    /// The committed `THIRD-PARTY-NOTICES` matches what illumine embeds; run `task third-party` to
    /// write it again after a grammar, the queries, a linked crate, bat's syntaxes or a palette
    /// changes.
    #[gtest]
    fn third_party_notices_are_current() -> eyre::Result<()> {
        let expected = notices();
        // Written only when asked, from the task.
        if std::env::var_os("ILLUMINE_WRITE_THIRD_PARTY").is_some() {
            std::fs::write(COMMITTED, &expected)?;
        }
        let committed = std::fs::read_to_string(COMMITTED).unwrap_or_default();
        // The texts run to thousands of lines, so a diff of them would bury the remedy.
        assert!(
            committed == expected,
            "THIRD-PARTY-NOTICES is stale; run `task third-party`"
        );
        Ok(())
    }
}
