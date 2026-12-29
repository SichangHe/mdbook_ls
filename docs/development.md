# Development
(authored by agents unless marked 🧑)

layout
- `src/`: `mdbook-ls`, a thin language server around the next crate
- `mdbook_incremental_preview/`: builds, patches and serves an mdBook
- `mdlp/`: language server and viewer for any Markdown file or Slidev deck
- `md_render/`: Markdown renderer `mdlp` uses
- `editors/`: Neovim and VS Code clients

tests
- `cargo test --workspace`, `cargo clippy --workspace`: what CI runs,
    plus a format check with nightly `cargo fmt`
    - building `mdlp` needs `curl`, `tar` and the network
- by hand, with a real editor or browser
    - `mdlp`: [mdlp](mdlp.md)
    - mdBook preview in a browser: [source search](source-search.md)
    - Neovim client: [its design](../editors/nvim/design.md)
    - VS Code client: `npm install && npm test` in `editors/vscode`

past problems: releases
- crates.io rejects git-only dependencies: depend on published crates
    - for mdBook, the `*_fork4ls` crates, published from
        [our fork](https://github.com/SichangHe/rust-lang--mdBook)
    - keep `publish = false` in `md_render` and `mdlp`
- keep `command: release` in `release-plz.yml`:
    its default also opens branches with version bumps, which we do not want
    - so raise versions and write the changelogs by hand
- merging newer mdBook into the fork
    - drop upstream changes that break books, e.g.
        #3196: it repeats the text before a multiline include on every line
    - newer `mdbook-core` returns `Result` from `Config::html_config`:
        `mdbook-ls` stops compiling until it uses `Config::get`
    - take the license correction of the HTML crate, #3144

past problems: tests and builds
- a watcher test that fails now and then waits for the wrong save: events of
    an earlier save arrive late; wait for the save under test
- the preview crate compiles slowly when `warp` route types grow:
    keep `.boxed()` on each route in `web_server.rs`
- Playwright's Chromium does not start, a system library is missing:
    use an installed Chrome, see [source search](source-search.md)

logs of `mdbook-ls` and `mdbook-incremental-preview`
- on stderr, off by default except errors
- set `RUST_LOG`, e.g. `RUST_LOG=debug`
    - [syntax](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html)

formatting `docs/`
- [fmtm](https://github.com/SichangHe/fmtm) runs before each commit,
    once switched on in a clone: `git config core.hooksPath .githooks`
    - a worktree on another disk than `.git`: it formats only the commit and
        says "Invalid cross-device link"; then `git checkout -- FILE`

🧑 future work
- unit tests so I do not need to test it in the editor on every commit
- integrate with Open Telemetry so I do not need to stare at all the logs
- merge the Neovim setup into
    [nvim-lspconfig](https://github.com/neovim/nvim-lspconfig)
