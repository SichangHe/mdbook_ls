# `mdlp`: Markdown live preview
(authored by agents unless marked 🧑)

🧑 "a custom markdown preview thing built into my new Vim setup. That would have all the goodies that we talked about."

Language server that shows any Markdown file in the browser, in sync both ways; built like [ltxp](https://github.com/SichangHe/latex_live_preview)
- editor → `mdlp` (`mdlp/src/main.rs`, one actor owning all state) → server-sent events → `mdlp/viewer/viewer.js`
    - the editor sends the whole text on each change; waiting messages are drained before rendering, so only the newest text renders
    - `md_render` makes blocks; `update_event` sends only the changed run of blocks plus all block starts
- cursor → preview: notification `mdlp/cursor`, then event `reveal` with a byte offset; the viewer picks the element with the nearest source range
    - text: caret on the exact character; formulas and images: box
    - cursor in another file: viewers go there
- click → editor: the viewer posts a byte offset, the server asks for `window/showDocument`
    - formulas: matches the clicked letter with the same letter in the TeX, skipping command names
    - links: a click follows them, Alt+click goes to the source
- hovering a link to a heading, footnote or project Markdown file shows its target
- files not open in the editor are checked on disk twice a second, only while shown

`mdlp/src/http.rs` serves 127.0.0.1 only
- refuses requests from other websites (`Host`, `Origin`), hidden files, and files outside the root (closest folder with `.git`)
- scripts inside documents do not run

`mdlp/build.rs` embeds KaTeX's styles and highlight.js, downloaded from npm by checksum
- KaTeX's version there must match the HTML `katex-rs` writes

test: `cd mdlp/test && npm install`, `cargo build -p mdlp`, then `node mdlp/test/e2e.mjs [FILE.md]`: real Neovim and Chrome; exact cursor and clicks, typing delay, popups, file access
- a real document as `FILE.md` must pass too

not yet: Slidev, `{{#include}}`, images changing on disk, editors other than Neovim
