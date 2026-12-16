#!/usr/bin/env -S uv run --script --quiet
# /// script
# requires-python = ">=3.12"
# dependencies = ["playwright==1.65.3"]
# ///
"""Renders the README's hero screenshots, hero.png (dark) and hero-light.png.

Usage: task screenshots, which runs
uv run --script scripts/screenshots/hero.py <illumine binary> docs/screenshots.

Highlights a Rust code block with the illumine binary, colors it with
`illumine css github-light github-dark`, and screenshots it in Chromium at twice the device pixels,
once per color scheme, in Geist Mono where it is installed.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

CODE = """\
use std::collections::HashMap;

/// Counts how often each word occurs in `text`, ignoring case.
pub fn word_counts(text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric());
        if word.is_empty() {
            continue;
        }
        *counts.entry(word.to_lowercase()).or_insert(0) += 1;
    }
    counts
}

fn main() {
    let counts = word_counts("The cat saw the other cat.");
    assert_eq!(counts["cat"], 2);
    println!("{counts:?}");
}"""

PAGE = """<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<link rel="stylesheet" href="illumine.css">
<style>
  :root {{ color-scheme: light dark; }}
  body {{ margin: 0; }}
  pre {{
    margin: 0;
    padding: 28px 32px;
    width: max-content;
    border: 1px solid light-dark(#d0d7de, #3d444d);
    border-radius: 12px;
    background: var(--code-background);
    color: var(--code-text);
    font: 15px/1.7 "Geist Mono", monospace;
  }}
</style>
</head>
<body><pre><code class="language-rust">{code}</code></pre></body>
</html>
"""


def main() -> None:
    illumine, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as site:
        site = Path(site)
        escaped = CODE.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
        (site / "index.html").write_text(PAGE.format(code=escaped))
        css = subprocess.run(
            [illumine, "css", "github-light", "github-dark"],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
        (site / "illumine.css").write_text(css)
        subprocess.run([illumine, "build", site], check=True, capture_output=True)

        with sync_playwright() as playwright:
            browser = playwright.chromium.launch()
            for scheme, name in [("dark", "hero.png"), ("light", "hero-light.png")]:
                page = browser.new_page(device_scale_factor=2, color_scheme=scheme)
                page.goto((site / "index.html").as_uri())
                # The corners outside the rounded border stay transparent, so the page shows.
                page.locator("pre").screenshot(path=out / name, omit_background=True)
                page.close()
            browser.close()


if __name__ == "__main__":
    main()
