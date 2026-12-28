# `md_render`: the shared Markdown renderer
(authored by agents unless marked 🧑)

Markdown text in, HTML blocks out; used by the live preview and
the website generator
- target: same page body as mdBook 0.5.4 with mdbook-katex
    (`output = "html"`, `include-src`)
    - `tree.rs`, `serialize.rs`, `tokenizer.rs`, `admonitions.rs`
        are adapted from mdBook, MPL-2.0; its icons are GitHub's, MIT;
        the rest is UPL-1.0
    - deliberate difference: `$...$` cannot span paragraphs or list items,
        except inside `\begin...\end`, so
        two prices no longer make a red KaTeX error
    - nor end at a `$` followed by a digit, or by a letter, `_`, `{` or `\`
        with a space before: `$5 and $10`, `$HOME or $PATH`; unlike in Pandoc,
        `$a ⇒ $` stays a formula, since the human's notes have these
    - a TeX command inside, e.g.
        `\times`, marks a formula: it can end before a digit, as in
        `$\times$10`, and wrap onto a line that looks like a list item, as in
        `$\alpha` newline `- b$`
    - YAML front matter is hidden
    - left out: `{{#include}}`, playground, Font Awesome, hidden lines except
        in Rust
    - known harmless differences: KaTeX SVG attributes keep their case and
        come in random order (katex-rs uses a hash map)
- flow: `math::extract` → pulldown-cmark → `tree::build`
    → `serialize::serialize`
    - `extract` finds formulas with mdbook-katex's rules, swaps each for
        `<m-K></m-K>`, so Markdown never sees TeX
        - `to_source` maps positions in the swapped text back; `restore`
            undoes swaps inside literal text, e.g. indented code
    - `MathCache` keeps rendered formulas between calls;
        KaTeX is the slow part

`Options::source_map` (preview only)
- `data-s`, `data-e`: source byte range, on `span`s around text, on images,
    rules and formulas
    - range as long as the text: maps character by character; else (entities,
        smart quotes): the whole piece
- `data-l` on `pre > code`: source position of each line start, so
    it survives syntax highlighting
- all relative to the enclosing `Block::src`, so
    blocks after an edit keep identical HTML
- blocks are the top-level elements, so raw HTML such as `<details>`
    around Markdown stays whole

test: `MD_CORPUS=DIR cargo test -p md_render --config profile.dev.opt-level=1`
checks that every position points at the text shown, for a fixture and
all Markdown under `DIR`
