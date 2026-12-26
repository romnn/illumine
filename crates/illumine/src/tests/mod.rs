//! Highlighting both tiers: queries that compile, exact tokens per language, detection, the
//! bridge from tree-house's injections to bat, and the budget.
//!
//! Tokens are asserted as Helix's queries and bat's syntaxes classify them, plain ones
//! included, so a query that stops matching or matches too much fails here.

use std::time::{Duration, Instant};

use indoc::{formatdoc, indoc};

use super::registry::{self, Row};
use super::*;

mod templates;

/// The tones over the token `marked` names in `text`.
///
/// `marked` is a stretch of `text` with the token between `⟨` and `⟩`, found where the stretch
/// first occurs, as `apply(⟨x⟩` names the `x` right after `apply(`; without marks the whole
/// stretch is the token.
fn tones_of(syntax: &[Vec<Span>], text: &str, marked: &str) -> Vec<Tone> {
    let (before, token, after) = match marked.split_once('⟨') {
        Some((before, rest)) => {
            let (token, after) = rest.split_once('⟩').unwrap();
            (before, token, after)
        }
        None => ("", marked, ""),
    };
    let stretch = format!("{before}{token}{after}");
    let start = text
        .find(&stretch)
        .unwrap_or_else(|| panic!("{stretch:?} is not in the text"))
        + before.len();
    let line = text[..start].matches('\n').count();
    let line_start = text[..start].rfind('\n').map_or(0, |newline| newline + 1);
    let mut tones: Vec<Tone> = (start - line_start..start - line_start + token.len())
        .map(|column| tone_at(syntax, line, column))
        .collect();
    tones.dedup();
    tones
}

/// The tone at `column` of the zero-based `line`.
fn tone_at(syntax: &[Vec<Span>], line: usize, column: usize) -> Tone {
    line_of(syntax, line)
        .iter()
        .find(|(range, _)| range.contains(&column))
        .map_or(Tone::Plain, |(_, tone)| *tone)
}

/// Asserts that `text`, as the file at `path`, resolves to `syntax` and that each marked token
/// (see [`tones_of`]) takes exactly its tone over every byte.
fn expect_tones(path: &str, text: &str, syntax: &Syntax, expected: &[(&str, Tone)]) {
    let resolved = resolve(path, text);
    assert_eq!(&resolved.syntax, syntax, "{path} resolves");
    let highlighted = highlight_in(Languages::standard(), &resolved.syntax, text, far()).lines;
    for &(marked, tone) in expected {
        assert_eq!(
            tones_of(&highlighted, text, marked),
            vec![tone],
            "{path}: {marked:?}"
        );
    }
}

/// The tree-house-tier syntax of `name`.
fn tree(name: &'static str) -> Syntax {
    Syntax::TreeHouse(name)
}

/// The bat syntax of `name`.
fn bat(name: &str) -> Syntax {
    Syntax::Bat(name.to_owned())
}

/// A deadline no test reaches, so debug builds' slowness never turns highlights plain.
fn far() -> Deadline<'static> {
    Deadline::after(Duration::from_secs(600))
}

/// The highlighted runs of the zero-based `line`.
fn line_of(syntax: &[Vec<Span>], line: usize) -> &[Span] {
    syntax.get(line).map_or(&[], Vec::as_slice)
}

/// Resolves and highlights `text` as the file at `path` within [`far`], since a slow runner
/// past a real budget would leave the rest plain.
fn analyzed(path: &str, text: &str) -> Vec<Vec<Span>> {
    highlight_in(
        Languages::standard(),
        &resolve(path, text).syntax,
        text,
        far(),
    )
    .lines
}

/// Garbage is no error: a name nothing knows resolves to plain text, which gets no spans, and
/// highlighting any text as any language gives one entry per line without panicking.
#[test]
fn garbage_gives_plain_text_and_no_panic() {
    let long_name = "x".repeat(100_000);
    for name in [
        "",
        " ",
        "nonsense",
        "\0",
        "(.*",
        r"\",
        "💥",
        long_name.as_str(),
    ] {
        assert_eq!(resolve_token(name), Syntax::Plain, "{name:?}");
    }
    assert_eq!(
        highlight(&Syntax::Plain, "let answer = 42;\n", far()).lines,
        vec![Vec::new()]
    );

    let long_line = "(".repeat(100_000);
    let texts = [
        "",
        "\n\n",
        "\0\u{1b}[31m\u{7f}",
        r#"fn (( {{ "unterminated"#,
        long_line.as_str(),
    ];
    let syntaxes = [
        resolve_token("rust"),
        resolve_token("kotlin"),
        resolve_token("helm"),
    ];
    for syntax in &syntaxes {
        for text in texts {
            let lines = highlight(syntax, text, far()).lines;
            assert_eq!(
                lines.len(),
                text.split_inclusive('\n').count(),
                "{syntax:?} {:?}",
                text.get(..20)
            );
        }
    }
}

/// Every tree-house-tier row's queries compile against its grammar through
/// `LanguageConfig::new`, `; inherits:` resolved, so no injection or highlight silently loses
/// its language.
#[test]
fn every_tree_house_row_compiles() {
    for row in &registry::rows() {
        if matches!(row.engine, Engine::TreeHouse { .. })
            && let Err(err) = languages::build_config(row)
        {
            panic!(
                "{err}: {}",
                std::error::Error::source(&err).map_or_else(String::new, ToString::to_string)
            );
        }
    }
}

/// The registry is one table without contradictions: names, aliases, file names, globs,
/// extensions and interpreters each belong to one row, every injection regex compiles, and
/// every bat syntax a row names exists.
#[test]
fn the_registry_has_no_conflicts() {
    let rows = registry::rows();
    // Every row of the manifest's table is a row of the registry.
    assert_eq!(rows.len(), crate::table::LANGUAGES.len());
    let mut seen = std::collections::HashMap::new();
    for row in &rows {
        let claims = std::iter::once(format!("name {}", row.name))
            .chain(row.aliases.iter().map(|alias| format!("name {alias}")))
            .chain(
                row.detection
                    .filenames
                    .iter()
                    .map(|name| format!("file {name}")),
            )
            .chain(
                row.detection
                    .globs
                    .iter()
                    .map(|glob| format!("glob {glob}")),
            )
            .chain(
                row.detection
                    .extensions
                    .iter()
                    .map(|ext| format!("extension {ext}")),
            )
            .chain(
                row.detection
                    .shebangs
                    .iter()
                    .map(|name| format!("shebang {name}")),
            );
        for claim in claims {
            if let Some(other) = seen.insert(claim.clone(), row.name) {
                panic!("{claim} belongs to {other} and {}", row.name);
            }
        }
    }
    for row in &rows {
        if let Some(regex) = row.injection_regex {
            assert!(
                regex::Regex::new(&format!("(?i)^(?:{regex})$")).is_ok(),
                "{}'s injection regex compiles",
                row.name
            );
        }
        if let Engine::Bat { syntax } = row.engine {
            assert!(bat::by_name(syntax).is_some(), "bat has {syntax}");
        }
    }
}

/// Every tree-house row's queries are embedded: its directory has Helix's highlights at least.
#[test]
fn every_tree_house_rows_queries_are_embedded() {
    for row in &registry::rows() {
        let Engine::TreeHouse { queries, .. } = row.engine else {
            continue;
        };
        assert!(
            !registry::query_text(queries, registry::QueryKind::Highlights).is_empty(),
            "{}'s queries {queries} have highlights",
            row.name
        );
    }
}

/// Every `; inherits:` line of an embedded query names a directory that is embedded too, as
/// `tree_house::read_query` asks for it, so no query silently loses what it inherits.
#[test]
fn every_inherits_line_resolves() {
    let embedded = |directory: &str| {
        crate::table::QUERIES
            .iter()
            .any(|query| query.directory == directory)
    };
    let mut inherited = 0;
    for query in crate::table::QUERIES {
        tree_house::read_query(query.directory, |directory| {
            if directory == query.directory {
                return query.text.to_owned();
            }
            inherited += 1;
            assert!(
                embedded(directory),
                "{}'s {:?} inherits {directory}, which is not embedded",
                query.directory,
                query.kind
            );
            registry::query_text(directory, query.kind).to_owned()
        });
    }
    // TypeScript, TSX and JavaScript inherit from `ecma`, `_typescript` and `_jsx`, so a reader
    // that saw no `; inherits:` line at all would be the one broken here.
    assert!(inherited > 0, "some query inherits");
}

/// Rust: keywords, functions, types, strings with escapes, numbers, comments, attributes and
/// macros, and a parameter used in the body takes the parameter's tone through locals.
#[test]
fn rust_tokens() {
    let text = indoc! {r#"
        // note
        #[derive(Debug)]
        pub fn apply(x: u32, name: &str) -> String {
            let s = "a\n";
            let c = 'c';
            println!("{name}");
            self.total + x + 42
        }
    "#};
    expect_tones(
        "lib.rs",
        text,
        &tree("rust"),
        &[
            ("// note", Tone::Comment),
            ("#[⟨derive⟩", Tone::Special),
            ("derive(⟨Debug⟩", Tone::Type),
            ("pub", Tone::Keyword),
            ("pub ⟨fn⟩", Tone::Keyword),
            ("apply", Tone::Function),
            ("apply(⟨x⟩", Tone::Parameter),
            ("u32", Tone::Type),
            ("String", Tone::Type),
            ("let ⟨s⟩", Tone::Plain),
            (r#""a"#, Tone::String),
            (r"\n", Tone::Escape),
            ("'c'", Tone::String),
            ("println!", Tone::Function),
            ("self", Tone::Special),
            ("self.⟨total⟩", Tone::Property),
            ("total + ⟨x⟩", Tone::Parameter),
            ("42", Tone::Constant),
            ("->", Tone::Operator),
        ],
    );
}

/// Python: a parameter used in the body is a parameter, a class name a type.
#[test]
fn python_tokens() {
    let text = indoc! {r#"
        import os
        def scale(value, by=2):
            """Doc."""
            return value * by  # times
        class Parser:
            pass
    "#};
    expect_tones(
        "tools.py",
        text,
        &tree("python"),
        &[
            ("import", Tone::Keyword),
            ("import ⟨os⟩", Tone::Plain),
            ("def", Tone::Keyword),
            ("scale", Tone::Function),
            ("scale(⟨value⟩", Tone::Parameter),
            ("by=⟨2⟩", Tone::Constant),
            (r#""""Doc.""""#, Tone::String),
            ("return ⟨value⟩", Tone::Parameter),
            ("value * ⟨by⟩", Tone::Parameter),
            ("# times", Tone::Comment),
            ("class ⟨Parser⟩", Tone::Type),
        ],
    );
}

/// JavaScript, parsed with the TSX grammar and highlighted with TSX's queries: JSX tags and
/// attributes, a template's interpolation, and a parameter in the body.
#[test]
fn javascript_tokens() {
    let text = indoc! {r#"
        import x from 'y';
        function inc(a) { return a + 1; }
        const el = <div className="a">{a}</div>;
        this.b = `t${a}`;
    "#};
    expect_tones(
        "app.jsx",
        text,
        &tree("javascript"),
        &[
            ("import", Tone::Keyword),
            ("'y'", Tone::String),
            ("inc", Tone::Function),
            ("inc(⟨a⟩", Tone::Parameter),
            ("return ⟨a⟩", Tone::Parameter),
            ("<⟨div⟩", Tone::Tag),
            ("className", Tone::Attribute),
            ("this", Tone::Special),
            ("`t", Tone::String),
            ("`t⟨${⟩", Tone::Punctuation),
        ],
    );
}

/// TypeScript: interfaces, built-in types and a parameter in the body.
#[test]
fn typescript_tokens() {
    let text = indoc! {"
        interface Shape { area: number }
        function show(p: string): void { console.log(p); }
    "};
    expect_tones(
        "shape.ts",
        text,
        &tree("typescript"),
        &[
            ("interface", Tone::Keyword),
            ("Shape", Tone::Type),
            ("area", Tone::Property),
            ("number", Tone::Type),
            ("show", Tone::Function),
            ("show(⟨p⟩", Tone::Parameter),
            ("log(⟨p⟩", Tone::Parameter),
            ("log", Tone::Function),
        ],
    );
}

/// TSX: a component's parameter in the body and its JSX.
#[test]
fn tsx_tokens() {
    let text = "function Card(props: Props) { return <div>{props.title}</div>; }\n";
    expect_tones(
        "card.tsx",
        text,
        &tree("tsx"),
        &[
            ("function", Tone::Keyword),
            ("Props", Tone::Type),
            ("Card(⟨props⟩", Tone::Parameter),
            ("{⟨props⟩", Tone::Parameter),
            ("title", Tone::Property),
            ("<⟨div⟩", Tone::Tag),
        ],
    );
}

/// Go: a parameter in the body, a package name left plain.
#[test]
fn go_tokens() {
    let text = indoc! {r#"
        package main
        import "fmt"
        func show(count int) string { return fmt.Sprint(count) }
    "#};
    expect_tones(
        "main.go",
        text,
        &tree("go"),
        &[
            ("package", Tone::Keyword),
            (r#""fmt""#, Tone::String),
            ("func", Tone::Keyword),
            ("show", Tone::Function),
            ("show(⟨count⟩", Tone::Parameter),
            ("int", Tone::Type),
            ("return ⟨fmt⟩", Tone::Plain),
            ("Sprint", Tone::Function),
            ("Sprint(⟨count⟩", Tone::Parameter),
        ],
    );
}

/// JSON, which Helix gives no locals: keys, values and constants.
#[test]
fn json_tokens() {
    let text = "{\"name\": \"a\", \"n\": 1, \"ok\": [true, null]}\n";
    expect_tones(
        "package.json",
        text,
        &tree("json"),
        &[
            (r#""name""#, Tone::Property),
            (r#": ⟨"a"⟩"#, Tone::String),
            ("1", Tone::Constant),
            ("true", Tone::Constant),
            ("null", Tone::Constant),
            ("{", Tone::Punctuation),
        ],
    );
}

/// JSON-LD, on JSON's grammar: its `@` keywords stand apart from ordinary keys.
#[test]
fn json_ld_tokens() {
    let text = indoc! {r#"
        {"@context": "https://schema.org", "name": "a"}
    "#};
    expect_tones(
        "site/person.jsonld",
        text,
        &tree("json-ld"),
        &[
            (r#""⟨@context⟩""#, Tone::Keyword),
            (r#""name""#, Tone::Property),
            (r#": ⟨"a"⟩"#, Tone::String),
        ],
    );
}

/// JSON5: unquoted keys, single-quoted strings, comments and trailing commas.
#[test]
fn json5_tokens() {
    let text = indoc! {"
        // c
        {key: 'value', n: 1, ok: true,}
    "};
    expect_tones(
        "config.json5",
        text,
        &tree("json5"),
        &[
            ("// c", Tone::Comment),
            ("key", Tone::Property),
            ("'value'", Tone::String),
            ("1", Tone::Constant),
            ("true", Tone::Constant),
        ],
    );
}

/// TOML, which Helix gives no locals: tables, keys and values.
#[test]
fn toml_tokens() {
    let text = indoc! {r#"
        [package]
        name = "a" # the name
        version = 1
    "#};
    expect_tones(
        "Cargo.toml",
        text,
        &tree("toml"),
        &[
            ("[⟨package⟩", Tone::Type),
            ("name", Tone::Property),
            (r#""a""#, Tone::String),
            ("# the name", Tone::Comment),
            ("version = ⟨1⟩", Tone::Constant),
        ],
    );
}

/// A hellnah policy file reads as TOML whose `when` values are CEL, under a bare or a quoted
/// key and in one-line and multi-line strings of all four kinds, their quotes still TOML's; a
/// basic string with an escape stays a string, and the same text in another TOML file is one too.
#[test]
fn hellnah_policies_highlight_their_when_values_as_cel() {
    let text = indoc! {r#"
        [[rule]]
        name = "no force push"
        when = 'command.name == "git" && "--force" in command.args'

        [[rule]]
        when = """
        size(command.args) > 2"""

        [[rule]]
        "when" = 'read_only'

        [[rule]]
        when = '''
        cwd.matches("^/tmp")'''

        [[rule]]
        when = "int(command.argc) >= 7"

        [[rule]]
        when = "flag(\"--squash\")"
    "#};
    expect_tones(
        "config/hellnah/policy.toml",
        text,
        &tree("hellnah"),
        &[
            ("[[⟨rule⟩", Tone::Type),
            ("⟨when⟩ = '", Tone::Property),
            ("⟨'⟩command", Tone::String),
            ("'⟨command⟩.name", Tone::Type),
            ("command.⟨name⟩", Tone::Property),
            ("⟨==⟩", Tone::Operator),
            (r#"== ⟨"git"⟩"#, Tone::String),
            (r#""--force" ⟨in⟩"#, Tone::Keyword),
            ("⟨size⟩(", Tone::Function),
            ("> ⟨2⟩", Tone::Constant),
            (r#"2⟨"""⟩"#, Tone::String),
            ("'⟨read_only⟩'", Tone::Property),
            ("⟨matches⟩(", Tone::Function),
            (")⟨'''⟩", Tone::String),
            (r#"⟨"⟩int("#, Tone::String),
            ("⟨int⟩(", Tone::Function),
            (">= ⟨7⟩", Tone::Constant),
            ("⟨flag⟩(", Tone::String),
        ],
    );
    expect_tones(
        "config/policy.toml",
        text,
        &tree("toml"),
        &[
            ("'command.⟨name⟩", Tone::String),
            ("⟨size⟩(", Tone::String),
            (">= ⟨7⟩", Tone::String),
        ],
    );
}

/// tmux's configuration takes the tmux grammar: commands are keywords, flags and option names
/// special, formats strings even across a `\` continuation, `|` a key rather than Bash's pipe,
/// and a shell command Bash, but not the condition of `if-shell -F`, a format, while a comment
/// after all of them stays a comment.
#[test]
fn tmux_configuration_highlights_its_commands_and_runs_bash() {
    let text = indoc! {r"
        # Status line: the prefix marker, then the clock.
        set -g status-right '#{?client_prefix,#[reverse] PREFIX #[default],}%H:%M'
        set -g mouse on
        set -g pane-border-format \
          '#{?#{pane_active},#[bold],}#{pane_index} #{pane_current_command}'
        bind | split-window -h
        bind r run-shell 'tmux source-file ~/.tmux.conf && echo reloaded'
        if-shell -F '#{pane_in_mode}' { send-keys q }
        if-shell -t %0 -F '#{pane_dead}' { kill-pane }
        if-shell -F -t %1 '#{pane_at_top}' { resize-pane -U 2 }
        if-shell -b -t %2 'grep -q x y' { clear-history }
        # A comment that says if, then and done stays a comment.
        set -g history-limit 50000
    "};
    expect_tones(
        ".tmux.conf",
        text,
        &tree("tmux"),
        &[
            (
                "# Status line: the prefix marker, then the clock.",
                Tone::Comment,
            ),
            ("⟨set⟩ -g status-right", Tone::Keyword),
            ("set ⟨-g⟩ status-right", Tone::Special),
            ("-g ⟨status-right⟩", Tone::Special),
            (
                "'#{?client_prefix,#[reverse] PREFIX #[default],}%H:%M'",
                Tone::String,
            ),
            ("mouse ⟨on⟩", Tone::String),
            (r"pane-border-format ⟨\⟩", Tone::Plain),
            (
                "'#{?#{pane_active},#[bold],}#{pane_index} #{pane_current_command}'",
                Tone::String,
            ),
            ("bind ⟨|⟩", Tone::String),
            ("⟨split-window⟩", Tone::Keyword),
            ("⟨run-shell⟩", Tone::Keyword),
            ("run-shell ⟨'⟩", Tone::String),
            ("'⟨tmux⟩ source-file", Tone::Function),
            ("⟨&&⟩", Tone::Operator),
            ("⟨echo⟩", Tone::Function),
            ("if-shell ⟨-F⟩", Tone::Special),
            ("'#{pane_in_mode}'", Tone::String),
            ("⟨send-keys⟩", Tone::Keyword),
            ("'#{pane_dead}'", Tone::String),
            ("'#{pane_at_top}'", Tone::String),
            ("'⟨grep⟩ -q", Tone::Function),
            (
                "# A comment that says if, then and done stays a comment.",
                Tone::Comment,
            ),
            ("history-limit ⟨50000⟩", Tone::String),
        ],
    );
}

/// tmux's configuration is found by its file names and by a `.conf` file in a `tmux` folder,
/// ahead of Bash, whose row Helix gives the names, and a fence names it by its row's name.
#[test]
fn tmux_configuration_is_detected() {
    for path in [
        ".tmux.conf",
        "home/.tmux.conf",
        "etc/tmux.conf",
        "home/.config/tmux/tmux.conf",
        "home/.config/tmux/theme.conf",
    ] {
        assert_eq!(resolve(path, "").syntax, tree("tmux"), "{path}");
    }
    assert_eq!(resolve("home/.bashrc", "").syntax, tree("bash"));
    assert_eq!(resolve_token("tmux"), tree("tmux"));
}

/// Bash: an expansion inside a string resets to plain, as Helix's `@none` asks.
#[test]
fn bash_tokens() {
    let text = indoc! {r#"
        #!/bin/bash
        name="$1"
        if [ -z "$name" ]; then echo "hi ${name}"; fi
        greet() { local who=1; return 0; }
    "#};
    expect_tones(
        "run.sh",
        text,
        &tree("bash"),
        &[
            ("#!/bin/bash", Tone::Comment),
            ("if", Tone::Keyword),
            ("-z", Tone::Operator),
            ("echo", Tone::Function),
            (r#""hi "#, Tone::String),
            ("hi ⟨${⟩", Tone::Punctuation),
            ("${⟨name⟩", Tone::Plain),
            ("greet", Tone::Function),
            ("local", Tone::Keyword),
            ("return ⟨0⟩", Tone::Constant),
        ],
    );
}

/// Markdown and its inline grammar: headings, emphasis, strong text, code, links, lists and
/// quotes, and a fence in a tree-house-tier language.
#[test]
fn markdown_tokens() {
    let text = indoc! {"
        # Title

        Some *soft* and **loud** and `code` and [docs](http://x).

        - item
        > quoted

        ```rust
        fn f() {}
        ```
    "};
    expect_tones(
        "README.md",
        text,
        &tree("markdown"),
        &[
            ("# Title", Tone::Heading),
            ("Some", Tone::Plain),
            ("soft", Tone::Emphasis),
            ("loud", Tone::Strong),
            ("`⟨code⟩", Tone::Raw),
            ("[⟨docs⟩", Tone::Link),
            ("http://x", Tone::Link),
            ("- ", Tone::List),
            ("> ⟨quoted⟩", Tone::Quote),
            ("```⟨rust⟩", Tone::Special),
            (
                indoc! {"
                    ```rust
                    ⟨fn⟩"},
                Tone::Keyword,
            ),
            ("fn ⟨f⟩", Tone::Function),
        ],
    );
}

/// YAML: keys, scalars, comments, and a `run:` block scalar injected as Bash.
#[test]
fn yaml_tokens() {
    let text = indoc! {r#"
        # c
        key: value
        list:
          - 1
          - "s"
        run: |
          echo hi
    "#};
    expect_tones(
        "ci.yml",
        text,
        &tree("yaml"),
        &[
            ("# c", Tone::Comment),
            ("key", Tone::Property),
            ("key: ⟨value⟩", Tone::String),
            ("- ⟨1⟩", Tone::Constant),
            (r#""s""#, Tone::String),
            (
                indoc! {"
                    run: |
                      ⟨echo⟩"},
                Tone::Function,
            ),
        ],
    );
}

/// A list or map in brackets may close at its key's indentation, and a key may be longer than 127
/// columns: what follows either is highlighted.
#[test]
fn yaml_highlights_past_closing_brackets_and_long_keys() {
    let long_key = "word ".repeat(40);
    let text = formatdoc! {"
        branches: [
          main,
        ]
        services:
          web: {{
            port: 80,
          }}
          {long_key}: translated
        jobs: 1
    "};
    expect_tones(
        "ci.yml",
        &text,
        &tree("yaml"),
        &[
            ("services", Tone::Property),
            ("port: ⟨80⟩", Tone::Constant),
            (long_key.trim_end(), Tone::Property),
            ("translated", Tone::String),
            ("jobs", Tone::Property),
            ("jobs: ⟨1⟩", Tone::Constant),
        ],
    );
}

/// C, in a header, which is C by default.
#[test]
fn c_tokens() {
    let text = indoc! {"
        #include <stdio.h>
        #define LIMIT 1
        struct Point { int x; };
        int main(int argc, char **argv) {
          return argc + LIMIT; // c
        }
    "};
    expect_tones(
        "point.h",
        text,
        &tree("c"),
        &[
            ("#include", Tone::Keyword),
            ("<stdio.h>", Tone::String),
            ("#define ⟨LIMIT⟩", Tone::Constant),
            ("struct", Tone::Keyword),
            ("Point", Tone::Type),
            ("{ int ⟨x⟩", Tone::Property),
            ("main", Tone::Function),
            ("main(int ⟨argc⟩", Tone::Parameter),
            ("return ⟨argc⟩", Tone::Parameter),
            ("// c", Tone::Comment),
        ],
    );
}

/// Files nested hundreds of levels deep keep their tones from the first line on.
#[test]
fn deeply_nested_files_highlight() {
    let depth = 600;
    let yaml = formatdoc! {"
        key: value
        ---
        {}a
    ", "- ".repeat(depth)};
    let mut lines: Vec<String> = (0..depth)
        .map(|level| format!("{}if x:", " ".repeat(level)))
        .collect();
    lines.push(format!("{}x = f\"{{a}}\"", " ".repeat(depth)));
    let python = lines.join("\n");
    for (path, text, token, tone) in [
        ("deep.yaml", &yaml, "key", Tone::Property),
        ("deep.py", &python, "if", Tone::Keyword),
    ] {
        assert_eq!(
            tones_of(&analyzed(path, text), text, token),
            [tone],
            "{path}"
        );
    }
}

/// A normal C++ file: namespaces, classes, templates and a parameter in the body.
#[test]
fn cpp_tokens() {
    let text = indoc! {"
        #include <vector>
        namespace n { class Box { public: int get(int p) const { return p; } }; }
        template <typename T> T same(T t) { return t; }
    "};
    expect_tones(
        "box.cpp",
        text,
        &tree("cpp"),
        &[
            ("#include", Tone::Keyword),
            ("namespace", Tone::Keyword),
            ("class ⟨Box⟩", Tone::Type),
            ("public", Tone::Keyword),
            ("get", Tone::Function),
            ("get(int ⟨p⟩", Tone::Parameter),
            ("{ return ⟨p⟩", Tone::Parameter),
            (") ⟨const⟩", Tone::Keyword),
            ("template", Tone::Keyword),
            ("typename", Tone::Keyword),
            ("same(T ⟨t⟩", Tone::Parameter),
        ],
    );
}

/// C++26 reflection, which the grammar at Helix's revision parses and Helix's query colors: the
/// `^^` operator and the splice brackets.
#[test]
fn cpp_reflection_is_highlighted() {
    let text = indoc! {"
        constexpr auto r = ^^int;
        using T = [: r :];
        int main() { return 0; }
    "};
    expect_tones(
        "reflect.cpp",
        text,
        &tree("cpp"),
        &[
            ("constexpr", Tone::Keyword),
            ("^^", Tone::Operator),
            ("^^⟨int⟩", Tone::Type),
            ("[:", Tone::Punctuation),
            ("main", Tone::Function),
            ("main() { ⟨return⟩", Tone::Keyword),
        ],
    );
}

/// CSS: selectors, properties and values.
#[test]
fn css_tokens() {
    let text = ".card { color: #fff; margin: 0 auto; }\n";
    expect_tones(
        "site.css",
        text,
        &tree("css"),
        &[
            (".⟨card⟩", Tone::Special),
            ("color", Tone::Property),
            ("#fff", Tone::Escape),
            ("margin: ⟨0⟩", Tone::Constant),
            ("auto", Tone::Constant),
        ],
    );
}

/// HTML, with JavaScript and CSS injected through tree-house-tier rows.
#[test]
fn html_tokens() {
    let text = indoc! {r#"
        <p class="x">Hi</p>
        <script>let a = 1;</script>
        <style>p { color: red; }</style>
    "#};
    expect_tones(
        "index.html",
        text,
        &tree("html"),
        &[
            ("<⟨p⟩", Tone::Tag),
            ("class", Tone::Attribute),
            (r#""x""#, Tone::String),
            (">⟨Hi⟩", Tone::Plain),
            ("<script>⟨let⟩", Tone::Keyword),
            ("color", Tone::Property),
        ],
    );
}

/// A patch: added and removed lines, hunk headers.
#[test]
fn diff_tokens() {
    let text = indoc! {"
        --- a/x
        +++ b/x
        @@ -1 +1 @@
        -old
        +new
    "};
    expect_tones(
        "fix.patch",
        text,
        &tree("diff"),
        &[
            ("--- a/x", Tone::Deleted),
            ("+++ b/x", Tone::Inserted),
            ("@@ -1 +1 @@", Tone::Attribute),
            ("-old", Tone::Deleted),
            ("+new", Tone::Inserted),
        ],
    );
}

/// A Dockerfile under a glob's name, with its shell commands injected as Bash.
#[test]
fn dockerfile_tokens() {
    let text = indoc! {r#"
        FROM alpine:3.20 AS base
        # c
        RUN apk add curl && echo "x"
    "#};
    expect_tones(
        "deploy/Dockerfile.production",
        text,
        &tree("dockerfile"),
        &[
            ("FROM", Tone::Keyword),
            ("AS", Tone::Keyword),
            ("# c", Tone::Comment),
            ("RUN", Tone::Keyword),
            ("RUN ⟨apk⟩", Tone::Function),
            ("&&", Tone::Operator),
            (r#""x""#, Tone::String),
        ],
    );
}

/// A Makefile: variables, targets and recipes.
#[test]
fn make_tokens() {
    let text = indoc! {"
        CC = gcc
        all: main.o
        \t$(CC) -o app main.o
    "};
    expect_tones(
        "Makefile",
        text,
        &tree("make"),
        &[
            ("CC", Tone::Constant),
            ("CC ⟨=⟩", Tone::Operator),
            ("all", Tone::Constant),
            ("$(", Tone::Punctuation),
        ],
    );
}

/// A Justfile: settings, recipes and their dependencies, and recipe lines injected as Bash
/// by default; a `set shell` leaves them plain, since its quoted name is not a language.
#[test]
fn just_tokens() {
    let text = indoc! {r#"
        set dotenv-load
        # Builds it.
        build target: lint
            echo "{{target}}"
    "#};
    expect_tones(
        "justfile",
        text,
        &tree("just"),
        &[
            ("set", Tone::Keyword),
            ("# Builds it.", Tone::Comment),
            ("build", Tone::Function),
            ("build ⟨target⟩", Tone::Parameter),
            ("lint", Tone::Function),
            ("echo", Tone::Function),
            ("{{", Tone::Punctuation),
        ],
    );
    // A quoted shell name is not a language, so the recipes are not injected as any shell.
    let text = indoc! {r#"
        set shell := ["bash", "-c"]
        build:
            test -f x; and echo hi
    "#};
    expect_tones(
        "justfile",
        text,
        &tree("just"),
        &[
            (r#""bash""#, Tone::String),
            ("test", Tone::Plain),
            ("⟨and⟩ echo", Tone::Plain),
            ("echo", Tone::Plain),
        ],
    );
}

/// Lua: a parameter in the body.
#[test]
fn lua_tokens() {
    let text = indoc! {r#"
        local function inc(x) return x + 1 end -- c
        print("s")
    "#};
    expect_tones(
        "init.lua",
        text,
        &tree("lua"),
        &[
            ("local", Tone::Keyword),
            ("inc", Tone::Function),
            ("inc(⟨x⟩", Tone::Parameter),
            ("return ⟨x⟩", Tone::Parameter),
            ("1 ⟨end⟩", Tone::Keyword),
            ("-- c", Tone::Comment),
            (r#""s""#, Tone::String),
        ],
    );
}

/// Ruby: interpolation, symbols and a parameter in the body.
#[test]
fn ruby_tokens() {
    let text = indoc! {r##"
        class Greeter
          def greet(who)
            puts "#{who}"
            :done
          end
        end
    "##};
    expect_tones(
        "Rakefile",
        text,
        &tree("ruby"),
        &[
            ("class", Tone::Keyword),
            ("def", Tone::Keyword),
            ("greet", Tone::Function),
            ("greet(⟨who⟩", Tone::Parameter),
            ("puts", Tone::Function),
            ("#{⟨who⟩", Tone::Parameter),
            (":done", Tone::Constant),
        ],
    );
}

/// Java: a parameter in the body; the declaration itself has no pattern in Helix's query.
#[test]
fn java_tokens() {
    let text = indoc! {"
        public class Counter { int inc(int p) { return p + 1; } // c
        }
    "};
    expect_tones(
        "Counter.java",
        text,
        &tree("java"),
        &[
            ("public", Tone::Keyword),
            ("class ⟨Counter⟩", Tone::Type),
            ("inc", Tone::Function),
            ("int", Tone::Type),
            ("inc(int ⟨p⟩", Tone::Plain),
            ("return ⟨p⟩", Tone::Parameter),
            ("// c", Tone::Comment),
        ],
    );
}

/// PowerShell, class and enum declarations included: at the revision Helix pins, the grammar
/// has the `class` and `enum` keywords Helix's query colors.
#[test]
fn powershell_tokens() {
    let text = indoc! {"
        function Get-Item($p) { return $p }
        class Point { [int]$X }
        enum Color { Red }
        # c
    "};
    expect_tones(
        "build.ps1",
        text,
        &tree("powershell"),
        &[
            ("function", Tone::Keyword),
            ("Get-Item", Tone::Function),
            ("return", Tone::Keyword),
            ("class", Tone::Keyword),
            ("class ⟨Point⟩", Tone::Plain),
            ("[⟨int⟩", Tone::Type),
            ("enum", Tone::Keyword),
            ("enum ⟨Color⟩", Tone::Plain),
            ("# c", Tone::Comment),
        ],
    );
}

/// SQL starts in the bat tier through its registry row.
#[test]
fn sql_tokens() {
    let text = "SELECT a, 'x' FROM t WHERE b = 1; -- c\n";
    expect_tones(
        "query.sql",
        text,
        &bat("SQL"),
        &[
            ("SELECT", Tone::Keyword),
            ("SELECT ⟨a⟩", Tone::Plain),
            ("'x'", Tone::String),
            ("WHERE", Tone::Keyword),
            ("b = ⟨1⟩", Tone::Constant),
            ("-- c", Tone::Comment),
        ],
    );
}

/// HCL is in the bat tier through its registry row, as bat's Terraform syntax, Nomad's job
/// files included.
#[test]
fn hcl_tokens() {
    let text = indoc! {r#"
        job "web" {
          count = 2 # c
        }
    "#};
    expect_tones(
        "deploy/web.nomad",
        text,
        &bat("Terraform"),
        &[
            ("job", Tone::Type),
            (r#""web""#, Tone::String),
            ("count", Tone::Plain),
            ("2", Tone::Constant),
            ("# c", Tone::Comment),
        ],
    );
}

/// Kotlin, which only bat knows, found by its extension.
#[test]
fn kotlin_tokens() {
    let text = indoc! {r#"
        fun main() {
          val s = "x" // c
        }
    "#};
    expect_tones(
        "Main.kt",
        text,
        &bat("Kotlin"),
        &[
            ("fun", Tone::Keyword),
            ("main", Tone::Function),
            ("val", Tone::Keyword),
            ("val ⟨s⟩", Tone::Plain),
            (r#""x""#, Tone::String),
            ("// c", Tone::Comment),
        ],
    );
}

/// A `CMakeLists.txt`, a Makefile alternative only bat knows, found by its whole file name.
#[test]
fn cmake_tokens() {
    let text = indoc! {"
        cmake_minimum_required(VERSION 3.10)
        project(App)
    "};
    expect_tones(
        "CMakeLists.txt",
        text,
        &bat("CMake"),
        &[
            ("cmake_minimum_required", Tone::Function),
            ("VERSION", Tone::Parameter),
            ("project", Tone::Function),
            ("(", Tone::Punctuation),
        ],
    );
}

/// Detection by precedence: a file name beats a glob and a glob an extension, in the registry
/// and then in bat, and only a path neither knows looks at a `#!` line, the registry's
/// interpreters before bat's first lines.
#[test]
fn detection_follows_its_precedence() {
    let syntax = |path: &str, text: &str| resolve(path, text).syntax;
    // A glob over an extension, at any depth
    assert_eq!(syntax("Dockerfile.production", ""), tree("dockerfile"));
    assert_eq!(syntax("ops/Dockerfile.json", "{}"), tree("dockerfile"));
    // File names over extensions
    assert_eq!(syntax("Cargo.lock", ""), tree("toml"));
    assert_eq!(syntax("web/yarn.lock", ""), tree("yaml"));
    assert_eq!(syntax("Berksfile.lock", ""), tree("ruby"));
    // `.h` is C, `.hpp` and `.H` C++: extensions are case-sensitive
    assert_eq!(syntax("src/point.h", ""), tree("c"));
    assert_eq!(syntax("src/.h.in", ""), tree("c"));
    assert_eq!(syntax("src/point.hpp", ""), tree("cpp"));
    assert_eq!(syntax("src/point.H", ""), tree("cpp"));
    // The longest extension first
    assert_eq!(syntax("app.js.map", ""), tree("json"));
    assert_eq!(syntax("types.d.ts", ""), tree("typescript"));
    // An extension over a contradicting `#!` line, in either tier: a launcher's shell does not
    // make a Ruby or Perl script Bash
    assert_eq!(syntax("build.sh", "#!/usr/bin/env python3\n"), tree("bash"));
    assert_eq!(syntax("tools/notify.rb", "#!/bin/sh\n"), tree("ruby"));
    assert_eq!(syntax("tools/report.pl", "#!/bin/sh\n"), bat("Perl"));
    // `#!` lines, `env -S` and versions included
    assert_eq!(syntax("tools/run", "#!/bin/sh\n"), tree("bash"));
    assert_eq!(
        syntax("tools/serve", "#!/usr/bin/env -S deno run -A\n"),
        tree("typescript")
    );
    assert_eq!(
        syntax("tools/check", "#!/usr/bin/python3.12\n"),
        tree("python")
    );
    // bat's own detection for what no row covers: names, extensions, then first lines
    assert_eq!(syntax("Main.kt", ""), bat("Kotlin"));
    assert_eq!(syntax("tools/report", "#!/usr/bin/env perl\n"), bat("Perl"));
    // Plain text is no highlighting
    assert_eq!(syntax("notes.txt", "fn f() {}\n"), Syntax::Plain);
    assert_eq!(syntax("LICENSE", "MIT\n"), Syntax::Plain);
}

/// JSON with comments is its own language, by Helix's detection and cr's `.eslintrc.json`,
/// while other JSON, an unrelated `settings.json` among it, stays JSON.
#[test]
fn json_with_comments_is_detected_apart_from_json() {
    let syntax = |path: &str| resolve(path, "{}").syntax;
    for path in [
        "config/app.jsonc",
        "bun.lock",
        "web/tsconfig.json",
        "web/jsconfig.json",
        "web/.eslintrc.json",
        ".vscode/settings.json",
    ] {
        assert_eq!(syntax(path), tree("jsonc"), "{path}");
    }
    for path in ["config/settings.json", "web/package.json"] {
        assert_eq!(syntax(path), tree("json"), "{path}");
    }
}

/// JSON-LD, JSON5, Justfiles under every name Helix gives them, and HCL, Nomad's job files
/// among it, are each found by their row's detection.
#[test]
fn json_variants_justfiles_and_hcl_are_detected() {
    let syntax = |path: &str| resolve(path, "").syntax;
    assert_eq!(syntax("site/person.jsonld"), tree("json-ld"));
    assert_eq!(syntax("config/app.json5"), tree("json5"));
    for path in [
        "justfile",
        "Justfile",
        "tools/.justfile",
        "tools/.Justfile",
        "tools/release.just",
    ] {
        assert_eq!(syntax(path), tree("just"), "{path}");
    }
    for path in ["deploy/web.nomad", "infra/main.tf", "infra/vars.hcl"] {
        assert_eq!(syntax(path), bat("Terraform"), "{path}");
    }
}

/// The same content under two names resolves, and highlights, as each name's language.
#[test]
fn identical_content_highlights_by_its_name() {
    let text = indoc! {"
        # heading
        echo hi
    "};
    let as_script = analyzed("notes.sh", text);
    let as_markdown = analyzed("notes.md", text);
    assert_eq!(tone_at(&as_script, 0, 0), Tone::Comment);
    assert_eq!(tone_at(&as_script, 1, 0), Tone::Function);
    assert_eq!(tone_at(&as_markdown, 0, 0), Tone::Heading);
    assert_eq!(tone_at(&as_markdown, 1, 0), Tone::Plain);
}

/// A Windows path resolves as the same path with `/` does, in every rule that names a folder.
#[test]
fn backslashes_separate_folders_as_slashes_do() {
    for path in [
        "chart/templates/web.yaml",
        ".vscode/settings.json",
        "home/.chezmoitemplates/models.yaml",
        "home/dot_vscode/settings.json.tmpl",
    ] {
        let native = path.replace('/', r"\");
        assert_eq!(resolve(&native, ""), resolve(path, ""), "{path}");
        assert_eq!(is_template(&native), is_template(path), "{path}");
    }
}

/// CRLF line ends change no tone, in either tier: not after a line continued with `\`, inside a
/// here-string, or in a fence.
#[test]
fn crlf_line_ends_highlight_as_lf_ones_do() {
    let texts = [
        (
            "Dockerfile",
            indoc! {r"
                FROM debian:13
                RUN apt-get update && \
                    apt-get install -y curl
                COPY . /app
            "},
        ),
        (
            "greet.ps1",
            indoc! {r#"
                $text = @"
                hello $name
                "@
                Write-Host $text
            "#},
        ),
        (
            "greet.lua",
            indoc! {r#"
                local text = "hello \
                world"
                print(text)
            "#},
        ),
        (
            "Main.kt",
            indoc! {r#"
                fun main() {
                    println("hello") // c
                }
            "#},
        ),
        (
            "README.md",
            indoc! {"
                # Title
                ```kotlin
                val answer = 42 // c
                ```
            "},
        ),
    ];
    for (path, text) in texts {
        let crlf = text.replace('\n', "\r\n");
        assert_eq!(analyzed(path, &crlf), analyzed(path, text), "{path}");
    }
}

/// Offsets are bytes through multibyte text and CRLF line ends, which never get a tone.
#[test]
fn multibyte_text_and_crlf_keep_their_offsets() {
    // CRLF line ends, which indoc keeps.
    let text = indoc! {"
        fn a() {}\r
        // é ünï\r
        let s = \"ß\";\r
    "};
    let syntax = analyzed("lib.rs", text);
    assert_eq!(syntax.len(), 3);
    assert_eq!(
        line_of(&syntax, 1),
        &[(0.."// é ünï".len(), Tone::Comment)],
        r"the comment ends before its \r"
    );
    let string = "let s = ".len();
    assert_eq!(
        line_of(&syntax, 2)
            .iter()
            .find(|(range, _)| range.start == string),
        Some(&(string..string + r#""ß""#.len(), Tone::String))
    );
}

/// A Kotlin fence in Markdown goes to bat, whose tones, plain ones included, replace the
/// fence's raw-code tone over exactly its content.
#[test]
fn a_bat_fence_is_highlighted_by_bat() {
    let text = indoc! {r#"
        ```kotlin
        fun main() { val s = "x" }
        ```
    "#};
    expect_tones(
        "README.md",
        text,
        &tree("markdown"),
        &[
            ("```", Tone::Punctuation),
            ("fun", Tone::Keyword),
            ("fun ⟨main⟩", Tone::Function),
            ("val ⟨s⟩", Tone::Plain),
            (r#""x""#, Tone::String),
        ],
    );
}

/// Two fences are two inputs to bat: a string left open in the first ends with it, and the
/// second starts fresh.
#[test]
fn independent_fences_do_not_leak_into_each_other() {
    let text = indoc! {r#"
        ```kotlin
        val a = "open
        ```

        ```kotlin
        val b = 1
        ```
    "#};
    expect_tones(
        "two.md",
        text,
        &tree("markdown"),
        &[
            (r#""open"#, Tone::String),
            (
                indoc! {"
                    open
                    ⟨```⟩"},
                Tone::Punctuation,
            ),
            ("⟨val⟩ b", Tone::Keyword),
            ("val ⟨b⟩", Tone::Plain),
            ("b = ⟨1⟩", Tone::Constant),
        ],
    );
}

/// An injection inside an injected host reaches bat: GraphQL in a Ruby heredoc in a Markdown
/// fence, and SQL through its bat-tier row.
#[test]
fn an_injected_host_bridges_to_bat() {
    let text = indoc! {"
        ```ruby
        q = <<~GQL
          query { user(id: 1) { name } }
        GQL
        s = <<~SQL
          SELECT 1
        SQL
        ```
    "};
    expect_tones(
        "doc.md",
        text,
        &tree("markdown"),
        &[
            ("<<~GQL", Tone::String),
            ("query", Tone::Keyword),
            ("query { ⟨user⟩", Tone::Plain),
            ("id: ⟨1⟩", Tone::Constant),
            ("SELECT", Tone::Keyword),
        ],
    );
}

/// The rows, with `name` moved to the bat tier as the bat syntax `syntax`.
fn demoted(name: &str, syntax: &'static str) -> Languages {
    let rows: Vec<Row> = registry::rows()
        .into_iter()
        .map(|mut row| {
            if row.name == name {
                row.engine = Engine::Bat { syntax };
            }
            row
        })
        .collect();
    Languages::new(rows)
}

/// Demoting a language keeps both its files and its fences highlighted: files by its row's
/// detection, now naming a bat syntax, and fences through the bridge.
#[test]
fn a_demoted_language_stays_highlighted_in_files_and_fences() {
    let fence = indoc! {r#"
        ```ruby
        def greet(who) = puts("hi")
        ```
    "#};
    let file = "def greet(who) = puts(\"hi\")\n";
    let demoted = demoted("ruby", "Ruby");
    for (languages, expected) in [
        (Languages::standard(), tree("ruby")),
        (&demoted, bat("Ruby")),
    ] {
        // Detection stays the row's, by extension and by file name.
        let resolved = resolve_in(languages, "lib/greeter.rb", file);
        assert_eq!(resolved.syntax, expected);
        assert_eq!(resolve_in(languages, "Gemfile", file).syntax, expected);
        // The file and the fence both highlight.
        let highlighted = highlight_in(languages, &resolved.syntax, file, far()).lines;
        assert_eq!(tone_at(&highlighted, 0, 0), Tone::Keyword, "{expected:?}");
        let markdown = resolve_in(languages, "README.md", fence);
        let highlighted = highlight_in(languages, &markdown.syntax, fence, far()).lines;
        let fenced = indoc! {"
            ```ruby
            ⟨def⟩"};
        for (marked, tone) in [(fenced, Tone::Keyword), (r#""hi""#, Tone::String)] {
            assert_eq!(
                tones_of(&highlighted, fence, marked),
                vec![tone],
                "{expected:?}: {marked}"
            );
        }
    }
}

/// A line up to the limit goes to syntect; one byte more makes the whole input plain, even
/// where an earlier line opened a string that a skip would have carried past it.
#[test]
fn bat_keeps_to_its_line_limit() {
    let near = format!("val s = \"{}\"\n", "x".repeat(bat::MAX_LINE_BYTES - 10));
    assert_eq!(near.trim_end().len(), bat::MAX_LINE_BYTES);
    let syntax = analyzed("Long.kt", &near);
    assert_eq!(tone_at(&syntax, 0, 0), Tone::Keyword, "a line at the limit");

    let over = formatdoc! {r#"
        val a = 1
        val text = """{}
        val b = 2
    "#, "x".repeat(bat::MAX_LINE_BYTES)};
    let syntax = analyzed("Over.kt", &over);
    assert!(
        syntax.iter().all(Vec::is_empty),
        "the whole input stays plain"
    );

    // The same in a fence: that fence stays plain, and the next one does not.
    let fenced = formatdoc! {"
        ```kotlin
        {over}```

        ```kotlin
        val c = 3
        ```
    "};
    let syntax = analyzed("doc.md", &fenced);
    assert_eq!(
        tone_at(&syntax, 1, 0),
        Tone::Plain,
        "the long fence is plain"
    );
    assert_eq!(tone_at(&syntax, 7, 0), Tone::Keyword, "the next fence");
}

/// Many fences, in both tiers, all highlight, each from its own start.
#[test]
fn many_fences_highlight() {
    let text: String = (0..150)
        .map(|index| {
            formatdoc! {r#"
                ```kotlin
                val k{index} = "a"
                ```

                ```rust
                let r{index} = 1;
                ```

            "#}
        })
        .collect();
    let resolved = resolve("many.md", &text);
    let syntax = highlight_in(Languages::standard(), &resolved.syntax, &text, far()).lines;
    for (number, line) in text.lines().enumerate() {
        if line.starts_with("val ") || line.starts_with("let ") {
            assert_eq!(tone_at(&syntax, number, 0), Tone::Keyword, "line {number}");
        }
    }
}

/// Malformed input never fails: what parses keeps its tones.
#[test]
fn malformed_input_still_highlights() {
    let broken = indoc! {r#"
        fn f( {
          let = "
        }}}
    "#};
    let syntax = analyzed("broken.rs", broken);
    assert_eq!(tone_at(&syntax, 0, 0), Tone::Keyword);
    let fences = indoc! {r#"
        ```rust
        fn (
        ```kotlin
        """
        ~~~
        ```
    "#};
    let syntax = analyzed("broken.md", fences);
    assert_eq!(syntax.len(), fences.lines().count());
    let controls = "\u{1}fn\u{7f}\n";
    assert_eq!(analyzed("odd.rs", controls).len(), 1);
}

/// A quoted name is not the language it quotes: a C++ raw string whose delimiter is `'sql'`
/// stays a C++ string, and a Markdown fence labelled `'sql'` is not SQL.
#[test]
fn quoted_injection_names_are_not_languages() {
    expect_tones(
        "query.cpp",
        indoc! {r#"
            auto q = R"'sql'(select 1)'sql'";
        "#},
        &tree("cpp"),
        &[("(⟨select 1⟩)", Tone::String)],
    );
    expect_tones(
        "README.md",
        indoc! {"
            ```'sql'
            select 1
            ```
        "},
        &tree("markdown"),
        &[("select 1", Tone::Raw)],
    );
}

/// A deeply nested file, such as a notebook of 100,000 nested arrays, highlights on a thread
/// with a 2 MiB stack without overflowing it.
///
/// It runs under a deadline of two seconds, since highlighting a file this deep in full takes
/// minutes in a debug build.
/// The parse takes well under half a second of it, so the key before the arrays is highlighted
/// as JSON's, which shows the text went through the grammar rather than staying plain.
#[test]
fn deep_nesting_highlights_without_overflowing_the_stack() {
    let depth = 100_000;
    let text = format!(r#"{{"cells": {}{}}}"#, "[".repeat(depth), "]".repeat(depth));
    let (syntax, lines) = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let resolved = resolve("deep.ipynb", &text);
            let lines = highlight(
                &resolved.syntax,
                &text,
                Deadline::after(Duration::from_secs(2)),
            )
            .lines;
            (resolved.syntax, lines)
        })
        .unwrap()
        .join()
        .expect("highlighting returns instead of overflowing the stack");
    assert_eq!(syntax, tree("json"));
    // The key `"cells"` is bytes 1 to 8 of the one line.
    assert_eq!(tone_at(&lines, 0, 2), Tone::Property);
}

/// A deadline whose CPU time is spent leaves every tier plain, and the result says it ran out.
#[test]
fn a_spent_budget_leaves_the_text_plain() {
    let spent = Deadline::after(Duration::ZERO);
    let languages = Languages::standard();
    for (path, text) in [
        ("lib.rs", "fn f() {}\n"),
        ("Main.kt", "fun main() {}\n"),
        (
            "README.md",
            indoc! {"
                # Title
                ```kotlin
                fun f() {}
                ```
            "},
        ),
    ] {
        let resolved = resolve_in(languages, path, text);
        let highlighted = highlight_in(languages, &resolved.syntax, text, spent);
        assert!(
            highlighted.lines.iter().all(Vec::is_empty),
            "{path} stays plain: {highlighted:?}"
        );
        assert!(highlighted.out_of_time, "{path} ran out");
    }
}

/// An empty text has nothing to cut short, so it completes in every tier even once the
/// deadline has run out.
#[test]
fn an_empty_text_completes_on_a_spent_budget() {
    for syntax in [tree("rust"), tree("markdown"), bat("Kotlin")] {
        let highlighted = highlight(&syntax, "", Deadline::after(Duration::ZERO));
        assert!(!highlighted.out_of_time, "{syntax:?}");
    }
}

/// A deadline counts the thread's CPU time, not wall time: one that a sleep outlasts has not
/// run out, so a busy machine that keeps the thread waiting never leaves the text plain.
#[test]
fn wall_time_does_not_spend_the_budget() {
    let text = "fn apply(x: u32) -> u32 { x + 1 }\n";
    // Highlighting once first loads the languages, which takes more than the budget below in a
    // debug build.
    assert!(!highlight(&tree("rust"), text, far()).out_of_time);
    let deadline = Deadline::after(Duration::from_millis(100));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!deadline.expired());
    let highlighted = highlight(&tree("rust"), text, deadline);
    assert!(!highlighted.out_of_time);
    assert_eq!(tone_at(&highlighted.lines, 0, 0), Tone::Keyword);
}

/// A budget too small for a large file stops highlighting part of the way through: the result
/// says it ran out, and keeps the lines it finished.
#[test]
fn a_tiny_budget_reports_the_stop_and_keeps_what_it_finished() {
    // syntect highlights line by line, so it has finished the first lines when the time runs out.
    // Highlighting a line first loads the syntaxes, which takes more than the budget below.
    let line = "fun main() { val answer = 42 }\n";
    assert!(!highlight(&bat("Kotlin"), line, far()).out_of_time);
    let text = line.repeat(50_000);
    let highlighted = highlight(
        &bat("Kotlin"),
        &text,
        Deadline::after(Duration::from_millis(50)),
    );
    assert!(highlighted.out_of_time);
    assert_eq!(tone_at(&highlighted.lines, 0, 0), Tone::Keyword);
    assert_eq!(line_of(&highlighted.lines, 49_999), &[]);

    // tree-house's parse is all or nothing, so a file it cannot parse in time stays plain.
    let unit = "pub fn apply(x: u32) -> u32 { x.checked_mul(100).unwrap_or(0) }\n";
    let text = unit.repeat(20_000);
    let highlighted = highlight(
        &tree("rust"),
        &text,
        Deadline::after(Duration::from_millis(1)),
    );
    assert!(highlighted.out_of_time);
    assert!(highlighted.lines.iter().all(Vec::is_empty));
}

/// Cancelling stops highlighting at once: a run cancelled in the middle of a file returns in a
/// small part of the time a whole run takes, and does not count as one that ran out of time.
#[test]
fn cancellation_stays_prompt() {
    let unit = "pub fn apply(x: u32) -> u32 { x.checked_mul(100).unwrap_or(0) }\n";
    let text = unit.repeat(5_000);
    // Loading the languages once per process takes far longer than stopping, and no cancel can
    // cut it short, so a first run loads them before the whole run is timed.
    assert!(!highlight(&tree("rust"), unit, far()).out_of_time);
    let started = Instant::now();
    assert!(!highlight(&tree("rust"), &text, far()).out_of_time);
    let whole = started.elapsed();

    let cancel = std::sync::atomic::AtomicBool::new(false);
    let (highlighted, after_cancel) = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            // The deadline counts the CPU time of the thread that creates it, so the worker does.
            let deadline = Deadline::after(Duration::from_secs(600)).cancelled_by(Some(&cancel));
            let highlighted = highlight(&tree("rust"), &text, deadline);
            (highlighted, Instant::now())
        });
        std::thread::sleep(whole / 4);
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        let cancelled = Instant::now();
        let (highlighted, returned) = worker.join().unwrap();
        (highlighted, returned.saturating_duration_since(cancelled))
    });
    assert!(
        after_cancel < whole / 10,
        "{after_cancel:?} after the cancel, of {whole:?} for a whole run"
    );
    assert_eq!(
        line_of(&highlighted.lines, 4_999),
        &[],
        "the cancel cut the run short"
    );
    assert!(!highlighted.out_of_time);
}

/// The parse of `text` as the tree-house-tier row `name`, with all the time it needs.
fn parsed(name: &str, text: &str) -> tree_house::Syntax {
    let languages = Languages::standard();
    let index = languages.by_name(name).unwrap();
    tree_house::Syntax::new(
        ropey::RopeSlice::from(text),
        tree_house::Language::new(u32::try_from(index).unwrap()),
        Duration::from_secs(600),
        languages,
    )
    .unwrap()
}

/// A highlighter cancelled before it starts highlights nothing, and says it stopped.
#[test]
fn a_spent_highlighter_budget_leaves_the_file_plain() {
    let text = "fn apply(x: u32) -> u32 { x + 1 } // done\n";
    let syntax = parsed("rust", text);
    let cancel = std::sync::atomic::AtomicBool::new(true);
    let budget = tree_house::Budget::new(Duration::from_secs(600), Some(&cancel));
    let source = ropey::RopeSlice::from(text);
    let host = tree::host_runs(&syntax, source, Languages::standard(), &budget);
    assert!(host.halted);
    assert_eq!(host.runs, Vec::new());
}

/// The standard languages, counting the configurations a highlighter asks for, as it does for
/// every match it weighs, and setting `cancel` as it asks for the `cancel_at`-th: a point
/// part of the way through that the same text always reaches at the same place.
struct Cancelling<'a> {
    asked: std::cell::Cell<usize>,
    cancel_at: usize,
    cancel: &'a std::sync::atomic::AtomicBool,
}

impl tree_house::LanguageLoader for Cancelling<'_> {
    fn language_for_marker(
        &self,
        marker: tree_house::InjectionLanguageMarker,
    ) -> Option<tree_house::Language> {
        Languages::standard().language_for_marker(marker)
    }

    fn get_config(&self, language: tree_house::Language) -> Option<&tree_house::LanguageConfig> {
        self.asked.set(self.asked.get() + 1);
        if self.asked.get() == self.cancel_at {
            self.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        Languages::standard().get_config(language)
    }
}

/// A highlighter whose budget runs out part of the way through keeps exactly what it had
/// finished: a prefix of the full highlights, the last run perhaps cut short, and nothing
/// after it.
#[test]
fn a_highlighter_out_of_budget_keeps_only_what_it_finished() {
    let unit = indoc! {r#"
        /// Applies one entry.
        pub fn apply(ledger: &mut Ledger, entry: Entry) -> Result<(), Error> {
            let amount = entry.amount.checked_mul(100).ok_or(Error::Overflow)?;
            ledger.total += amount; // "text" 'c' 42
            Ok(())
        }
    "#};
    let text = unit.repeat(20);
    let syntax = parsed("rust", &text);
    let source = ropey::RopeSlice::from(text.as_str());
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let highlight = |cancel_at| {
        let languages = Cancelling {
            asked: std::cell::Cell::new(0),
            cancel_at,
            cancel: &cancel,
        };
        let budget = tree_house::Budget::new(Duration::from_secs(600), Some(&cancel));
        let host = tree::host_runs(&syntax, source, &languages, &budget);
        (host, languages.asked.get())
    };
    let (full, asked) = highlight(0);
    assert!(!full.halted);
    // Cancelled halfway through what the whole highlight asks for.
    let (partial, _) = highlight(asked / 2);
    assert!(partial.halted);
    assert!(!partial.runs.is_empty(), "the cancel came before any run");
    assert!(partial.runs.len() < full.runs.len());
    let (finished, last) = partial.runs.split_at(partial.runs.len() - 1);
    let last = &last[0];
    assert_eq!(finished, &full.runs[..finished.len()]);
    let cut = &full.runs[finished.len()];
    assert_eq!((last.range.start, last.tone), (cut.range.start, cut.tone));
    assert!(last.range.end <= cut.range.end);
}

/// The everyday names highlight.js, Prism and GitHub have for languages bat covers select bat's
/// syntax, and the extensions of illumine's own rows are names too.
#[test]
fn common_fence_names_are_known() {
    for (syntax, names) in [
        (bat("C#"), &["csharp", "c-sharp", "cs", "c#"][..]),
        (bat("F#"), &["fsharp", "fs", "f#"]),
        (
            bat("Objective-C"),
            &["objc", "obj-c", "objectivec", "objective-c"],
        ),
        (
            bat("SQL"),
            &["mysql", "pgsql", "plsql", "postgres", "postgresql", "tsql"],
        ),
        (
            bat("Batch File"),
            &["batch", "bat", "cmd", "dos", "dosbatch"],
        ),
        (bat("Lisp"), &["elisp", "emacs-lisp", "lisp", "scheme"]),
        (bat("VimL"), &["vim", "viml", "vimscript"]),
        (bat("Apache Conf"), &["apache", "apacheconf"]),
        (bat("Fortran (Modern)"), &["fortran", "f90"]),
        (bat("GDScript (Godot Engine)"), &["gdscript"]),
        (
            bat("x86_64 Assembly"),
            &["assembly", "asm", "nasm", "x86asm"],
        ),
        (tree("json-ld"), &["jsonld"]),
        (tree("markdown"), &["mdx"]),
        (tree("gotmpl"), &["tmpl"]),
        (tree("jinja"), &["njk"]),
    ] {
        for name in names {
            assert_eq!(resolve_token(name), syntax, "{name}");
        }
    }
}

/// A fence's name resolves as an injection of that name does: by a row's name, alias or
/// injection regex in its tier, a template row to itself, and else by bat's names.
#[test]
fn fence_names_resolve_as_injections_do() {
    assert_eq!(resolve_token("rust"), tree("rust"));
    assert_eq!(
        resolve_token("py"),
        tree("python"),
        "by the injection regex"
    );
    assert_eq!(
        resolve_token("C++"),
        tree("cpp"),
        "by an alias, ignoring case"
    );
    assert_eq!(resolve_token(" toml "), tree("toml"));
    assert_eq!(
        resolve_token("'sql'"),
        Syntax::Plain,
        "a quoted name is not the language it quotes"
    );
    assert_eq!(resolve_token("jinja"), tree("jinja"));
    assert_eq!(
        resolve_token("sql"),
        bat("SQL"),
        "a bat-tier row names its syntax"
    );
    assert_eq!(resolve_token("kotlin"), bat("Kotlin"));
    assert_eq!(resolve_token("text"), Syntax::Plain);
    assert_eq!(resolve_token("nonsense"), Syntax::Plain);
    // A demoted row resolves to the bat syntax its row names, as its injections do.
    let demoted = demoted("ruby", "Ruby");
    assert_eq!(resolve_token_in(&demoted, "rb"), bat("Ruby"));
}

/// The scopes key is the selected row's linked grammar before its tier picks an engine, so
/// JSON with comments and JSON-LD keep JSON's, hellnah's policies TOML's, Markdown and tmux
/// have their crates', and nothing else has one.
#[test]
fn scopes_name_the_rows_linked_grammar() {
    assert_eq!(resolve("web/tsconfig.json", "{}").scopes, Some("json"));
    assert_eq!(resolve("src/lib.rs", "").scopes, Some("rust"));
    assert_eq!(resolve("web/app.jsx", "").scopes, Some("javascript"));
    assert_eq!(resolve("site/person.jsonld", "{}").scopes, Some("json"));
    assert_eq!(resolve("hellnah/policy.toml", "").scopes, Some("toml"));
    assert_eq!(resolve("README.md", "").scopes, Some("markdown"));
    assert_eq!(resolve(".tmux.conf", "").scopes, Some("tmux"));
    assert_eq!(resolve("build.sh", "").scopes, None, "a fetched grammar");
    assert_eq!(resolve("Main.kt", "").scopes, None, "a bat syntax");
    assert_eq!(resolve("config.json.j2", "{}").scopes, None, "a template");
}
