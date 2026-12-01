//! `illumine`: highlights the code blocks of a static site as code-review highlights code, in a
//! built site, in a live preview, and with the stylesheet that colors them.

mod console;
mod css;
mod page;
mod serve;

use std::path::PathBuf;

use clap::Parser as _;
use color_eyre::eyre;
use illumine::{Palette, TerminalTheme};

use crate::css::Pair;

/// The terminal theme of light mode unless `--terminal light=<name>` names another.
const DEFAULT_TERMINAL_LIGHT: &str = "GitHub Light High Contrast";

/// The terminal theme of dark mode unless `--terminal dark=<name>` names another.
const DEFAULT_TERMINAL_DARK: &str = "GitHub Dark High Contrast";

// musl's own allocator serializes every allocation and holds on to freed memory.
#[cfg(target_env = "musl")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Highlights the code blocks of a static site as code-review highlights code.
#[derive(clap::Parser, Debug)]
#[command(version)]
enum Command {
    /// Highlights every page of a built site in place.
    ///
    /// Run it after the site generator, on the directory it built into.
    Build {
        /// The directory the site was built into, such as Hugo's `public`.
        site: PathBuf,
    },
    /// Serves a live preview through a proxy that highlights every page on its way through.
    ///
    /// Run Hugo with its links on the proxy and its LiveReload port named, so reloads keep
    /// working: `hugo server --baseURL http://127.0.0.1:1314/ --appendPort=false
    /// --liveReloadPort 1313`.
    Serve {
        /// The site generator's server, such as `http://127.0.0.1:1313`.
        #[arg(long)]
        upstream: String,
        /// The address the proxy listens on, such as `127.0.0.1:1314`.
        #[arg(long)]
        listen: String,
    },
    /// Prints the stylesheet that colors highlighted code in a light and a dark palette, and
    /// shell sessions' output in a light and a dark terminal theme.
    Css {
        /// The light palette, such as `one-light`.
        light: String,
        /// The dark palette, such as `one-dark`.
        dark: String,
        /// A terminal theme from Ghostty's collection, by its exact name, for light or dark mode,
        /// such as `--terminal dark="Catppuccin Mocha"`; by default `GitHub Light High Contrast`
        /// and `GitHub Dark High Contrast`.
        #[arg(long = "terminal", value_name = "light|dark=NAME", value_parser = terminal_choice)]
        terminal: Vec<TerminalChoice>,
    },
}

fn main() -> eyre::Result<()> {
    color_eyre::install()?;
    match Command::parse() {
        Command::Build { site } => {
            let report = page::highlight_site(&site)?;
            println!(
                "highlighted {} code blocks in {} pages",
                report.blocks, report.files
            );
            if !report.unsupported.is_empty() {
                let languages: Vec<&str> = report.unsupported.iter().map(String::as_str).collect();
                println!("left plain, no syntax: {}", languages.join(", "));
            }
        }
        Command::Serve { upstream, listen } => {
            let server = tiny_http::Server::http(&listen)
                .map_err(|err| eyre::eyre!("failed to listen on {listen}: {err}"))?;
            println!("highlighting {upstream} on http://{listen}");
            serve::serve(&server, &upstream);
        }
        Command::Css {
            light,
            dark,
            terminal,
        } => {
            let palette = |name: &str| {
                Palette::named(name).ok_or_else(|| {
                    let names: Vec<&str> = Palette::all()
                        .iter()
                        .map(|palette| palette.name.as_str())
                        .collect();
                    eyre::eyre!(
                        "no palette is called {name}; there are {}",
                        names.join(", ")
                    )
                })
            };
            let code = Pair {
                light: palette(&light)?,
                dark: palette(&dark)?,
            };
            let mut themes = Pair {
                light: terminal_theme(DEFAULT_TERMINAL_LIGHT)?,
                dark: terminal_theme(DEFAULT_TERMINAL_DARK)?,
            };
            for TerminalChoice { mode, theme } in terminal {
                match mode {
                    Mode::Light => themes.light = theme,
                    Mode::Dark => themes.dark = theme,
                }
            }
            print!("{}", css::stylesheet(code, themes));
        }
    }
    Ok(())
}

/// Light or dark mode.
#[derive(Debug, Clone, Copy)]
enum Mode {
    Light,
    Dark,
}

/// The terminal theme `--terminal` names for one mode.
#[derive(Debug, Clone)]
struct TerminalChoice {
    mode: Mode,
    theme: &'static TerminalTheme,
}

/// Parses `--terminal`'s `light=<name>` or `dark=<name>`.
fn terminal_choice(value: &str) -> eyre::Result<TerminalChoice> {
    let (mode, name) = value
        .split_once('=')
        .ok_or_else(|| eyre::eyre!("{value:?} is not light=<name> or dark=<name>"))?;
    let mode = match mode {
        "light" => Mode::Light,
        "dark" => Mode::Dark,
        _ => eyre::bail!("{mode:?} is neither light nor dark"),
    };
    Ok(TerminalChoice {
        mode,
        theme: terminal_theme(name)?,
    })
}

/// The terminal theme called `name` in Ghostty's collection.
fn terminal_theme(name: &str) -> eyre::Result<&'static TerminalTheme> {
    TerminalTheme::named(name).ok_or_else(|| {
        eyre::eyre!("no terminal theme is called {name:?}; Ghostty's names are case-sensitive")
    })
}
