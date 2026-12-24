# `mdlp`: Markdown live preview
(authored by agents unless marked 🧑)

🧑 "a custom markdown preview thing built into my new Vim setup.
That would have all the goodies that we talked about."

Language server that shows any Markdown file in the browser, in sync both ways;
built like [ltxp](https://github.com/SichangHe/latex_live_preview)
- editor → `mdlp` (`mdlp/src/main.rs`, one actor owning all state)
    → server-sent events → `mdlp/viewer/viewer.js`
    - the editor sends the whole text on each change;
        waiting messages are drained before rendering, so
        only the newest text renders
    - `md_render` makes blocks; `update_event` sends only the changed run of
        blocks plus all block starts
- cursor → preview: notification `mdlp/cursor`, then event `reveal` with
    a byte offset; the viewer picks the element with the nearest source range
    - text: caret on the exact character; formulas and images: box
    - cursor in another file: viewers go there
- click → editor: the viewer posts a byte offset, the server asks for
    `window/showDocument`
    - formulas: matches the clicked letter with the same letter in the TeX,
        skipping command names
    - links: a click follows them, Alt+click goes to the source
- hovering a link to a heading, footnote or
    project Markdown file shows its target
- files not open in the editor are checked on disk twice a second, only while
    shown
- open files changed by another program, e.g.
    an agent: Neovim 0.13 reloads them itself; older versions need `:checktime`

Slidev decks (`mdlp/src/slides.rs`, `mdlp/slidev/`): 🧑
"I would like all the preview stuff we have to
have bidirectional synchronization. ...
This would include slidev, Markdown, and so on"
- `:MdlpPreview` in a deck starts the deck's own installed Slidev with
    one more Vite plugin; the deck needs no change
    - `deck_of` decides which deck a file belongs to: a `slides.md`,
        a file with `theme:` in its front matter, or a file they import;
        notes beside a deck are plain Markdown
    - `mdlp` ↔ `serve.js` (Node): JSON lines; `serve.js` ↔ `client.js`
        (page): Vite's own websocket
- unsaved text: the plugin replaces what Slidev reads on a change;
    settings read only at startup restart Slidev on the same port, once saved
    - `serve.js` passes on
        a change only once the page has loaded the one before, else
        Vite can keep a slide's old text
- positions: `match.js`
    matches 40 letters around the spot between the slide's source lines and
    its rendered text, since Slidev rewrites Markdown too much to
    track positions
    - ties go to the place nearest in proportion; in formulas and
        component attributes, the nearest text around
    - cursor on a later click step: steps forward until it shows
- clicks on links and buttons keep working; Alt+click goes to their source
- 🧑 "I can drag elements in slide dev output. ...
    Give some sort of position ...
    we'll have agents, uh, look at pixel information and.
    Fit it with some regular CSS."
    - Alt+drag moves an element on screen only, and copies its text,
        source line, and old and new place in slide pixels, to paste to
        an agent; all drags since the last edit are copied together,
        one line each
    - what one component draws, e.g.
        a chart, moves whole; Markdown inside a component's tag moves on
        its own
    - elements without text, e.g.
        images, are found by file name, then by order among the slide's tags;
        if neither fits, the copied text says the line is unknown
    - the agent writes regular CSS; any edit puts dragged elements back where
        the source has them
- opening the deck with plain `slidev`, e.g. to present, has none of this

`mdlp/src/http.rs` serves 127.0.0.1 only
- refuses requests from other websites (`Host`, `Origin`), hidden files, and
    files outside the root (closest folder with `.git`)
- scripts inside documents do not run

`mdlp/build.rs` embeds KaTeX's styles and highlight.js, downloaded from npm by
checksum
- KaTeX's version there must match the HTML `katex-rs` writes

test: `cd mdlp/test && npm install`, `cargo build -p mdlp`, then
`node mdlp/test/e2e.mjs [FILE.md]`: real Neovim and Chrome; exact cursor and
clicks, typing delay, popups, file access
- a real document as `FILE.md` must pass too
- Slidev: `npm install` in `mdlp/test/deck`, then
    `node mdlp/test/slides.mjs [SLIDES.md]`; passes on Slidev 52 and 53

not yet: `{{#include}}`, images changing on disk, editors other than Neovim
