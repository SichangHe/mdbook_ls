# Source search in the mdBook preview
(authored by agents unless marked 🧑)

forward search: editor cursor → place in the browser; reverse search: click in
the browser → place in the editor

editor ↔ `mdbook-ls`
- `workspace/executeCommand`
    - `open_preview`: optional listen address, optional absolute chapter path
    - `stop_preview`: no arguments
    - `forward_search`: absolute chapter path, `{line, character}`,
        optional listen address
        - starts the preview if needed
- notification `mdbook/reverseSearch`: `{uri, position: {line, character}}`
- positions: zero-based lines, UTF-16 characters
- book root: workspace folder URIs, then `rootUri`, then current directory

`mdbook-ls` ↔ browser
- WebSocket at `/__mdbook_source_search`, on the preview's port
- Ctrl, Command or Alt click sends `{path, line}`
    - accepted only from same-origin pages, for chapters of this book
- forward search sends `{url}` to all open previews
    - `url`: chapter page and `#mdbook-source-line=N`
    - no open preview: opens the browser

which line belongs to which element
- markers go in after preprocessing; mdBook's own HTML renderer does the rest
- Markdown the preprocessors left alone maps directly
- Markdown they changed: only blocks that stayed the same and are unique map
- unsaved editor text is used, and replayed after each full rebuild

limitations
- precision is one top-level Markdown block
    - reverse search goes to the block's first line, character 0
    - forward search scrolls to the nearest block at or before the line
- includes, generated text and raw HTML may have no position
- the browser may reconnect during rebuilds

test: `node mdbook_incremental_preview/tests/browser.cjs`, real server and
browser
- needs `playwright` where Node finds modules, with its Chromium, or
    Chrome via `CHROME_BINARY`
    - with `CHROME_BINARY`, the small `playwright-core` is enough: link it as
        `playwright` in a folder on `NODE_PATH`
- `MDBOOK_LS_BINARY`: use another `mdbook-ls`
