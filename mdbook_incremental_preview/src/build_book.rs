use super::*;

pub fn config_book_for_live_reload(book: &mut MDBook) -> Result<()> {
    // Override site-url for local serving of the 404 file
    book.config.set("output.html.site-url", "/")?;
    Ok(())
}

// NOTE: Below is adapted from
// <https://github.com/rust-lang/mdBook/blob/3bdcc0a5a6f3c85dd751350774261dbc357b02bd/src/book/mod.rs>.
// mdBook is licensed under the Mozilla Public License 2.0 (<https://mozilla.org/MPL/2.0/>), as is this file.

pub fn make_render_context(book: &MDBook, build_dir: &Path) -> Result<RenderContext> {
    // We only run the HTML renderer.
    let (preprocessed_book, preprocess_ctx) = book.preprocess_book(&HtmlHandlebars::new())?;

    let mut render_context = RenderContext::new(
        book.root.clone(),
        preprocessed_book,
        book.config.clone(),
        build_dir,
    );
    render_context
        .chapter_titles
        .extend(preprocess_ctx.chapter_titles.borrow_mut().drain());
    let mut html_config = render_context.config.html_config().unwrap_or_default();
    html_config.search = None;
    render_context.config.set("output.html", html_config)?;
    Ok(render_context)
}

/// mdBook's change #3196 breaks this; our fork leaves it out.
#[test]
fn text_before_a_multiline_include_appears_once() -> Result<()> {
    let root = tempfile::tempdir()?;
    let src = root.path().join("src");
    std::fs::create_dir(&src)?;
    std::fs::write(src.join("SUMMARY.md"), "- [Chapter](chapter.md)\n")?;
    std::fs::write(src.join("chapter.md"), "before {{#include part.txt}}\n")?;
    std::fs::write(src.join("part.txt"), "one\ntwo\n")?;
    let context = make_render_context(&MDBook::load(root.path())?, root.path())?;
    let texts: Vec<_> = context.book.chapters().map(|c| &*c.content).collect();
    assert_eq!(texts, ["before one\ntwo\n"]);
    Ok(())
}
