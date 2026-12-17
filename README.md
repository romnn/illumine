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
            width="60%"
            alt="A Rust function highlighted by `illumine`"
            src="https://raw.githubusercontent.com/romnn/illumine/main/docs/screenshots/hero.png"
        />
    </picture>
    <br />
    A Rust function highlighted by illumine.
    <br /><br />
</p>

`illumine` highlights source code. It parses 35 languages with tree-sitter grammars and
highlighting queries, most of them from [Helix](https://helix-editor.com), and many more with
[bat's syntaxes](https://github.com/sharkdp/bat).
For each line of code, it returns spans: byte ranges tagged with a tone, such as keyword, string
or comment. A palette maps each tone to a color.

Good for:

- terminal UIs and GUIs that show code;
- HTML output, through the `illumine-html` crate;
- templates and embedded languages, such as Helm charts, Jinja templates and code fences in
  Markdown;
- static sites and local dev-server previews, through the `illumine` CLI.

Not for:

- highlighting in the browser: use a JavaScript highlighter such as [Shiki](https://shiki.style);
- editors that highlight on every keystroke: `illumine` parses the whole text each time.

## Install

### As a library

The crates are not on crates.io yet. Add them as git dependencies:

```toml
# Cargo.toml
[dependencies]
# Highlighting
illumine = { git = "https://github.com/romnn/illumine", branch = "main" }

# Optional: HTML and CSS output
illumine-html = { git = "https://github.com/romnn/illumine", branch = "main" }

# illumine needs a fork of the tree-sitter runtime. Cargo reads [patch]
# only in the root Cargo.toml: your workspace's, or your crate's own.
[patch.crates-io.tree-sitter]
git = "https://github.com/romnn/tree-sitter"
branch = "main"

# The grammar interface, from the same fork
[patch.crates-io.tree-sitter-language]
git = "https://github.com/romnn/tree-sitter"
branch = "main"
```

- **Build requirements:** Rust, `git`, network access, and C and C++ compilers. The first build
  downloads the grammars and queries at pinned revisions and compiles the grammars, which takes a
  few minutes. Everything is compiled in, so your program needs nothing at runtime.
- **Third-party notices:** a program that contains `illumine` must ship the licenses of what is
  compiled into it: the grammars, Helix's queries (MPL-2.0), bat's syntaxes, the palettes and the
  terminal themes. `illumine::notices()` returns them, and
  [THIRD-PARTY-NOTICES](THIRD-PARTY-NOTICES) has the same text.

### As a CLI

Pick one:

```bash
# With Homebrew, on macOS and Linux
brew install --cask romnn/tap/illumine

# With mise, from the prebuilt release binaries
mise use -g github:romnn/illumine

# From source, which needs the build requirements above and takes a few minutes
cargo install --locked --git https://github.com/romnn/illumine illumine-cli
```

Each [release](https://github.com/romnn/illumine/releases) has binaries for Linux, macOS and
Windows, on x86-64 and ARM64.

## Library

This program highlights one line of Rust and prints the color of each span:

```rust
use std::time::Duration;

use illumine::{Deadline, Palette};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "let answer = 42;\n";
    let syntax = illumine::resolve_token("rust");
    let deadline = Deadline::after(Duration::from_secs(10));
    let highlighted = illumine::highlight(&syntax, source, deadline);
    let palette = Palette::named("github-dark").ok_or("no such palette")?;

    // One entry per line: each span is a byte range in its line and a tone.
    for (line, spans) in source.split_inclusive('\n').zip(&highlighted.lines) {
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

Text between spans has no tone; in this example, that is `answer` and the spaces. Draw it in
`palette.text`.

- **Choosing the language:** `resolve_token` takes a language name as Markdown fences write it,
  such as `rust`, `py`, `sh` or `yml`. `resolve(path, text)` detects the language from a file's
  path and contents, templates such as `values.yaml.j2` included, and returns a `Resolved` whose
  `syntax` you pass to `highlight`.
- **Unknown languages** are not an error. Their syntax is `Syntax::Plain`, for which `highlight`
  returns no spans.
- **Colors:** `palette.color(tone)` returns the tone's color, `Color { red, green, blue }`, with
  8-bit channels to convert to your toolkit's color type. It returns `None` only for plain text,
  which takes `palette.text`. The palettes are [listed below](#palettes).
- **The deadline** is a budget of CPU time for huge or pathological input, counted on the thread
  that creates it, so a busy machine makes highlighting slower but never plain. Create it on the
  thread that highlights. Once it runs out, the rest of the text stays plain, or all of it, if
  the parse itself did not finish, and `highlighted.out_of_time` is `true`.

In a checkout of this repository,
[`examples/terminal.rs`](crates/illumine/examples/terminal.rs) prints a Rust snippet in 24-bit
color:

```bash
cargo run -p illumine --example terminal
```

## HTML

With `illumine-html`, this program prints the highlighted code as HTML, and writes the stylesheet
that colors it to `illumine.css`:

```rust
use std::time::Duration;

use illumine::{Deadline, Palette, TerminalTheme};
use illumine_html::Pair;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = "let answer = 42;\n";
    let syntax = illumine::resolve_token("rust");
    let deadline = Deadline::after(Duration::from_secs(10));
    let highlighted = illumine::highlight(&syntax, source, deadline);

    let code = illumine_html::code(source, &highlighted.lines);
    println!(r#"<pre><code class="language-rust">{code}</code></pre>"#);

    let css = illumine_html::stylesheet(
        Pair {
            light: Palette::named("github-light").ok_or("no such palette")?,
            dark: Palette::named("github-dark").ok_or("no such palette")?,
        },
        Pair {
            light: TerminalTheme::default_light(),
            dark: TerminalTheme::default_dark(),
        },
    );
    std::fs::write("illumine.css", css)?;
    Ok(())
}
```

- **`code`** returns the code as HTML for inside `<pre><code>`, with all text escaped. Each span
  becomes a `<span>` whose class names its tone, such as `hl-keyword`.
- **`shell_session`** highlights a [shell session](#shell-sessions) from its raw text, escape
  sequences included, without a separate call to `highlight`.
- **`stylesheet`** returns the CSS for those classes, in a light and a dark palette. Its second
  argument sets the colors of shell sessions' output; without shell sessions, the defaults do.

Link the stylesheet from the page, and give `<pre>` its background and text colors. The colors use
CSS's `light-dark()`, so `color-scheme` makes them follow the reader's light or dark mode:

```html
<link rel="stylesheet" href="illumine.css" />
<style>
    :root {
        color-scheme: light dark;
    }
    pre {
        background: var(--code-background);
        color: var(--code-text);
    }
</style>
```

## CLI

The `illumine` CLI highlights code blocks in HTML pages. `illumine build` rewrites a site that your
generator built, and `illumine serve` highlights a dev server's pages while you preview them.

### What your HTML needs

`illumine` highlights each `<code class="language-<name>">` directly inside a `<pre>`. Markdown
renderers write a fenced code block that way:

```html
<pre>
    <code class="language-rust">
        let answer = 42;
    </code>
</pre>
```

`illumine build` turns it into:

```html
<pre>
    <code class="language-rust" data-illumine="">
        <span class="hl-keyword">let</span>
        answer
        <span class="hl-operator">=</span>
        <span class="hl-constant">42</span>
        <span class="hl-punctuation">;</span>
    </code>
</pre>
```

- **Spans:** each highlighted token gets a `<span>` whose class names its tone, and the stylesheet
  colors it. Plain text, such as `answer`, gets none.
- **`data-illumine`** marks the block as done, so running `illumine` again skips it.
- **Language names** are the same as in Markdown fences, such as `language-rust`, `language-py`
  or `language-sh`, and `language-console` for a [shell session](#shell-sessions).
- **Left as they are:** a block in a language `illumine` does not know, a `<code>` outside a
  `<pre>`, and a `<code>` without a `language-` class.
- **Your generator's own highlighter** has to be off. `illumine` replaces the markup inside
  `<code>`, but classes and inline styles on the `<pre>` stay and override the stylesheet. In
  Hugo:

    ```toml
    # hugo.toml
    [markup.highlight]
    # Write fenced code blocks as plain <pre><code class="language-…">
    codeFences = false
    ```

### Highlight a site

1. Write the stylesheet into the folder that your site generator copies into the built site
   unchanged, such as Hugo's `static/`:

    ```bash
    illumine css github-light github-dark > static/illumine.css
    ```

    Then add these lines to the `<head>` of every page, such as in your theme's base layout:

    ```html
    <link rel="stylesheet" href="/illumine.css" />
    <style>
        :root {
            color-scheme: light dark;
        }
        pre {
            background: var(--code-background);
            color: var(--code-text);
        }
    </style>
    ```

    For a site served below a path, such as `/docs/`, point `href` there. In a Hugo template:

    ```html
    <link rel="stylesheet" href="{{ "illumine.css" | relURL }}" />
    ```

2. Build the site, then run `illumine build` on the output folder. `illumine` rewrites the `.html`
   files in place:

    ```bash
    hugo --minify
    illumine build public
    ```

    It prints how many code blocks it highlighted and how many pages it changed, then any
    languages it left plain.
    In CI, run the same two commands after [installing the CLI](#as-a-cli).

### Live preview

`illumine serve` is a proxy in front of your dev server. It highlights each full HTML page on the
way, and passes everything else on as it arrives, live reload included.
With Hugo, start each command in its own terminal:

```bash
hugo server --port 1313 --baseURL http://127.0.0.1:1314/ \
    --appendPort=false --liveReloadPort 1314
```

```bash
illumine serve --upstream http://127.0.0.1:1313 --listen 127.0.0.1:1314
```

Then open <http://127.0.0.1:1314>, the proxy, not Hugo on port 1313.

- **Hugo's flags** make its links and its live-reload connection point at the proxy.
- **Another dev server:** pass its URL to `--upstream`, such as `http://127.0.0.1:5173`, and the
  `host:port` to listen on to `--listen`. Its links and live reload have to point at the proxy's
  address too.

## Languages

Highlighted with tree-sitter grammars: Bash, C, C++, CEL, CSS, Diff, Dockerfile, EJS, ERB, Go,
Go templates, hellnah policies, Helm, HTML, Java, JavaScript, Jinja, JSON, JSON-LD, JSON5, JSONC,
Just, Lua, Make, Markdown, PowerShell, Python, Ruby, Rust, tmux configuration, TOML, TSX, Twig,
TypeScript and YAML.

Any other language that [bat](https://github.com/sharkdp/bat) supports is highlighted with bat's
syntax for it, such as HCL with its Terraform syntax, Nomad's job files included.

## Shell sessions

The CLI highlights a fenced code block named `console` as a shell session, with
`illumine_html::shell_session`. Write it in your Markdown like this:

````text
```console
$ illumine --version
illumine-cli 0.3.0
```
````

- **Commands** start with `$ ` and are highlighted as Bash. A command line that ends in `\`
  continues on the next line.
- **Output** is every other line. It keeps the colors and styles (bold, dim, italic, underline) of
  the ANSI escape sequences in it, so you can paste output captured with color forced on, such as
  from `cargo build --color=always`. The escape sequences themselves are removed.
- **Pipelines that strip escape bytes** can write each color or style sequence as an empty
  `data-sgr` span instead, such as `<span data-sgr="31"></span>` for red, as
  [hugo-recto](https://github.com/romnn/hugo-recto)'s `terminal` shortcode does. Only the CLI
  reads these.
- **Progress bars** show every frame, because `illumine` keeps everything that was printed, in
  order. Capture output without them.

The 16 base colors come from a light and a dark terminal theme: `default`, or any theme in
[this list of Ghostty's themes](crates/illumine/terminal-themes.txt), by its exact,
case-sensitive name. In Rust, `TerminalTheme::default_light()` and `default_dark()` give `default`,
and `TerminalTheme::named` takes a Ghostty theme's name.

```bash
illumine css github-light github-dark \
    --terminal light="Catppuccin Latte" \
    --terminal dark="Catppuccin Mocha" > static/illumine.css
```

- **`default`** uses Ayu Light in light mode, with a deeper red and yellow so that errors and
  warnings stand out, and GitHub Dark High Contrast in dark mode.
- **Colors 16 to 255** are xterm's, and truecolor is kept as recorded.
- **One color** can be changed with one line of CSS, such as red:

    ```css
    :root {
        --ansi-1: light-dark(#cf222e, #ff7b72);
    }
    ```

## Palettes

`Palette::named` takes any of these names, and `illumine css <light> <dark>` takes any two:

```text
carbon-light      carbonfox         catppuccin-latte  catppuccin-mocha
dayfox            duskfox           github-dark       github-light
nightfox          nordfox           one-dark          one-light
rose-pine         rose-pine-dawn    solarized-light   terafox
tokyonight-night
```

Each stylesheet starts with the sources and licenses of its palettes and terminal themes, in a
`/*!` comment that most CSS minifiers keep.

## License

MIT OR Apache-2.0
