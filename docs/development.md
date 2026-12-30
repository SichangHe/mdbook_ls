# Development
(authored by agents unless marked 🧑)

layout
- `src/`: `mdbook-ls`, a thin language server around the next crate
- `mdbook_incremental_preview/`: builds, patches and serves an mdBook
- `mdlp/`: language server and viewer for any Markdown file or Slidev deck
- `md_render/`: Markdown renderer `mdlp` uses
- `editors/`: Neovim and VS Code clients

tests
- what CI runs
    - `cargo test --workspace`, `cargo clippy --workspace`, and
        a format check with nightly `cargo fmt`
        - building `mdlp` needs `curl`, `tar` and the network
    - mdBook preview in a real browser: [source search](source-search.md)
    - job `package`: what crates.io would refuse, and that
        only the 2 crates meant for it are published
- by hand, with a real editor or browser
    - `mdlp`: [mdlp](mdlp.md)
    - Neovim client: [its design](../editors/nvim/design.md)
    - VS Code client: `npm install && npm test` in `editors/vscode`
        - needs a display, e.g. `Xvnc`, and GTK 3

past problems; CI finds the others
- job `package` fails on a git-only dependency: depend on published crates
    - for mdBook, the `*_fork4ls` crates, published from
        [our fork](https://github.com/SichangHe/rust-lang--mdBook)
- `release-plz` only publishes: raise versions and write the changelogs by
    hand
    - start it by hand: workflow `Release-plz`, once CI passed
    - `mdbook_incremental_preview` breaks its API, e.g.
        a new enum field: raise 0.x, not 0.x.y, or older published `mdbook_ls`
        stop compiling
    - VS Code extension: raise its version, `npm run package`,
        upload the VSIX to the release `editor-bundles-20261006`,
        change its name in both READMEs
- merging newer mdBook into the fork
    - drop upstream changes that break books, e.g.
        #3196, which a test catches
    - take the license correction of the HTML crate, #3144
- a watcher test that fails now and then waits for the wrong save: events of
    an earlier save arrive late; wait for the save under test
- Playwright's Chromium does not start, a system library is missing:
    use an installed Chrome, see [source search](source-search.md)

logs of `mdbook-ls` and `mdbook-incremental-preview`
- on stderr, off by default except errors
- set `RUST_LOG`, e.g. `RUST_LOG=debug`
    - [syntax](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html)

demo videos in the README
- they play inline only if uploaded on GitHub's website, e.g.
    dropped into a new issue that is not submitted; put the link on
    its own line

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
