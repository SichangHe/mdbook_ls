//! Markdown to HTML, the same way as mdBook 0.5.4 with mdbook-katex, shared by the website
//! generator and the live preview. See `docs/md-render.md`.
use pulldown_cmark::{Options as CmarkOptions, Parser};

mod admonitions;
mod math;
mod serialize;
mod tokenizer;
mod tree;

pub use math::MathCache;
#[doc(hidden)]
pub use tokenizer::parse_html as tokens_for_test;

/// How to render; `Options::default()` matches the website's `book.toml`.
#[derive(Clone, Copy)]
pub struct Options<'a> {
    pub smart_punctuation: bool,
    /// Keep source positions: `data-s`/`data-e` on text, code spans, images, math and rules, and
    /// `data-l` on code blocks. All are byte offsets relative to the enclosing `Block::src`.
    pub source_map: bool,
    /// Rewrites link and image destinations that are neither fragments nor have a scheme.
    pub link: &'a dyn Fn(&str) -> String,
}

impl Default for Options<'_> {
    fn default() -> Self {
        Self {
            smart_punctuation: true,
            source_map: false,
            link: &md_to_html,
        }
    }
}

/// A top-level piece of the page. HTML elements never straddle blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Byte offset in the source that the positions in `html` are relative to.
    pub src: usize,
    pub html: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub id: String,
    /// Inner HTML of the heading's `a.header`.
    pub html: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendered {
    pub blocks: Vec<Block>,
    pub headings: Vec<Heading>,
}

impl Rendered {
    /// The whole page body.
    pub fn html(&self) -> String {
        self.blocks.iter().map(|b| b.html.as_str()).collect()
    }
}

/// Changes a relative `page.md#part` to `page.html#part`, as mdBook does.
pub fn md_to_html(link: &str) -> String {
    match link.rfind(".md") {
        Some(at) => {
            let rest = &link[at + 3..];
            let anchor = if rest.starts_with('#') { rest } else { "" };
            format!("{}.html{anchor}", &link[..at])
        }
        None => link.to_string(),
    }
}

/// Renders `source`. `cache` keeps rendered formulas between calls.
pub fn render(source: &str, options: &Options<'_>, cache: &mut MathCache) -> Rendered {
    let math = math::extract(source, cache);
    let mut flags = CmarkOptions::ENABLE_TABLES
        | CmarkOptions::ENABLE_FOOTNOTES
        | CmarkOptions::ENABLE_STRIKETHROUGH
        | CmarkOptions::ENABLE_TASKLISTS
        | CmarkOptions::ENABLE_HEADING_ATTRIBUTES
        | CmarkOptions::ENABLE_DEFINITION_LIST
        | CmarkOptions::ENABLE_GFM;
    flags.set(
        CmarkOptions::ENABLE_SMART_PUNCTUATION,
        options.smart_punctuation,
    );
    let events = Parser::new_ext(&math.markdown, flags).into_offset_iter();
    let tree = tree::build(events, source, &math, options);
    serialize::serialize(&tree, &math, options.source_map)
}
