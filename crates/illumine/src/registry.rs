//! The registry of highlighted languages: the table build.rs makes of the one manifest,
//! `languages.toml`, turned into rows mapped onto engines.
//!
//! A row in the tree-house tier is highlighted by tree-house with its grammar and Helix's
//! queries; a row in the bat tier by syntect with the bat syntax it names.
//! Moving a language between tiers changes only its manifest row's `tier`: its names and
//! detection stay, so files and injections find it the same way in either tier.
//! Files no row covers fall to syntect's own detection.
//!
//! A row's grammar is a linked grammar crate, such as tree-sitter-rust, which a consumer that
//! links the same crate shares, so the binary links one grammar per language, or one build.rs
//! fetched at the revision Helix pins and compiled.

pub(super) use crate::table::{Detection, QueryKind};
use crate::table::{GrammarSpec, LANGUAGES, LanguageSpec, Tier};
use tree_sitter_language::LanguageFn;

/// One language and how to find and highlight it.
#[derive(Clone, Copy)]
pub(super) struct Row {
    /// Helix's name for the language, which injection queries use, such as `markdown.inline`.
    pub(super) name: &'static str,
    /// Other names documents call it by, such as a Markdown fence's `c++`, matched whole and
    /// ignoring case.
    pub(super) aliases: &'static [&'static str],
    /// Helix's injection regex, matched against a whole name and ignoring case.
    pub(super) injection_regex: Option<&'static str>,
    /// For a template language, the kinds of its grammar's nodes that hold the template's
    /// literal text; empty for every other language.
    pub(super) data: &'static [&'static str],
    /// Which files are this language.
    pub(super) detection: Detection,
    /// The key of its linked grammar crate, such as `json` for JSON with comments, which names
    /// the language a consumer that links the same crate can parse it as.
    pub(super) linked: Option<&'static str>,
    /// Which engine highlights it.
    pub(super) engine: Engine,
}

impl Row {
    /// Whether the row is a template language in the tree-house tier, whose literal text takes
    /// the language of the file the template produces.
    pub(super) fn is_template(&self) -> bool {
        !self.data.is_empty() && matches!(self.engine, Engine::TreeHouse { .. })
    }
}

/// The engine that highlights a language.
#[derive(Clone, Copy)]
pub(super) enum Engine {
    /// tree-house, with the grammar and Helix's queries in the directory `queries`.
    TreeHouse {
        /// The grammar, from its crate.
        grammar: LanguageFn,
        /// The directory of its queries, which `; inherits:` lines name too.
        queries: &'static str,
    },
    /// syntect, with the bat syntax of this name.
    Bat {
        /// The syntax's name in bat's syntax set, such as `SQL`.
        syntax: &'static str,
    },
}

/// The rows of the manifest's table, in its order.
///
/// build.rs checks that every tree-house-tier row has a grammar and queries and every bat-tier
/// row a syntax, so no row is left out; a test holds that.
pub(super) fn rows() -> Vec<Row> {
    LANGUAGES.iter().filter_map(row).collect()
}

/// The row of `spec`, or `None` when it lacks what its tier needs.
fn row(spec: &LanguageSpec) -> Option<Row> {
    let linked = match spec.grammar {
        Some(GrammarSpec::Linked(key)) => Some(key),
        Some(GrammarSpec::Compiled(_)) | None => None,
    };
    let engine = match spec.tier {
        Tier::TreeHouse => Engine::TreeHouse {
            grammar: match spec.grammar? {
                GrammarSpec::Linked(key) => linked_grammar(key)?,
                GrammarSpec::Compiled(grammar) => grammar,
            },
            queries: spec.queries?,
        },
        Tier::Bat => Engine::Bat { syntax: spec.bat? },
    };
    Some(Row {
        name: spec.name,
        aliases: spec.aliases,
        injection_regex: spec.injection_regex,
        data: spec.data,
        detection: spec.detection,
        linked,
        engine,
    })
}

/// The grammar of the linked grammar crate the manifest calls `key`; JavaScript takes the TSX
/// grammar, as `languages.toml` explains.
fn linked_grammar(key: &str) -> Option<LanguageFn> {
    Some(match key {
        "rust" => tree_sitter_rust::LANGUAGE,
        "python" => tree_sitter_python::LANGUAGE,
        "javascript" | "tsx" => tree_sitter_typescript::LANGUAGE_TSX,
        "typescript" => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
        "go" => tree_sitter_go::LANGUAGE,
        "json" => tree_sitter_json::LANGUAGE,
        "toml" => tree_sitter_toml_ng::LANGUAGE,
        "markdown" => tree_sitter_md::LANGUAGE,
        "markdown.inline" => tree_sitter_md::INLINE_LANGUAGE,
        "tmux" => tree_sitter_tmux::LANGUAGE,
        _ => return None,
    })
}

/// The text of the query of `kind` in `directory` of the embedded queries, as Helix ships
/// it: its `; inherits:` lines are resolved by `tree_house::read_query`, which asks for
/// the inherited directories' files here too.
/// Empty when Helix has no such file.
pub(super) fn query_text(directory: &str, kind: QueryKind) -> &'static str {
    crate::table::query(directory, kind).unwrap_or_default()
}
