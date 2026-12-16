<h1 align="center">illumine</h1>

<p align="center">Tree-sitter syntax highlighting as a Rust library.</p>

<p align="center">
    <a href="#install">Install</a> · <a href="#library">Library</a> · <a href="#html">HTML</a> ·
    <a href="#cli">CLI</a> · <a href="#palettes">Palettes</a>
</p>

<p align="center">
    <a href="https://github.com/romnn/illumine/actions/workflows/build.yaml"
        ><img
            alt="build status"
            src="https://img.shields.io/github/actions/workflow/status/romnn/illumine/build.yaml?branch=main&label=build"
    /></a>
    <a href="https://github.com/romnn/illumine/actions/workflows/test.yaml"
        ><img
            alt="test status"
            src="https://img.shields.io/github/actions/workflow/status/romnn/illumine/test.yaml?branch=main&label=test"
    /></a>
    <a href="https://deps.rs/repo/github/romnn/illumine"
        ><img alt="dependency status" src="https://deps.rs/repo/github/romnn/illumine/status.svg"
    /></a>
</p>

<p align="center">
    <br />
    <picture>
        <source
            media="(prefers-color-scheme: light)"
            srcset="https://raw.githubusercontent.com/romnn/illumine/main/docs/screenshots/hero-light.png"
        />
        <img
            width="90%"
            alt="A Rust function highlighted by illumine in the GitHub Dark palette"
            src="https://raw.githubusercontent.com/romnn/illumine/main/docs/screenshots/hero.png"
        />
    </picture>
    <br />
    Rust code highlighted by illumine, in GitHub Light and GitHub Dark.
    <br /><br />
</p>

`illumine` highlights code with tree-sitter grammars and the highlighting queries of
[Helix](https://helix-editor.com) for [the languages below](#languages), and with
[bat's syntaxes](https://github.com/sharkdp/bat) for most others.
It gives each line's spans and the tone of each, which a palette turns into colors.

Good for:

- terminal and graphical interfaces that show code, drawn in a palette's colors;
- HTML, with `illumine-html` and one stylesheet for light and dark mode;
- code inside templates and other code, such as a Helm chart, a Jinja template or a fence inside
  Markdown;
- built static sites and dev-server previews, with the `illumine` CLI.

Not for:

- highlighting in the browser, which a JavaScript highlighter such as [Shiki](https://shiki.style)
  does;
- an editor that highlights as the user types: each call parses the whole text again.

## Install

### As a library

The libraries are not on crates.io yet. Add them as git dependencies:

```toml
[dependencies]
illumine = { git = "https://github.com/romnn/illumine", branch = "main" }
# Only for HTML and CSS
illumine-html = { git = "https://github.com/romnn/illumine", branch = "main" }

# illumine links a fork of the tree-sitter runtime. Cargo reads this section only in the root
# Cargo.toml of the workspace that builds it.
[patch.crates-io]
tree-sitter = { git = "https://github.com/romnn/tree-sitter", branch = "main" }
tree-sitter-language = { git = "https://github.com/romnn/tree-sitter", branch = "main" }
```

A build needs `git`, network access, and a C and a C++ compiler: it fetches the grammars and
queries at pinned revisions and compiles the grammars, which takes a few minutes the first time.

### As a CLI

Pick one:

```bash
# With Homebrew, on macOS and Linux
brew install --cask romnn/tap/illumine

# With mise, from the prebuilt release binaries
mise use -g github:romnn/illumine

# From source, which compiles it and its grammars and takes a few minutes
cargo install --locked --git https://github.com/romnn/illumine illumine-cli
```

## Library

Resolve a language, highlight the text, and color each span with a palette:

```rust
use std::time::Duration;

use illumine::{Deadline, Palette};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "let answer = 42;\n";
    let syntax = illumine::resolve_token("rust");
    let lines = illumine::highlight(&syntax, source, Deadline::after(Duration::from_secs(10)));
    let palette = Palette::named("github-dark").ok_or("no such palette")?;

    // One entry per line: each span is a range in bytes of its line and the tone its text
    // takes; text between spans is plain.
    for (line, spans) in source.split_inclusive('\n').zip(&lines) {
        for (range, tone) in spans {
            let color = palette.color(*tone).unwrap_or(palette.text);
            println!("{color} {:?}", &line[range.clone()]);
        }
    }
    Ok(())
}
// #ff7b72 "let"
// #79c0ff "="
// #79c0ff "42"
// #e6edf3 ";"
```

Plain text gets no span: `answer`, a plain variable, and the spaces between the spans take
`palette.text`.

- **`resolve_token`** takes a name as a Markdown fence writes it, such as `py` or `c++`.
- **`resolve`** takes a file's path and text, and detects templates such as `values.yaml.j2`.
- **The deadline** is a budget for a pathological text: what is not highlighted by then stays
  plain.

[`examples/terminal.rs`](crates/illumine/examples/terminal.rs) prints code in 24-bit color the
same way:

```bash
cargo run -p illumine --example terminal
```

## HTML

`illumine-html` writes the same spans as HTML, and the stylesheet that colors them. In the example
above:

```rust
let html = illumine_html::code(source, &lines);
// <span class="hl-keyword">let</span> answer <span class="hl-operator">=</span> ...
```

- **`code`** wraps each span in `<span class="hl-<tone>">` and escapes the rest, for inside a
  `<code>` element.
- **`shell_session`** writes a [shell session](#shell-sessions), its commands highlighted as Bash.
- **`stylesheet`** colors both for a light and a dark palette, as `illumine css` below writes it.

## CLI

The `illumine` CLI highlights the code blocks of HTML pages that a site generator built, such as
Hugo.

1. Write the stylesheet for a light and a dark palette into the site's assets, and link it from the
   site's head:

    ```bash
    illumine css github-light github-dark > assets/illumine.css
    ```

    Its colors use `light-dark()`, so the page sets `color-scheme` to follow the reader:

    ```css
    :root {
        color-scheme: light dark;
    }
    pre {
        background: var(--code-background);
        color: var(--code-text);
    }
    ```

2. Build the site, then highlight the directory it built into:

    ```bash
    hugo --minify
    illumine build public
    ```

    ```text
    highlighted 2 code blocks in 2 pages
    ```

A block whose language neither the grammars nor bat's syntaxes know keeps its text, and
`illumine build` lists its language as left plain.
Every block illumine highlights gets `data-illumine` on its `<code>`, and a later run leaves it as
it is.

### Live preview

`illumine serve` is a proxy in front of a dev server that highlights every page on its way
through.
Everything else passes through as it arrives, so live reload keeps working, over a WebSocket or an
event stream.
With Hugo, links and live reload point at the proxy:

```bash
hugo server --baseURL http://127.0.0.1:1314/ --appendPort=false --liveReloadPort 1314
illumine serve --upstream http://127.0.0.1:1313 --listen 127.0.0.1:1314
```

Open <http://127.0.0.1:1314>.

## Languages

Highlighted with tree-sitter grammars and Helix's queries: Bash, C, C++, CSS, Diff, Dockerfile,
EJS, ERB, Go, Go templates, Helm, HTML, Java, JavaScript, Jinja, JSON, JSONC, Lua, Make,
Markdown, PowerShell, Python, Ruby, Rust, TOML, TSX, Twig, TypeScript and YAML.
Every other language bat has a syntax for is highlighted with that syntax.

## Shell sessions

A `console` block is a shell session.
A line that starts with `$ ` is a command, highlighted as Bash, and so is each line after one that
ends in `\`; every other line is output:

```console
$ illumine build public
highlighted 2 code blocks in 2 pages
```

The output keeps the colors of the ANSI escape sequences in it, so a block can hold a terminal's
captured output, written with its color forced.
A site generator that must not carry escape bytes in its pages can write each SGR sequence as an
empty `<span data-sgr="1;31"></span>` instead, as
[hugo-recto](https://github.com/romnn/hugo-recto)'s `terminal` shortcode does.
Every escape sequence is taken out of the page.

The 16 base colors are `--ansi-0` to `--ansi-15`, which `illumine css` writes from a light and a
dark terminal theme, `default` unless `--terminal` names others.
`default` is illumine's own theme; no Ghostty theme has this name. Its light variant is Ayu Light
with a deeper red and yellow, so errors and warnings stand out on a light code block, and its dark
variant is GitHub Dark High Contrast.
[ghost-shot](https://github.com/romnn/ghost-shot) has the same `default`, so a README's
screenshots match the site's sessions.
To use other colors, pick any theme of [Ghostty's collection](crates/illumine/terminal-themes.txt)
by its exact name for either mode:

```bash
illumine css github-light github-dark \
    --terminal light="Catppuccin Latte" --terminal dark="Catppuccin Mocha" > assets/illumine.css
```

The other 240 of the 256 colors fall back to xterm's, and truecolor stays as recorded.
A session shows what was printed in order, so capture output without progress bars: a line redrawn
with `\r` shows every frame.
A site changes one color with one line of CSS, such as
`:root { --ansi-240: light-dark(#d0d7de, #484f58); }`.

## Palettes

`Palette::named` takes any of these names, and `illumine css <light> <dark>` any two:

```text
carbon-light      carbonfox         catppuccin-latte  catppuccin-mocha
dayfox            duskfox           github-dark       github-light
nightfox          nordfox           one-dark          one-light
rose-pine         rose-pine-dawn    solarized-light   terafox
tokyonight-night
```

The stylesheet starts with the palettes' sources and licenses, in a `/*!` comment that minifiers
keep.

## License

MIT OR Apache-2.0. The grammars, queries, syntaxes and palettes illumine embeds keep their own
licenses, collected in [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES).
