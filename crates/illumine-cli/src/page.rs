//! Rewriting a page's code blocks into highlighted ones.
//!
//! A static site generator writes a code block as `<pre><code class="language-X">` holding the
//! escaped source.
//! Each such block is rewritten in place: its text is decoded, highlighted as the language its
//! fence names, the way an injection of that name is ([`illumine::resolve_token`]), and put back
//! inside the same `<code>` element, every byte of it, line breaks and trailing whitespace
//! included, escaped again.
//! Each token becomes `<span class="hl-<tone>">`, where `<tone>` is the key of its
//! [`illumine::Tone`], such as `hl-keyword` or `hl-string`, which `illumine css` colors.
//!
//! Markup already inside a block, such as the spans of a generator's own highlighter, is
//! replaced, so rewriting twice gives the same page as rewriting once.
//! A block whose language neither tier knows keeps its exact text.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use illumine::{Deadline, Span, Syntax};
use lol_html::errors::RewritingError;
use lol_html::html_content::ContentType;
use lol_html::{EndTagHandler, RewriteStrSettings, element, text};

use crate::console;

/// Selects the code element of a fenced code block.
const BLOCK: &str = r#"pre > code[class*="language-"]"#;

/// Selects every element nested inside a code block.
const BLOCK_DESCENDANT: &str = r#"pre > code[class*="language-"] *"#;

/// The prefix of a token's class, before its tone's key.
pub const CLASS_PREFIX: &str = "hl-";

/// How long one block's highlighting may take; what is not highlighted by then stays plain.
///
/// A documentation block is small, so this only bounds a pathological one.
const BLOCK_BUDGET: Duration = Duration::from_secs(10);

/// Errors from highlighting a site.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A directory of the site could not be listed.
    #[error("failed to list directory {path}")]
    ReadDir {
        /// The directory.
        path: PathBuf,
        /// The cause.
        #[source]
        source: std::io::Error,
    },
    /// A page could not be read.
    #[error("failed to read {path}")]
    Read {
        /// The page.
        path: PathBuf,
        /// The cause.
        #[source]
        source: std::io::Error,
    },
    /// A highlighted page could not be written back.
    #[error("failed to write {path}")]
    Write {
        /// The page.
        path: PathBuf,
        /// The cause.
        #[source]
        source: std::io::Error,
    },
    /// A page's markup broke the rewriter.
    #[error("failed to highlight the code blocks in {path}")]
    Rewrite {
        /// The page.
        path: PathBuf,
        /// The cause.
        #[source]
        source: RewritingError,
    },
}

/// What highlighting one page produced.
#[derive(Debug)]
pub struct Page {
    /// The page with its code blocks highlighted.
    pub html: String,
    /// The number of blocks highlighted.
    pub blocks: usize,
    /// The languages of blocks left as they were, because neither tier knows them.
    pub unsupported: BTreeSet<String>,
}

/// What highlighting a whole site changed.
#[derive(Debug, Default)]
pub struct Report {
    /// The number of pages rewritten.
    pub files: usize,
    /// The number of blocks highlighted across all pages.
    pub blocks: usize,
    /// The languages of blocks left as they were, because neither tier knows them.
    pub unsupported: BTreeSet<String>,
}

/// The block whose end tag the rewriter has not reached yet.
struct OpenBlock {
    language: String,
    /// The block's text as it appears in the page, still escaped.
    source: String,
}

#[derive(Default)]
struct PageState {
    open: Option<OpenBlock>,
    blocks: usize,
    unsupported: BTreeSet<String>,
}

impl PageState {
    /// The open block, when it is a shell session.
    fn as_mut_session(&mut self) -> Option<&mut OpenBlock> {
        self.open
            .as_mut()
            .filter(|block| console::is_session(&block.language))
    }
}

/// Highlights every code block of one HTML page.
///
/// # Errors
///
/// Returns an error when the page's markup breaks the rewriter.
pub fn highlight_page(html: &str) -> Result<Page, RewritingError> {
    let state = Rc::new(RefCell::new(PageState::default()));

    let settings = RewriteStrSettings::new()
        .append_element_content_handler(element!(BLOCK, |code| {
            // The value may hold entities, such as Hugo's `language-c&#43;&#43;` for `c++`.
            let Some(language) = code.get_attribute("class").and_then(|class| {
                html_escape::decode_html_entities(&class)
                    .split_whitespace()
                    .find_map(|name| name.strip_prefix("language-"))
                    .map(str::to_owned)
            }) else {
                // The selector also matches a class such as `xlanguage-`.
                return Ok(());
            };
            state.borrow_mut().open = Some(OpenBlock {
                language,
                source: String::new(),
            });

            // The rewriter's end-tag callbacks must own what they use.
            let state = Rc::clone(&state);
            let on_end: EndTagHandler<'static> = Box::new(move |end| {
                let mut state = state.borrow_mut();
                let Some(block) = state.open.take() else {
                    return Ok(());
                };
                let source = html_escape::decode_html_entities(&block.source);
                let deadline = Deadline::after(BLOCK_BUDGET);
                let html = if console::is_session(&block.language) {
                    console::markup(&source, deadline)
                } else {
                    let syntax = illumine::resolve_token(&block.language);
                    if syntax == Syntax::Plain {
                        end.before(&block.source, ContentType::Html);
                        state.unsupported.insert(block.language);
                        return Ok(());
                    }
                    markup(&source, &illumine::highlight(&syntax, &source, deadline))
                };
                end.before(&html, ContentType::Html);
                state.blocks += 1;
                Ok(())
            });
            code.on_end_tag(on_end)?;
            Ok(())
        }))
        // Nested markup goes, and its text joins the block's source.
        // A shell session's output spans, from an earlier run, turn back into the escapes they
        // were written from, so the second run keeps their styles.
        .append_element_content_handler(element!(BLOCK_DESCENDANT, |inner| {
            inner.remove_and_keep_content();
            let mut open = state.borrow_mut();
            let Some(block) = open.as_mut_session() else {
                return Ok(());
            };
            let Some(sgr) = inner
                .get_attribute("class")
                .and_then(|class| console::sgr(&class))
            else {
                return Ok(());
            };
            block.source.push_str(&sgr);
            let state = Rc::clone(&state);
            let on_end: EndTagHandler<'static> = Box::new(move |_| {
                if let Some(block) = state.borrow_mut().as_mut_session() {
                    block.source.push_str(console::RESET);
                }
                Ok(())
            });
            inner.on_end_tag(on_end)?;
            Ok(())
        }))
        .append_element_content_handler(text!(BLOCK, |chunk| {
            if let Some(block) = state.borrow_mut().open.as_mut() {
                block.source.push_str(chunk.as_str());
                chunk.remove();
            }
            Ok(())
        }));

    let html = lol_html::rewrite_str(html, settings)?;
    let PageState {
        blocks,
        unsupported,
        ..
    } = state.take();
    Ok(Page {
        html,
        blocks,
        unsupported,
    })
}

/// `text` escaped, every byte of it, with the runs of `lines`, one entry per line as
/// [`illumine::highlight`] gives them, wrapped in spans of their tones' classes.
pub fn markup(text: &str, lines: &[Vec<Span>]) -> String {
    let mut html = String::with_capacity(text.len() * 2);
    for (number, line) in text.split_inclusive('\n').enumerate() {
        let mut at = 0;
        for (range, tone) in lines.get(number).into_iter().flatten() {
            // Runs are ordered, end within the line and fall on character boundaries; one that
            // does not leaves the rest of the line plain rather than out of order.
            let (Some(before), Some(token)) = (line.get(at..range.start), line.get(range.clone()))
            else {
                break;
            };
            escape(&mut html, before);
            html.push_str(r#"<span class=""#);
            html.push_str(CLASS_PREFIX);
            html.push_str(tone.key());
            html.push_str(r#"">"#);
            escape(&mut html, token);
            html.push_str("</span>");
            at = range.end;
        }
        escape(&mut html, line.get(at..).unwrap_or_default());
    }
    html
}

/// Appends `text` to `html`, its markup characters and quotes escaped.
pub fn escape(html: &mut String, text: &str) {
    for letter in text.chars() {
        match letter {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            _ => html.push(letter),
        }
    }
}

/// Highlights every `.html` file under `dir` in place.
///
/// A page without code blocks is not written.
///
/// # Errors
///
/// Returns an error when a directory or page cannot be read, a page cannot be rewritten, or a
/// highlighted page cannot be written back.
pub fn highlight_site(dir: &Path) -> Result<Report, Error> {
    let mut pages = Vec::new();
    collect_pages(dir, &mut pages)?;
    pages.sort();

    let mut report = Report::default();
    for path in pages {
        let html = std::fs::read_to_string(&path).map_err(|source| Error::Read {
            path: path.clone(),
            source,
        })?;
        let page = highlight_page(&html).map_err(|source| Error::Rewrite {
            path: path.clone(),
            source,
        })?;
        report.blocks += page.blocks;
        report.unsupported.extend(page.unsupported);
        if page.html != html {
            std::fs::write(&path, page.html).map_err(|source| Error::Write {
                path: path.clone(),
                source,
            })?;
            report.files += 1;
        }
    }
    Ok(report)
}

fn collect_pages(dir: &Path, pages: &mut Vec<PathBuf>) -> Result<(), Error> {
    let read_dir_error = |source| Error::ReadDir {
        path: dir.to_path_buf(),
        source,
    };
    for entry in std::fs::read_dir(dir).map_err(read_dir_error)? {
        let entry = entry.map_err(read_dir_error)?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(read_dir_error)?;
        if file_type.is_dir() {
            collect_pages(&path, pages)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == "html")
        {
            pages.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use color_eyre::eyre;
    use googletest::prelude::*;
    use indoc::indoc;

    use super::*;

    /// A TOML block gains token spans, and its quotes stay escaped.
    #[gtest]
    fn highlights_toml() -> eyre::Result<()> {
        let html = indoc! {r#"
            <pre><code class="language-toml">[package]
            name = &quot;petstore&quot;</code></pre>
        "#};
        let page = highlight_page(html)?;

        expect_that!(page.blocks, eq(1));
        expect_that!(page.html, contains_substring(r#"<span class="hl-string">"#));
        expect_that!(page.html, contains_substring("petstore"));
        expect_that!(page.html, not(contains_substring("\"petstore\"")));
        Ok(())
    }

    /// Entities are decoded before parsing, so `Vec&lt;u8&gt;` parses as a generic type.
    #[gtest]
    fn decodes_entities_before_parsing() -> eyre::Result<()> {
        let html = r#"<pre><code class="language-rust">let bytes: Vec&lt;u8&gt; = Vec::new();</code></pre>"#;
        let page = highlight_page(html)?;

        expect_that!(
            page.html,
            contains_substring(r#"<span class="hl-type">u8</span>"#)
        );
        expect_that!(page.html, contains_substring("&lt;"));
        expect_that!(page.html, not(contains_substring("&amp;lt;")));
        Ok(())
    }

    /// A fence's name in the class is read with its entities decoded, as Hugo's templates
    /// write a `c++` fence.
    #[gtest]
    fn decodes_the_language_of_the_class() -> eyre::Result<()> {
        let html =
            r#"<pre><code class="language-c&#43;&#43;">int main() { return 0; }</code></pre>"#;
        let page = highlight_page(html)?;

        expect_that!(page.blocks, eq(1));
        expect_that!(page.unsupported, is_empty());
        expect_that!(
            page.html,
            contains_substring(r#"<span class="hl-keyword">return</span>"#)
        );
        expect_that!(
            page.html,
            contains_substring(r#"class="language-c&#43;&#43;""#)
        );
        Ok(())
    }

    /// A block in a language neither tier knows keeps its exact text.
    #[gtest]
    fn leaves_unknown_languages_alone() -> eyre::Result<()> {
        let html = r#"<pre><code class="language-nonsense">a &lt; b</code></pre>"#;
        let page = highlight_page(html)?;

        expect_that!(page.html, eq(html));
        expect_that!(page.blocks, eq(0));
        expect_that!(page.unsupported, elements_are![eq("nonsense")]);
        Ok(())
    }

    /// A generator's own highlighting spans give way to the grammar's tokens.
    #[gtest]
    fn replaces_existing_markup() -> eyre::Result<()> {
        let html = indoc! {r#"
            <pre class="chroma"><code class="language-toml" data-lang="toml"><span class="line"><span class="cl">name = &quot;petstore&quot;
            </span></span></code></pre>
        "#};
        let page = highlight_page(html)?;

        expect_that!(page.html, not(contains_substring(r#"class="line""#)));
        expect_that!(page.html, not(contains_substring(r#"class="cl""#)));
        expect_that!(page.html, contains_substring(r#"<span class="hl-string">"#));
        expect_that!(page.html, contains_substring(r#"data-lang="toml""#));
        Ok(())
    }

    /// A second run over a highlighted page changes nothing.
    #[gtest]
    fn is_idempotent() -> eyre::Result<()> {
        let html = r#"<pre><code class="language-rust">fn main() { println!("hi &amp; bye"); }</code></pre>"#;
        let once = highlight_page(html)?.html;
        let twice = highlight_page(&once)?.html;

        expect_that!(twice, eq(&once));
        Ok(())
    }

    /// A shell session, under any of its names, keeps the styles of its captured output and no
    /// escape byte, and a second run gives the same page.
    #[gtest]
    fn highlights_a_shell_session_once() -> eyre::Result<()> {
        for name in ["console", "shell-session", "sh-session", "shellsession"] {
            let html = format!(
                "<pre><code class=\"language-{name}\">\x1b[1;32m$\x1b[0m cargo build\n\
                 \x1b[33mwarning\x1b[0m: unused &amp; \x1b[1mbold\x1b[22m\n\
                 plain</code></pre>"
            );
            let once = highlight_page(&html)?;
            let twice = highlight_page(&once.html)?;

            expect_that!(once.blocks, eq(1), "{name}");
            expect_that!(once.unsupported, is_empty(), "{name}");
            expect_that!(
                once.html,
                contains_substring(indoc! {r#"
                    <span class="hl-ansi-yellow">warning</span>: unused &amp; <span class="hl-ansi-bold">bold</span>
                    plain</code></pre>"#}),
                "{name}"
            );
            expect_that!(
                once.html,
                starts_with(format!(
                    r#"<pre><code class="language-{name}"><span class="hl-prompt">$</span> <span class="hl-function">cargo</span>"#
                )),
                "{name}"
            );
            expect_that!(once.html, not(contains_substring("\x1b")), "{name}");
            expect_that!(twice.html, eq(&once.html), "{name}");
        }
        Ok(())
    }

    /// Text outside code blocks, and inline code, is not touched.
    #[gtest]
    fn ignores_everything_else() -> eyre::Result<()> {
        let html = r"<p>a &amp; b <code>let x = 1;</code></p><pre><code>plain</code></pre>";
        let page = highlight_page(html)?;

        expect_that!(page.html, eq(html));
        Ok(())
    }

    /// Every byte of a block's text survives, line breaks, CRLF and trailing whitespace
    /// included, so the page's text content is the program as it was written.
    #[gtest]
    fn keeps_every_byte_of_the_text() -> eyre::Result<()> {
        let source = "fn a() {}  \r\n\n  let s = \"<b>\"; \t\n// end";
        let escaped = html_escape::encode_text(source);
        let html = format!(r#"<pre><code class="language-rust">{escaped}</code></pre>"#);
        let page = highlight_page(&html)?;

        let inner = page
            .html
            .strip_prefix(r#"<pre><code class="language-rust">"#)
            .and_then(|rest| rest.strip_suffix("</code></pre>"))
            .unwrap_or_default();
        let mut text = String::new();
        let mut tags = inner.split('<');
        text.push_str(tags.next().unwrap_or_default());
        for tag in tags {
            text.push_str(tag.split_once('>').map_or("", |(_, after)| after));
        }
        expect_that!(html_escape::decode_html_entities(&text), eq(source));
        expect_that!(
            page.html,
            contains_substring(r#"<span class="hl-comment">// end</span>"#)
        );
        Ok(())
    }
}
