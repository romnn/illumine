<h1 align="center">illumine</h1>

<p align="center">Tree-sitter syntax highlighting for built static sites.</p>

<p align="center">
    <a href="#install">Install</a> · <a href="#example">Example</a> ·
    <a href="#live-preview">Live preview</a> · <a href="#palettes">Palettes</a>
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
            srcset="
                https://raw.githubusercontent.com/romnn/illumine/main/docs/screenshots/hero-light.png
            "
        />
        <img
            width="90%"
            alt="A Rust code block highlighted by illumine in the GitHub Dark palette"
            src="https://raw.githubusercontent.com/romnn/illumine/main/docs/screenshots/hero.png"
        />
    </picture>
    <br />
    A Rust code block of a built page, highlighted in GitHub Light and GitHub Dark.
    <br /><br />
</p>

illumine rewrites the code blocks of a built site with tree-sitter grammars and the highlighting
queries of [Helix](https://helix-editor.com), and colors them with one stylesheet for light and
dark mode.
It runs after the site generator and replaces whatever highlighting the generator did.

Good for:

- sites from a generator that writes fenced code as `<pre><code class="language-…">`, such as
  Hugo;
- code inside templates and other code, such as a Helm chart, a Jinja template or a fence inside
  Markdown.

Not for:

- highlighting in the browser, on pages rendered per request; it rewrites built HTML files or
  proxies a local preview server.

## Install

Pick one:

```bash
# With Homebrew, on macOS and Linux
brew install --cask romnn/tap/illumine

# With mise, from the prebuilt release binaries
mise use -g github:romnn/illumine

# From source, which compiles it and its C grammars and takes a few minutes
cargo install --locked --git https://github.com/romnn/illumine illumine-cli
```

A source build needs `git` and a C compiler: it fetches the grammars at the revisions Helix pins.

## Example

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

Each token becomes a `<span class="hl-keyword">`, `hl-string` and so on.
A block whose language neither the grammars nor [bat's syntaxes](https://github.com/sharkdp/bat)
know keeps its text, and `illumine build` lists its language as left plain.
Every block illumine highlights gets `data-illumine` on its `<code>`, and a later run leaves it as
it is.

## Live preview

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

`illumine css <light> <dark>` takes any two of:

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
