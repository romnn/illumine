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
//! A `console` block is a shell session, which [`illumine_html::shell_session`] writes.
//! Its SGR escape sequences may also be written as the empty `<span data-sgr="…">` markers a
//! site generator puts in their place, such as hugo-recto's `terminal` shortcode, which are
//! turned back into sequences ([`sgr_sequence`]).
//!
//! The code element of every block written is marked with `data-illumine`, and a block that
//! carries it is left as it is, so rewriting twice gives the same page as rewriting once; a
//! shell session's escape sequences, which its styles come from, are gone once it is written.
//! Markup inside an unmarked block, such as the spans of a generator's own highlighter, is
//! replaced.
//! A block whose language neither tier knows keeps its exact text.
//!
//! Everything outside a page's code blocks passes through byte for byte, and the blocks are read
//! and written in the page's encoding: UTF-8 when the page's bytes are, whatever it says, and else
//! the one its `<meta>` names, or windows-1252.
//! Bytes of a block that are not valid in that encoding become U+FFFD, as a browser shows them.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use encoding_rs::{UTF_8, WINDOWS_1252};
use illumine::{Deadline, Syntax};
use lol_html::errors::RewritingError;
use lol_html::html_content::ContentType;
use lol_html::{
    AsciiCompatibleEncoding, EndTagHandler, HtmlRewriter, Settings, element, end, text,
};

/// Selects the code element of a fenced code block not yet written.
const BLOCK: &str = r#"pre > code[class*="language-"]:not([data-illumine])"#;

/// Selects every element nested inside such a code block.
const BLOCK_DESCENDANT: &str = r#"pre > code[class*="language-"]:not([data-illumine]) *"#;

/// The attribute that marks the code element of a block written, which [`BLOCK`] leaves out.
const WRITTEN: &str = "data-illumine";

/// The language of a shell session's block.
const CONSOLE: &str = "console";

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
    /// The page with its code blocks highlighted, in the encoding it came in.
    pub html: Vec<u8>,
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

/// How a block is written.
enum Kind {
    /// As a shell session.
    Console,
    /// As code of this syntax.
    Code(Syntax),
}

/// The block whose end the rewriter has not reached yet.
struct OpenBlock {
    kind: Kind,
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
    /// Ends the open block and gives its highlighted HTML; `None` when no block is open.
    fn close(&mut self) -> Option<String> {
        let block = self.open.take()?;
        let source = html_escape::decode_html_entities(&block.source);
        let deadline = Deadline::after(BLOCK_BUDGET);
        self.blocks += 1;
        Some(match block.kind {
            Kind::Console => illumine_html::shell_session(&source, deadline),
            Kind::Code(syntax) => illumine_html::code(
                &source,
                &illumine::highlight(&syntax, &source, deadline).lines,
            ),
        })
    }
}

/// Highlights every code block of one HTML page.
///
/// # Errors
///
/// Returns an error when the page's markup breaks the rewriter.
pub fn highlight_page(html: &[u8]) -> Result<Page, RewritingError> {
    let state = Rc::new(RefCell::new(PageState::default()));

    // Bytes past ASCII that are valid UTF-8 are UTF-8, even where an old `<meta>` says otherwise.
    // An ASCII page takes the encoding it names, in which its blocks' entities are written.
    let (encoding, named) = match std::str::from_utf8(html) {
        Ok(text) => (UTF_8, text.is_ascii()),
        Err(_) => (WINDOWS_1252, true),
    };
    let encoding =
        AsciiCompatibleEncoding::new(encoding).unwrap_or_else(AsciiCompatibleEncoding::utf_8);

    let settings = Settings::new()
        .with_encoding(encoding)
        .with_adjust_charset_on_meta_tag(named)
        // Strict mode refuses a page with markup it cannot place for certain, such as an icon's
        // `<title>` inside a `<select>`, so that no script hides from a filter; here it would only
        // leave the page plain.
        .with_strict(false)
        .append_element_content_handler(element!(BLOCK, |code| {
            // A block the page never closed ends where the next one starts.
            if let Some(html) = state.borrow_mut().close() {
                code.before(&html, ContentType::Html);
            }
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
            let kind = if language == CONSOLE {
                Kind::Console
            } else {
                match illumine::resolve_token(&language) {
                    // Neither tier knows it: the block stays as it is, markup and all.
                    Syntax::Plain => {
                        state.borrow_mut().unsupported.insert(language);
                        return Ok(());
                    }
                    syntax => Kind::Code(syntax),
                }
            };
            code.set_attribute(WRITTEN, "")?;
            state.borrow_mut().open = Some(OpenBlock {
                kind,
                source: String::new(),
            });

            // The rewriter's end-tag callbacks must own what they use.
            let state = Rc::clone(&state);
            let on_end: EndTagHandler<'static> = Box::new(move |end| {
                if let Some(html) = state.borrow_mut().close() {
                    end.before(&html, ContentType::Html);
                }
                Ok(())
            });
            code.on_end_tag(on_end)?;
            Ok(())
        }))
        // Nested markup of a block being written goes, and its text joins the block's source; in
        // a shell session, an SGR marker becomes its escape sequence again.
        // The selector also matches blocks that are not written, such as one of an unknown
        // language, which only an open block tells apart.
        .append_element_content_handler(element!(BLOCK_DESCENDANT, |inner| {
            let mut state = state.borrow_mut();
            let Some(block) = state.open.as_mut() else {
                return Ok(());
            };
            if matches!(block.kind, Kind::Console)
                && let Some(sequence) = inner
                    .get_attribute("data-sgr")
                    .and_then(|parameters| sgr_sequence(&parameters))
            {
                block.source.push_str(&sequence);
            }
            inner.remove_and_keep_content();
            Ok(())
        }))
        .append_element_content_handler(text!(BLOCK, |chunk| {
            if let Some(block) = state.borrow_mut().open.as_mut() {
                block.source.push_str(chunk.as_str());
                chunk.remove();
            }
            Ok(())
        }))
        // A page may end inside a block, such as one cut short: its end closes the block, as it
        // does in a browser.
        .append_document_content_handler(end!(|end| {
            if let Some(html) = state.borrow_mut().close() {
                end.append(&html, ContentType::Html);
            }
            Ok(())
        }));

    let mut highlighted = Vec::with_capacity(html.len());
    let mut rewriter = HtmlRewriter::new(settings, |chunk: &[u8]| {
        highlighted.extend_from_slice(chunk);
    });
    rewriter.write(html)?;
    rewriter.end()?;
    let PageState {
        blocks,
        unsupported,
        ..
    } = state.take();
    Ok(Page {
        html: highlighted,
        blocks,
        unsupported,
    })
}

/// The SGR sequence whose parameters a `data-sgr` marker holds, such as `1;31`, or `None` when
/// they are not an SGR sequence's: digits, `;` and `:` only.
fn sgr_sequence(parameters: &str) -> Option<String> {
    parameters
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b';' | b':'))
        .then(|| format!("\x1b[{parameters}m"))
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
        let html = std::fs::read(&path).map_err(|source| Error::Read {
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

    /// A [`Page`] whose HTML is text.
    struct TextPage {
        html: String,
        blocks: usize,
        unsupported: BTreeSet<String>,
    }

    /// Highlights a page in UTF-8.
    fn highlight_page(html: &str) -> eyre::Result<TextPage> {
        let Page {
            html,
            blocks,
            unsupported,
        } = super::highlight_page(html.as_bytes())?;
        Ok(TextPage {
            html: String::from_utf8(html)?,
            blocks,
            unsupported,
        })
    }

    /// A page keeps its bytes outside its blocks, and its blocks are read and written, entities
    /// included, in its encoding.
    #[gtest]
    fn keeps_the_encoding_of_a_page() -> eyre::Result<()> {
        let latin1: &[u8] = b"<meta charset=\"iso-8859-1\">";
        // The letter as the page holds it, and as its block is written.
        for (case, meta, letter, written) in [
            ("named by its <meta>", latin1, &b"\xe9"[..], &b"\xe9"[..]),
            ("neither named nor UTF-8", b"", b"\xe9", b"\xe9"),
            ("ASCII, and named", latin1, b"&eacute;", b"\xe9"),
            (
                "UTF-8 under another name",
                latin1,
                "é".as_bytes(),
                "é".as_bytes(),
            ),
        ] {
            let html = [
                meta,
                b"<p>",
                letter,
                b"</p><pre><code class=\"language-rust\">// ",
                letter,
                b"&eacute;</code></pre>",
            ]
            .concat();
            let expected = [
                meta,
                b"<p>",
                letter,
                b"</p><pre><code class=\"language-rust\" data-illumine=\"\">\
                <span class=\"hl-comment\">// ",
                written,
                written,
                b"</span></code></pre>",
            ]
            .concat();
            expect_that!(super::highlight_page(&html)?.html, eq(&expected), "{case}");
        }

        let mixed = b"<p>\xff\xfe \xc3\xa9 \xe9</p>";
        expect_that!(super::highlight_page(mixed)?.html, eq(mixed));
        Ok(())
    }

    /// A block the page never closes ends with the page or where the next block starts, and keeps
    /// its text, highlighted; what follows the next block keeps its markup.
    #[gtest]
    fn keeps_the_text_of_an_unclosed_block() -> eyre::Result<()> {
        let page = highlight_page(indoc! {r#"
            <pre><code class="language-rust">let a = 1;
            // end
        "#})?;
        expect_that!(page.blocks, eq(1));
        expect_that!(
            page.html,
            eq(indoc! {r#"
                <pre><code class="language-rust" data-illumine=""><span class="hl-keyword">let</span> a <span class="hl-operator">=</span> <span class="hl-constant">1</span><span class="hl-punctuation">;</span>
                <span class="hl-comment">// end</span>
            "#})
        );

        let page = highlight_page(indoc! {r#"
            <pre><code class="language-rust">// first
            <pre><code class="language-toml"># second</code></pre>
            <p>After</p>
        "#})?;
        expect_that!(page.blocks, eq(2));
        expect_that!(
            page.html,
            eq(indoc! {r#"
                <pre><code class="language-rust" data-illumine=""><span class="hl-comment">// first</span>
                <span class="hl-comment"># second</span>
                <p>After</p>
            "#})
        );
        Ok(())
    }

    /// Markup the rewriter cannot place for certain, such as an icon's `<title>` inside a
    /// `<select>`, does not keep a page from being highlighted.
    #[gtest]
    fn highlights_a_page_with_ambiguous_markup() -> eyre::Result<()> {
        let page = highlight_page(
            r#"<select><svg><title>x</title></svg></select><pre><code class="language-rust">fn a() {}</code></pre>"#,
        )?;
        expect_that!(page.blocks, eq(1));
        Ok(())
    }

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
        expect_that!(page.html, not(contains_substring(r#""petstore""#)));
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

    /// A block in a language neither tier knows stays exactly as it was, nested markup
    /// included, such as a generator's own highlighting.
    #[gtest]
    fn leaves_unknown_languages_alone() -> eyre::Result<()> {
        let html = r#"<pre><code class="language-nonsense">a &lt; <span style="color: red">b</span></code></pre>"#;
        let page = highlight_page(html)?;

        expect_that!(page.html, eq(html));
        expect_that!(page.blocks, eq(0));
        expect_that!(page.unsupported, elements_are![eq("nonsense")]);
        Ok(())
    }

    /// A class that only contains `language-`, such as `xlanguage-rust`, names no language, so
    /// its block stays exactly as it was, nested markup included.
    #[gtest]
    fn leaves_other_classes_alone() -> eyre::Result<()> {
        let html =
            r#"<pre><code class="xlanguage-rust"><span class="mine">fn</span> a() {}</code></pre>"#;
        let page = highlight_page(html)?;

        expect_that!(page.html, eq(html));
        expect_that!(page.blocks, eq(0));
        expect_that!(page.unsupported, is_empty());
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

    /// A shell session's SGR markers, as hugo-recto writes them, style its output again, its
    /// command is Bash, no escape byte or marker is left, and a second run leaves the marked
    /// block as it is.
    #[gtest]
    fn highlights_a_shell_session_once() -> eyre::Result<()> {
        let html = indoc! {r#"
            <pre><code class="language-console" data-lang="console">$ cargo build
            <span data-sgr="1;33"></span>warning<span data-sgr="0"></span>: unused &amp; <span data-sgr="38;5;10"></span>ok<span data-sgr="0"></span>
            <span data-sgr="?25"></span>plain</code></pre>"#};
        let once = highlight_page(html)?;
        let twice = highlight_page(&once.html)?;

        expect_that!(once.blocks, eq(1));
        expect_that!(
            once.html,
            eq(indoc! {r#"
                <pre><code class="language-console" data-lang="console" data-illumine=""><span class="hl-punctuation">$</span> <span class="hl-function">cargo</span> <span class="hl-parameter">build</span>
                <span class="hl-ansi-bold" style="color: var(--ansi-3)">warning</span>: unused &amp; <span style="color: var(--ansi-10)">ok</span>
                plain</code></pre>"#})
        );
        expect_that!(twice.html, eq(&once.html));
        expect_that!(twice.blocks, eq(0));
        Ok(())
    }

    /// A block a run marked keeps its markup, and an SGR marker outside a shell session goes
    /// with the rest of a block's markup.
    #[gtest]
    fn leaves_marked_blocks_alone() -> eyre::Result<()> {
        let marked = r#"<pre><code class="language-rust" data-illumine=""><span class="mine">fn</span> a() {}</code></pre>"#;
        let page = highlight_page(marked)?;
        expect_that!(page.html, eq(marked));
        expect_that!(page.blocks, eq(0));

        // A C1 control written as an entity is decoded before the session is read, so it goes
        // too.
        let c1 = r#"<pre><code class="language-console">a&#x9b;31mb&#x85;c</code></pre>"#;
        let page = highlight_page(c1)?;
        expect_that!(page.html, contains_substring(">a31mbc</code>"));

        let toml =
            r#"<pre><code class="language-toml"><span data-sgr="31"></span>a = 1</code></pre>"#;
        let page = highlight_page(toml)?;
        expect_that!(page.html, not(contains_substring("data-sgr")));
        expect_that!(page.html, not(contains_substring("\x1b")));
        expect_that!(page.html, contains_substring(r#"data-illumine="""#));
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
        let source = indoc! {"
            fn a() {}  \r

              let s = \"<b>\"; \t
            // end"};
        let escaped = html_escape::encode_text(source);
        let html = format!(r#"<pre><code class="language-rust">{escaped}</code></pre>"#);
        let page = highlight_page(&html)?;

        let inner = page
            .html
            .strip_prefix(r#"<pre><code class="language-rust" data-illumine="">"#)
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

    /// A marker's parameters make an SGR sequence only when they are digits and separators.
    #[gtest]
    fn reads_markers_of_sgr_sequences_only() {
        expect_that!(sgr_sequence("1;38:5:2"), some(eq("\x1b[1;38:5:2m")));
        expect_that!(sgr_sequence(""), some(eq("\x1b[m")));
        expect_that!(sgr_sequence("1m\x1b[2J"), none());
        expect_that!(sgr_sequence("?25"), none());
    }
}
