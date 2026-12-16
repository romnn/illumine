# Changelog

## Unreleased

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
