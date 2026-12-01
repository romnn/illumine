//! Syntax highlighting with tree-sitter grammars and Helix's queries for a curated set of
//! languages, and bat's syntaxes for the rest, shared by code-review and the `illumine` CLI.
//!
//! Highlighting has two tiers, chosen per language in one manifest, `languages.toml`:
//!
//! - **The tree-house tier**: a curated set of languages, parsed by tree-house with their
//!   tree-sitter grammars and highlighted with Helix's queries, injections and locals included.
//! - **The bat tier**: every other text, highlighted by syntect with bat's syntaxes.
//!   An injection the tree-house tier has no row for, such as a Kotlin fence in Markdown, is
//!   handed to bat over exactly its ranges.
//!
//! A file's text first resolves to its [`Syntax`] ([`resolve`]): by its path, the registry's
//! detection and then bat's, and only then by its first line, the registry's interpreters and
//! then bat's.
//! A document's name for a language, such as a Markdown fence's `py`, resolves as injections
//! resolve it ([`resolve_token`]).
//! [`highlight`] then gives each line's runs of [`Style`]s within a [`Deadline`], and a
//! [`Palette`] colors each tone, and the output of a shell session with its terminal's colors.
//!
//! A shell session, a document's `console`, is a language of its own, [`Syntax::Console`]: its
//! commands are Bash, and its output keeps the styles of the escape sequences a captured terminal
//! leaves in it, which highlighting takes out of the text.
//!
//! A template, such as a Helm chart's `templates/deployment.yaml` or `nginx.conf.j2`, is
//! highlighted by its template language, and its literal text, its [`Data`], as the language of
//! the file it produces, in either tier.
//!
//! # Grammar sources
//!
//! The build script compiles the tree-house tier's grammars beyond the linked grammar crates,
//! fetched with `git` at the revisions Helix pins, and embeds Helix's queries (MPL-2.0) at the
//! manifest's commit, unmodified, apart from Jinja's, which are illumine's own.
//! It looks for them in this order:
//!
//! 1. `$ILLUMINE_GRAMMARS_DIR/<name>`, prepared sources, such as those
//!    `task grammars:fetch -- --into <dir>` writes in illumine's checkout; a consumer points the
//!    variable at an absolute directory of them for a build without network;
//! 2. the cache `_cache/` beside the manifest, or one under `OUT_DIR` when the package's
//!    directory cannot be written;
//! 3. a fetch of the one pinned commit into that cache, which `CARGO_NET_OFFLINE=true` forbids;
//!    `cargo --offline` alone sets nothing the build script sees, so it does not stop the fetch.
//!
//! # One tree-sitter runtime
//!
//! illumine links the tree-sitter runtime of the romnn/tree-sitter fork, which tree-house's
//! romnn fork calls into, through `[patch.crates-io]`.
//! Cargo reads that section only at the root of the workspace it builds, so a consumer's root
//! carries the same patch, and links the same versions of the linked grammar crates, so its
//! graph has one package per grammar.
//!
//! [`notices()`] gives the third-party notices of everything this crate embeds.

use std::borrow::Cow;
use std::ops::Range;

mod bat;
mod chezmoi;
mod console;
mod deadline;
mod languages;
mod notices;
mod palette;
mod registry;
mod table;
mod tones;
mod tree;

#[cfg(test)]
mod tests;

pub use console::{TerminalColor, TerminalStyle};
pub use deadline::Deadline;
use languages::Languages;
pub use notices::notices;
pub use palette::{Color, Palette, TERMINAL_COLORS};
use registry::{Engine, Row};
pub use tones::Tone;

/// One highlighted run within a line, in bytes of the line.
pub type Span = (Range<usize>, Style);

/// How a run of text is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    /// As code of this tone, which the palette colors.
    Tone(Tone),
    /// As a terminal drew it, in a shell session's output.
    Terminal(TerminalStyle),
}

impl Style {
    /// Whether the run is drawn as plain text, which highlighting leaves out.
    fn is_plain(self) -> bool {
        match self {
            Self::Tone(tone) => tone == Tone::Plain,
            Self::Terminal(style) => style == TerminalStyle::default(),
        }
    }
}

impl From<Tone> for Style {
    fn from(tone: Tone) -> Self {
        Self::Tone(tone)
    }
}

impl From<TerminalStyle> for Style {
    fn from(style: TerminalStyle) -> Self {
        Self::Terminal(style)
    }
}

/// A highlighted text: the text as it shows, and its runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlighted<'a> {
    /// The text the runs are in: the text given, apart from a shell session's, whose escape
    /// sequences are taken out (see [`Syntax::Console`]).
    pub text: Cow<'a, str>,
    /// Each line's runs, in bytes of the line, without line breaks and without plain runs.
    ///
    /// There is one entry per line of [`Self::text`], a last line without a line break included.
    pub lines: Vec<Vec<Span>>,
}

/// What highlights a text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Syntax {
    /// tree-house, as the tree-house-tier language of this name, such as `rust`.
    TreeHouse(&'static str),
    /// tree-house, as the template language of this name, such as `helm`, whose literal text
    /// is `data`.
    ///
    /// A template whose data has no known language is [`Syntax::TreeHouse`], which gives its
    /// text the language its template language's own injections give it, such as Helm's YAML.
    Template {
        /// The template language.
        name: &'static str,
        /// The language of its literal text.
        data: Data,
    },
    /// syntect, as the bat syntax of this name, such as `Kotlin`.
    Bat(String),
    /// A shell session, such as a captured terminal's: a line that starts with `$ ` is a command,
    /// and so is each line after a command line that ends in `\`; every other line is output.
    ///
    /// A command is highlighted as Bash after its `$`, which is punctuation.
    /// Output takes the styles its SGR escape sequences select, as a terminal draws them (see
    /// [`TerminalStyle`]).
    /// Every escape sequence, and every control character but tabs and line breaks, is taken out
    /// of the text, so none reaches what shows it.
    Console,
    /// Nothing: the text stays plain.
    Plain,
}

/// The language of a template's literal text: that of the file the template produces.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Data {
    /// The tree-house-tier language of this name, such as `yaml`.
    TreeHouse(&'static str),
    /// The bat syntax of this name, such as `nginx`.
    Bat(String),
    /// Plain text, such as Helm's `NOTES.txt`: only the template's own syntax is highlighted.
    Plain,
}

/// The syntax a file's text resolves to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Resolved {
    /// What highlights it.
    pub syntax: Syntax,
    /// The key of the linked grammar crate of the row it resolved to, before that row's tier
    /// picked its engine, such as `json` for `tsconfig.json`, which is JSON with comments on
    /// JSON's grammar: a consumer that links the same crate can parse the text as that language
    /// for analysis of its own, such as named scopes.
    ///
    /// `None` for a row without a linked grammar, a text bat resolved, and every template,
    /// since template syntax breaks the produced language's parse.
    pub scopes: Option<&'static str>,
}

impl Resolved {
    /// A text without highlights or scopes.
    pub const PLAIN: Self = Self {
        syntax: Syntax::Plain,
        scopes: None,
    };
}

/// Resolves the syntax of the file at `path` holding `text`, by precedence:
///
/// 1. chezmoi's shared templates, Go templates under `.chezmoitemplates` whatever their names,
///    then a template row's extension as the file's last, such as `.j2`;
/// 2. the registry's exact file names, globs, then extensions (`.h` is C);
/// 3. bat's syntaxes by file name and extension;
/// 4. chezmoi's target name, for a chezmoi source such as `dot_zshrc`;
/// 5. the registry's interpreters, from a `#!` first line, `/usr/bin/env -S` and versions such as
///    `python3.12` read as Helix reads them, and `env`'s arguments as `env` reads them;
/// 6. bat's syntaxes by first line, `#!` lines included;
/// 7. plain.
///
/// The path decides first in both tiers, so a script whose extension says what it is keeps
/// its language under a launcher's `#!/bin/sh`.
///
/// A row in the bat tier resolves to the bat syntax it names, never to what bat would detect
/// from the path.
///
/// A template row resolves to [`Syntax::Template`] with the language of the file the template
/// produces, found from its name, chezmoi's names and its first line, and without scopes, since
/// template syntax breaks the produced language's parse.
#[must_use]
pub fn resolve(path: &str, text: &str) -> Resolved {
    resolve_in(Languages::standard(), path, text)
}

/// The syntax a document's name for a language selects, such as a Markdown fence's `py` or
/// `kotlin`, as an injection of that name resolves: `console`, a shell session, then the
/// registry's row by name, alias or injection regex, in its tier, then bat's syntax by name or
/// extension.
///
/// A bat-tier row resolves to the bat syntax it names, and a template row to itself, whose own
/// injections give its text their default language, such as HTML for `jinja`.
#[must_use]
pub fn resolve_token(token: &str) -> Syntax {
    resolve_token_in(Languages::standard(), token)
}

/// Highlights `text` as `syntax` until `deadline`.
///
/// What is not highlighted when the deadline passes stays plain.
#[must_use]
pub fn highlight<'a>(syntax: &Syntax, text: &'a str, deadline: Deadline<'_>) -> Highlighted<'a> {
    highlight_in(Languages::standard(), syntax, text, deadline)
}

/// [`resolve`] over `languages`.
fn resolve_in(languages: &Languages, path: &str, text: &str) -> Resolved {
    let of_row = |index: usize| {
        let row = languages.row(index)?;
        Some(Resolved {
            syntax: row_syntax(row),
            scopes: row.linked,
        })
    };
    let of_bat = |found: &syntect::parsing::SyntaxReference| Resolved {
        syntax: Syntax::Bat(found.name.clone()),
        scopes: None,
    };
    // chezmoi's shared templates, their text the language of their names without a template's
    // extension, and else plain
    if chezmoi::is_shared_template(path)
        && let Some(index) = languages.by_name("gotmpl")
    {
        let inner = languages
            .by_template_suffix(path)
            .map_or(path, |(_, inner)| inner);
        let data = template_data(languages, index, inner, text, false).or(Some(Data::Plain));
        return template(languages, index, data);
    }
    // A template suffix
    if let Some((index, inner)) = languages.by_template_suffix(path) {
        let chezmoi = path.ends_with(chezmoi::TEMPLATE_SUFFIX);
        let data = template_data(languages, index, inner, text, chezmoi);
        return template(languages, index, data);
    }
    // By path
    if let Some(index) = languages.by_path(path) {
        if languages.row(index).is_some_and(Row::is_template) {
            let data = template_data(languages, index, path, text, false);
            return template(languages, index, data);
        }
        if let Some(resolved) = of_row(index) {
            return resolved;
        }
    }
    if let Some(found) = bat::by_path(path) {
        return of_bat(found);
    }
    // By chezmoi's target name
    if let Some(data) =
        chezmoi::source(path).and_then(|source| chezmoi_data(languages, &source, text, Some(text)))
    {
        return match data {
            Data::TreeHouse(name) => languages.by_name(name).and_then(of_row),
            Data::Bat(name) => bat::by_name(&name).map(of_bat),
            Data::Plain => None,
        }
        .unwrap_or(Resolved::PLAIN);
    }
    // By first line
    let interpreter = text.lines().next().and_then(languages::interpreter);
    if let Some(resolved) = interpreter
        .and_then(|interpreter| languages.by_interpreter(interpreter))
        .and_then(of_row)
    {
        return resolved;
    }
    bat::by_first_line(text).map_or(Resolved::PLAIN, of_bat)
}

/// The resolution of a file of the template row at `index` whose literal text is `data`, or,
/// without data, the row itself, whose own injections give its text a language.
fn template(languages: &Languages, index: usize, data: Option<Data>) -> Resolved {
    let Some(row) = languages.row(index) else {
        return Resolved::PLAIN;
    };
    let syntax = match data {
        Some(data) => Syntax::Template {
            name: row.name,
            data,
        },
        None => Syntax::TreeHouse(row.name),
    };
    Resolved {
        syntax,
        scopes: None,
    }
}

/// The language of the literal text of a file of the template row at `index` whose path
/// without the template's extension is `inner`, found, in order, by:
///
/// 1. chezmoi's source kind, for a symbolic link, a modify script or a script it runs (see
///    [`chezmoi_data`]);
/// 2. `inner`, by the registry's path detection and then bat's, apart from template rows, where
///    bat's plain text is plain data;
/// 3. chezmoi's target name;
/// 4. the first line, by the registry's interpreters and then bat's.
///
/// A Go template's first line, for its kind and for 4., is its first line of literal text (see
/// [`past_actions`]); other template languages' is their first line.
///
/// chezmoi's names count only for `chezmoi`, a template with chezmoi's suffix, so a view such as
/// `modify_user.html.erb` is HTML, not a modify script.
fn template_data(
    languages: &Languages,
    index: usize,
    inner: &str,
    text: &str,
    chezmoi: bool,
) -> Option<Data> {
    let go = languages.row(index).is_some_and(|row| row.name == "gotmpl");
    let head = if go { past_actions(text) } else { Some(text) };
    let source = chezmoi.then(|| chezmoi::source(inner)).flatten();
    let by_kind = source
        .as_ref()
        .filter(|source| source.kind != chezmoi::Kind::Target)
        .and_then(|source| chezmoi_data(languages, source, text, head));
    by_kind
        .or_else(|| path_data(languages, inner))
        .or_else(|| {
            let source = source.as_ref()?;
            path_data(languages, &source.target)
        })
        .or_else(|| first_line_data(languages, head?))
}

/// The language a chezmoi source holds by its kind, or by its target's name:
///
/// - a symbolic link is plain, its content a path;
/// - a modify script is what its `#!` line runs, else, when it says `chezmoi:modify-template`,
///   a template of its target, and else plain;
/// - a script chezmoi runs is what its `#!` line runs, else what its name says;
/// - any other file is its target's language.
///
/// Its `#!` line starts `head`, its text from its first line of literal text on, and is none
/// when that line cannot be told.
fn chezmoi_data(
    languages: &Languages,
    source: &chezmoi::Source,
    text: &str,
    head: Option<&str>,
) -> Option<Data> {
    let target = || path_data(languages, &source.target);
    let interpreter = || interpreter_data(languages, head?);
    match source.kind {
        chezmoi::Kind::Symlink => Some(Data::Plain),
        chezmoi::Kind::Modify => interpreter()
            .or_else(|| {
                text.contains("chezmoi:modify-template")
                    .then(target)
                    .flatten()
            })
            .or(Some(Data::Plain)),
        chezmoi::Kind::Run => interpreter().or_else(target),
        chezmoi::Kind::Target => target(),
    }
}

/// The data language of a file at `path`, apart from template rows: a registry row's, else
/// bat's, where bat's plain text is plain data.
fn path_data(languages: &Languages, path: &str) -> Option<Data> {
    if let Some(data) = languages
        .data_by_path(path)
        .and_then(|index| row_data(languages, index))
    {
        return Some(data);
    }
    bat::by_path_or_plain(path).map(|found| {
        if bat::is_plain(found) {
            Data::Plain
        } else {
            Data::Bat(found.name.clone())
        }
    })
}

/// The data language the interpreter of `text`'s `#!` line names, apart from template rows.
fn interpreter_data(languages: &Languages, text: &str) -> Option<Data> {
    let interpreter = text.lines().next().and_then(languages::interpreter)?;
    languages
        .data_by_interpreter(interpreter)
        .and_then(|index| row_data(languages, index))
        .or_else(|| bat::by_interpreter(interpreter).map(|found| Data::Bat(found.name.clone())))
}

/// The data language `text`'s first line selects: an interpreter, then bat's first-line rules.
fn first_line_data(languages: &Languages, text: &str) -> Option<Data> {
    interpreter_data(languages, text)
        .or_else(|| bat::by_first_line(text).map(|found| Data::Bat(found.name.clone())))
}

/// A Go template's `text` from its first literal text on, past the actions and comments it
/// starts with, such as the `{{ if }}` before a chezmoi script's `#!` line; `text` itself when
/// it starts with none, and none when one of them does not end as Go reads it.
fn past_actions(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(action) = rest.trim_start().strip_prefix("{{") {
        rest = action.get(action_end(action)?..)?;
    }
    Some(if rest.len() == text.len() {
        text
    } else {
        rest.trim_start()
    })
}

/// The length of a Go template action through its closing `}}`, given what follows its `{{`,
/// as Go's lexer ends it: a comment, `/*` after an optional `-` trim marker, at its `*/` and
/// the `}}` or ` -}}` right after it, and any other action at its first `}}` outside a string
/// or a character; none for an action that does not end so.
fn action_end(action: &str) -> Option<usize> {
    let body = action.strip_prefix('-').unwrap_or(action).trim_start();
    if let Some(comment) = body.strip_prefix("/*") {
        let after = comment.get(comment.find("*/")? + 2..)?;
        let close = after
            .strip_prefix(" -")
            .unwrap_or(after)
            .strip_prefix("}}")?;
        return Some(action.len() - close.len());
    }
    let bytes = action.as_bytes();
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'}' if bytes.get(at + 1) == Some(&b'}') => return Some(at + 2),
            // A string or a character ends on its line, past its escapes.
            b'"' | b'\'' => loop {
                at += 1;
                match *bytes.get(at)? {
                    b'\\' => at += 1,
                    b'\n' => return None,
                    end if end == byte => break,
                    _ => {}
                }
            },
            // A raw string ends at the next backquote, on any line.
            b'`' => at += 1 + action.get(at + 1..)?.find('`')?,
            _ => {}
        }
        at += 1;
    }
    None
}

/// The data language of the row at `index`: its own in the tree-house tier, its bat syntax in
/// the bat tier.
fn row_data(languages: &Languages, index: usize) -> Option<Data> {
    let row = languages.row(index)?;
    match row.engine {
        Engine::TreeHouse { .. } => Some(Data::TreeHouse(row.name)),
        Engine::Bat { syntax } => bat::by_name(syntax).map(|found| Data::Bat(found.name.clone())),
    }
}

/// [`resolve_token`] over `languages`.
fn resolve_token_in(languages: &Languages, token: &str) -> Syntax {
    if token.trim() == console::NAME {
        return Syntax::Console;
    }
    match languages.by_token(token) {
        Some(index) => languages.row(index).map_or(Syntax::Plain, row_syntax),
        None => bat::by_token(token.trim())
            .map_or(Syntax::Plain, |found| Syntax::Bat(found.name.clone())),
    }
}

/// The syntax of `row` in its tier: its own in the tree-house tier, its bat syntax in the bat
/// tier.
fn row_syntax(row: &Row) -> Syntax {
    match row.engine {
        Engine::TreeHouse { .. } => Syntax::TreeHouse(row.name),
        Engine::Bat { syntax } => {
            bat::by_name(syntax).map_or(Syntax::Plain, |found| Syntax::Bat(found.name.clone()))
        }
    }
}

/// [`highlight`] over `languages`.
fn highlight_in<'a>(
    languages: &Languages,
    syntax: &Syntax,
    text: &'a str,
    deadline: Deadline<'_>,
) -> Highlighted<'a> {
    let runs = match syntax {
        Syntax::TreeHouse(name) => tree_language(languages, name)
            .map_or_default(|(_, language)| tree::highlight(languages, language, text, deadline)),
        // A variant that cannot be built leaves the data to the row's own injections.
        Syntax::Template { name, data } => {
            tree_language(languages, name).map_or_default(|(index, language)| {
                let language = languages.variant(index, data).unwrap_or(language);
                tree::highlight(languages, language, text, deadline)
            })
        }
        Syntax::Bat(name) => {
            bat::by_name(name).map_or_default(|syntax| bat::highlight(syntax, text, deadline))
        }
        Syntax::Console => {
            let console::Session { text, runs } = console::highlight(languages, text, deadline);
            return Highlighted {
                lines: into_lines(&text, &runs),
                text: Cow::Owned(text),
            };
        }
        Syntax::Plain => Vec::new(),
    };
    Highlighted {
        lines: into_lines(text, &runs),
        text: Cow::Borrowed(text),
    }
}

/// The index of the tree-house-tier row `name` and tree-house's language for it.
fn tree_language(languages: &Languages, name: &str) -> Option<(usize, tree_house::Language)> {
    let index = languages.by_name(name)?;
    Some((index, tree_house::Language::new(u32::try_from(index).ok()?)))
}

/// A highlighted stretch of a whole text, in bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Run {
    range: Range<usize>,
    style: Style,
}

/// Runs in order, adjacent ones of the same style merged and plain ones left out.
#[derive(Default)]
struct Runs {
    runs: Vec<Run>,
}

impl Runs {
    /// Adds `range` in `style` after the runs so far.
    fn push(&mut self, range: Range<usize>, style: impl Into<Style>) {
        let style = style.into();
        if style.is_plain() || range.is_empty() {
            return;
        }
        if let Some(last) = self.runs.last_mut()
            && last.style == style
            && last.range.end == range.start
        {
            last.range.end = range.end;
            return;
        }
        self.runs.push(Run { range, style });
    }

    fn into_vec(self) -> Vec<Run> {
        self.runs
    }
}

/// Cuts ordered, non-overlapping `runs` over `text` into each line's spans, in bytes of the
/// line, leaving out line breaks.
fn into_lines(text: &str, runs: &[Run]) -> Vec<Vec<Span>> {
    let mut lines = Vec::new();
    let mut first = 0;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let end = start + line.trim_end_matches(['\n', '\r']).len();
        // Runs that end before this line end before every later one.
        while runs.get(first).is_some_and(|run| run.range.end <= start) {
            first += 1;
        }
        let spans = runs
            .get(first..)
            .unwrap_or_default()
            .iter()
            .take_while(|run| run.range.start < end)
            .filter_map(|run| {
                let from = run.range.start.max(start);
                let to = run.range.end.min(end);
                (from < to).then(|| (from - start..to - start, run.style))
            })
            .collect();
        lines.push(spans);
        start += line.len();
    }
    lines
}
