//! `illumine`: highlights the code blocks of a static site as code-review highlights code, in a
//! built site, in a live preview, and with the stylesheet that colors them.

mod page;
mod serve;

use std::path::PathBuf;

use clap::Parser as _;
use color_eyre::eyre::{self, WrapErr as _};
use illumine::{Palette, TerminalTheme};
use illumine_html::Pair;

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
    /// Serves a dev server's live preview through a proxy that highlights every page on its way
    /// through.
    ///
    /// Everything else passes through as it arrives, live-reload WebSockets and event streams
    /// included.
    /// A site generator that writes absolute links writes them for the proxy, such as Hugo with
    /// `hugo server --baseURL http://127.0.0.1:1314/ --appendPort=false --liveReloadPort 1314`.
    Serve {
        /// The dev server, such as `http://127.0.0.1:1313`.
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
        /// A terminal theme for light or dark mode: `default`, illumine's own, or one from
        /// Ghostty's collection by its exact name, such as `--terminal dark="Catppuccin Mocha"`;
        /// by default `default` in both modes.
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
            let target = serve::Upstream::parse(&upstream)
                .ok_or_else(|| eyre::eyre!("{upstream} is not an http:// URL"))?;
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async {
                let listener = tokio::net::TcpListener::bind(&listen)
                    .await
                    .wrap_err_with(|| format!("failed to listen on {listen}"))?;
                println!("highlighting {upstream} on http://{listen}");
                serve::serve(listener, target).await?;
                eyre::Ok(())
            })?;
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
                light: TerminalTheme::default_light(),
                dark: TerminalTheme::default_dark(),
            };
            for TerminalChoice { mode, theme } in terminal {
                match mode {
                    Mode::Light => themes.light = theme,
                    Mode::Dark => themes.dark = theme,
                }
            }
            print!("{}", illumine_html::stylesheet(code, themes));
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
    let theme = match (name, mode) {
        (TerminalTheme::DEFAULT, Mode::Light) => TerminalTheme::default_light(),
        (TerminalTheme::DEFAULT, Mode::Dark) => TerminalTheme::default_dark(),
        _ => TerminalTheme::named(name).ok_or_else(|| {
            eyre::eyre!("no terminal theme is called {name:?}; names are case-sensitive, such as `default` and Ghostty's")
        })?,
    };
    Ok(TerminalChoice { mode, theme })
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre;
    use googletest::prelude::*;

    use super::*;

    /// `default` picks the variant of the mode it is given for, and any other name a theme of
    /// Ghostty's collection, exactly as Ghostty spells it.
    #[gtest]
    fn terminal_choice_reads_default_per_mode() -> eyre::Result<()> {
        let light = terminal_choice("light=default")?;
        expect_that!(light.theme, eq(TerminalTheme::default_light()));
        let dark = terminal_choice("dark=default")?;
        expect_that!(dark.theme, eq(TerminalTheme::default_dark()));
        let named = terminal_choice("dark=Catppuccin Mocha")?;
        expect_that!(named.theme.name, eq("Catppuccin Mocha"));
        expect_that!(terminal_choice("light=Default"), err(anything()));
        Ok(())
    }
}
