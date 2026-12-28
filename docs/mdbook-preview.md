# mdBook preview

<!-- authored by human unless marked 🤖 -->

🤖 How the live preview of `mdbook-ls` and `mdbook-incremental-preview`
updates a book, and what it cannot do.

## What triggers what

- Chapter changes are patched individually and pushed to the browser,
    without refresh.
- 🤖 Full rebuilds happen when the `book.toml`, `SUMMARY.md`, theme directory,
    a source file outside the chapter list
    (including Markdown fragments used by `{{#include}}`), or
    an additional JS or CSS file changes, or when preview is stopped and
    reopened.
    Changes to `.gitignore` at the book root also trigger a full rebuild.
    The preview does not filter file events using Git ignore rules.
    <!-- NOTE: We need to rebuild on theme changes because of templates. -->
- 🤖 Build artifacts, including copies of the source directory's assets,
    are stored in a temporary directory.
- 🤖 Refreshing a page keeps the latest unsaved preview.

## Details of patching

When a chapter changes, we push its patched content to
the corresponding browser tabs and replace the contents of their `<main>`
elements.
So, the browser does not reload the page, but updates the content instantly.

🤖 After replacing the content, our injected script dispatches a [`load`
event][load-event] on `document`.
You should listen to this event to rerun any JavaScript code as needed.
An example is below in [the MathJax support section](#mathjax-support).

## Current limitations of patching

- Preprocessors that operate across multiple book item are not supported.
    The results may be incorrect, or the implementation may fall back to
    a full rebuild.
    This is because
    we feed the preprocessors the individual chapters rather than
    the whole book when patching.

    This is irrelevant for most preprocessors, which operate on
    a single chapter.
    Even the `link` preprocessor works because
    it reads the input files directly.
- 🤖 `print.html` is not updated incrementally.
    It is rebuilt when you stop and reopen the preview.
- The book template (`index.hbs`) has to include exactly `{{ content }}` in
    the `<main>` tag (the default),
    otherwise the patching will not work correctly.
    A workaround would be to allow custom injected scripts, but
    I will not implement that unless demanded.
- Search support has been disabled to reduce complexity and overhead.
    It is not that useful for live preview anyway.

## MathJax support

`MathJax.js` is too slow for live preview, so
you should instead consider [mdBook-KaTeX], [client-side KaTeX]
(with a custom script that listens to the `load` event, as mentioned above), or
other alternatives.

If you have to stick with MathJax, please add a custom script that listens to
the `load` event and reruns MathJax, like this
(🤖 list the file under `additional-js` in `book.toml`):

```javascript
document.addEventListener("load", () => MathJax.Hub.Typeset());
```

[client-side KaTeX]: https://katex.org/docs/browser.html
[load-event]: https://developer.mozilla.org/en-US/docs/Web/API/Window/load_event
[mdBook-KaTeX]: https://github.com/lzanini/mdbook-katex
