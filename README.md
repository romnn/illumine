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

## Live preview

`illumine serve` is a proxy in front of `hugo server` that highlights every page on its way
through. Hugo keeps its LiveReload port, so reloads keep working:

```bash
hugo server --baseURL http://127.0.0.1:1314/ --appendPort=false --liveReloadPort 1313
illumine serve --upstream http://127.0.0.1:1313 --listen 127.0.0.1:1314
```

Open <http://127.0.0.1:1314>.

## Languages

Highlighted with tree-sitter grammars and Helix's queries: Bash, C, C++, CSS, Diff, Dockerfile,
EJS, ERB, Go, Go templates, Helm, HTML, Java, JavaScript, Jinja, JSON, JSONC, Lua, Make,
Markdown, PowerShell, Python, Ruby, Rust, TOML, TSX, Twig, TypeScript and YAML.
Every other language bat has a syntax for is highlighted with that syntax.

## Shell sessions

A `console` block, or `shell-session`, `sh-session` or `shellsession`, shows a shell session.
A line that starts with `$ ` is a command, highlighted as Bash after a muted prompt, and a command
line that ends in `\` continues on the next line.
Every other line is output:

````markdown
```console
$ bumpversion show-bump major
old_version=1.4.2
new_version=2.0.0
```
````

Output captured from a terminal keeps its colors: the ANSI escapes in it become classes that
`illumine css` colors with the palettes' terminal colors, and every other escape is dropped.
A Hugo site can include a captured file, such as `assets/terminals/show.ansi`, with a shortcode
that writes it into a `console` block, `layouts/_shortcodes/terminal.html`:

```go-html-template
{{- $text := (resources.Get (printf "terminals/%s" (.Get 0))).Content | strings.TrimRight "\n" }}
{{- printf "````console\n%s\n````" $text | safeHTML }}
```

A page calls it as `{{% terminal "show.ansi" %}}`, and a captured file holds its own prompt
lines, such as `printf '$ %s\n' "$*"` before the command's output.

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
