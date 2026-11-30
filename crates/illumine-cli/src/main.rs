//! `illumine`: highlights the code blocks of a static site as code-review highlights code, in a
//! built site, in a live preview, and with the stylesheet that colors them.

mod console;
mod css;
mod page;
mod serve;

use std::path::PathBuf;

use clap::Parser as _;
use color_eyre::eyre;
use illumine::Palette;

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
    /// Prints the stylesheet that colors highlighted code in a light and a dark palette.
    Css {
        /// The light palette, such as `one-light`.
        light: String,
        /// The dark palette, such as `one-dark`.
        dark: String,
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
        Command::Css { light, dark } => {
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
            print!("{}", css::stylesheet(palette(&light)?, palette(&dark)?));
        }
    }
    Ok(())
}
