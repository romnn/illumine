# Changelog

## Unreleased

- **Highlight text with CRLF line ends, as Windows checkouts have, exactly as the same text with LF.** Dockerfiles went plain after a line continued with `\`, PowerShell after a here-string, and Lua mixed up strings and code after a continued string.
- **Update the tree-sitter runtime.** A program that uses illumine as a library takes it with `cargo update -p tree-sitter -p tree-sitter-language`.
- **Read `\` in a path as a folder separator, as `/` is**, so `resolve` and `is_template` know a native Windows path such as `chart\templates\web.yaml` or `.vscode\settings.json`.
- **Highlight code blocks under the everyday names of languages bat covers**: `csharp`, `fsharp`, `objc`, `objectivec`, `postgresql`, `postgres`, `pgsql`, `mysql`, `plsql`, `tsql`, `batch`, `dos`, `dosbatch`, `elisp`, `emacs-lisp`, `scheme`, `vimscript`, `apache`, `apacheconf`, `fortran`, `gdscript`, `assembly` and `x86asm`, which stayed plain, and also `mdx`, `jsonld`, `njk` and `tmpl`. `.fs` files and `fs` blocks are F# now, not GLSL.
- **No page stops `illumine build` because of its encoding.** One page that was not UTF-8 stopped the whole build, and `illumine serve` answered it with a `502`. Everything outside code blocks now passes through byte for byte, blocks are read and written in the page's own encoding, and `serve` keeps the `Content-Type` the dev server sent. A page with a `<title>` inside a `<select>`, such as an icon's, no longer stops the build either.
- **`illumine build` keeps the text of a code block the page never closes**, as in a page cut short, instead of deleting it.
- **Highlight YAML to the end of the file past a list or map whose closing bracket is at its key's indentation, and past a key longer than 127 columns.** YAML now uses the maintained tree-sitter-grammars/tree-sitter-yaml grammar, whose scanner is C, so building illumine no longer needs a C++ compiler.

## v0.4.1

- **Highlight tmux configuration with the tree-sitter-tmux crate, which illumine now links, instead of Bash.** `.tmux.conf`, `tmux.conf` and `.conf` files in a `tmux` folder, such as `~/.config/tmux/tmux.conf`, are tmux's, and so is chezmoi's `dot_tmux.conf`: a chezmoi source whose content is its target's takes the row its target's name has ahead of what bat makes of its own name. The shell commands tmux runs are Bash, and its formats, the condition of `if-shell -F` included, are strings, since illumine has no grammar for tmux's format language.
- **Highlight COBOL, CUE and Caddyfiles with bat's syntaxes**, which bat 0.27.0 brings.

## v0.4.0

- **Breaking: a `Deadline` counts the highlighting thread's CPU time instead of wall time, so a busy machine makes highlighting slower but never leaves a file plain.** It counts from its creation on the thread that creates it and cannot move to another, so create it on the thread that highlights. tree-house and bat's syntaxes now spend one budget, and `Deadline::remaining` and `Deadline::instant` are gone: check `Deadline::expired` instead. The thread's CPU clock is read on Linux, macOS and Windows, the targets illumine supports.
- **Breaking: `highlight` returns `Highlighted`, whose `lines` are the spans it returned before and whose `out_of_time` says whether the deadline ran out and left the rest plain**, so a viewer can say so instead of silently showing the file plain. It is `true` only when the deadline cut highlighting short, and an injection bat highlights keeps the lines bat finished before the deadline ran out.

## v0.3.1

- **Highlight JSON-LD, JSON5, CEL, Justfiles and hellnah policies with tree-sitter, and HCL with bat's Terraform syntax.** A Justfile's recipes are Bash, and stay plain under a `set shell`; a hellnah policy's `when` values are CEL; `.tf`, `.hcl` and Nomad's `.nomad` files are HCL.
- **Markdown is parsed with the tree-sitter-md crate, which illumine now links, instead of a grammar it compiles.** A binary that links tree-sitter-md 0.5.4 for its own parsing, as code-review does, then holds one Markdown grammar, and `Resolved::scopes` is `markdown` for a Markdown file.
- **`is_template` tells whether a file is a template by its path alone**, such as a Helm chart's `templates/deployment.yaml`, a file under chezmoi's `.chezmoitemplates`, or `nginx.conf.j2`.
- **A chezmoi template takes the language of the file chezmoi writes first**, so `dot_vscode/settings.json.tmpl` is JSON with comments, as `.vscode/settings.json` is.

## v0.3.0

- **Write HTML from your own Rust code with the new `illumine-html` crate.** It turns illumine's spans and shell sessions into HTML and writes the light and dark stylesheet, as the CLI does; the `illumine` crate itself stays free of HTML for terminal and graphical interfaces. `cargo run` at the workspace root now runs the CLI.
- **`illumine serve` works in front of any HTTP dev server.** It forwards every method with its body, passes WebSockets through, such as Vite's or mdBook's live reload, and streams responses as they arrive, such as an event stream; only full HTML pages are still read whole and highlighted.

## v0.2.1

- **Breaking: shell sessions take their colors from `default`, illumine's own terminal theme, unless `--terminal` names others.** Its light variant is Ayu Light with a deeper red and yellow, and its dark variant GitHub Dark High Contrast; `--terminal light="GitHub Light High Contrast"` keeps the old light colors.

## v0.2.0

- **Highlight shell sessions in `console` blocks, keeping the colors of captured terminal output.** `illumine css --terminal light=<name> --terminal dark=<name>` picks the 16 base colors from Ghostty's themes, GitHub Light and Dark High Contrast by default, and every highlighted block now carries `data-illumine`, which a later run leaves alone.

## v0.1.2

- **Install with Homebrew.** `brew install --cask romnn/tap/illumine` installs the release binary on
  macOS and Linux.

## v0.1.1

- **Add a Carbon Light palette, a light partner for Carbonfox in IBM Carbon's colors.** Use it as `illumine css carbon-light carbonfox`.
