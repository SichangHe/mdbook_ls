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

logs of `mdbook-ls` and `mdbook-incremental-preview`
- on stderr, off by default except errors
- set `RUST_LOG`, e.g. `RUST_LOG=debug`
    - [syntax](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html)

formatting `docs/`
- [fmtm](https://github.com/SichangHe/fmtm) runs before each commit,
    once switched on in a clone: `git config core.hooksPath .githooks`

🧑 future work
- unit tests so I do not need to test it in the editor on every commit
- integrate with Open Telemetry so I do not need to stare at all the logs
- merge the Neovim setup into
    [nvim-lspconfig](https://github.com/neovim/nvim-lspconfig)
