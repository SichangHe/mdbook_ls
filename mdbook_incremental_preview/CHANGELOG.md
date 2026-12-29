# Changelog
(authored by human unless marked 🤖)
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.3](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.1.2...mdbook_incremental_preview-v0.1.3) - 2026-12-29

### 🤖 Other

- Clearer comments and more tests; no change in behavior.

## [0.1.2](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.1.1...mdbook_incremental_preview-v0.1.2) - 2026-12-29

### 🤖 Fixed

- `Previewer::with_start_errors` also receives errors from building the book; opening the preview again retries a failed first build.

## [0.1.1](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.1.0...mdbook_incremental_preview-v0.1.1) - 2026-12-29

### 🤖 Fixed

- Exit with a clear error when the port is taken or the folder is not a book, instead of retrying without pause.

## [0.1.0](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.9...mdbook_incremental_preview-v0.1.0) - 2026-12-28

### 🤖 Changed

- `PreviewInfo::ForwardSearch` takes an optional listen address, used if it starts the preview.
- License: UPL-1.0 instead of MIT; files adapted from mdBook stay MPL-2.0.

### 🤖 Fixed

- Serve the last complete render during rebuilds, and send responses without delay.

## [0.0.9](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.8...mdbook_incremental_preview-v0.0.9) - 2026-10-07

### Added

- add editor source search and downloadable clients

### 🤖 Added

- Source markers and browser navigation for forward and reverse block search.

### 🤖 Fixed

- Replay open editor buffers after full rebuilds.
- Stop processing reload messages as HTML patches.

### 🤖 Changed

- Use mdBook 0.5.4's renderer for incremental chapter patches.

## [0.0.8](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.7...mdbook_incremental_preview-v0.0.8) - 2025-05-01

### Other

- update to mdbook_fork4ls v0.4.48 & tokio_gen_server

## [0.0.7](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.6...mdbook_incremental_preview-v0.0.7) - 2025-02-18

### Other

- use mdbook 0.4.45

## [0.0.6](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.5...mdbook_incremental_preview-v0.0.6) - 2024-11-07

### Other

- update Cargo.toml dependencies

## [0.0.5](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.4...mdbook_incremental_preview-v0.0.5) - 2024-07-28

### Fixed
- post-processing in patch

## [0.0.4](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.3...mdbook_incremental_preview-v0.0.4) - 2024-06-28

### Added
- *(lsp)* ignore file watch event for opened files
- *(lsp)* open browser at opened chapter
- *(patching)* use `PatchJoinSets`
- *(patching)* `MDBookCore` to overtake&share preprocessing
- *(rebuilding)* two-JoinSet to keep oldest+newest rebuilds;

### Other
- reduce cloning w/ `Arc`
- `LivePatcher` → `Previewer`

## [0.0.3](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.2...mdbook_incremental_preview-v0.0.3) - 2024-06-23

### Added
- feat!(mdbook-incremental-preview): binary take arguments;rename;
- *(live patch)* issues `load` window event on patch
- *(live patch)* only replace `<main>`;rebuild on requesting patched page;

### Other
- *(clean up)* WebSocket connect on path to chapter,

## [0.0.2](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.1...mdbook_incremental_preview-v0.0.2) - 2024-06-21

### Added
- *(avoid copy)* directly serve static files&additional js&css
- *(reload file watcher)* precisely decide;watch `SUMMARY.md`
- *(incremental)* non-blocking async `rebuild_on_change`;
- *(incremental)* async `execute`&`JoinSet` shutdown
- *(incremental)* avoid copying assets in `src/`
- *(performance)* write build artifacts to temporary directory

### Fixed
- *(additional JS/CSS)* correctly serve from files

### Other
- *(release)* mdbook_fork4ls 0.4.41-patch.1
- *(server)* separate static file filters
- *(limitations)* `link` preprocessor does work

## [0.0.1](https://github.com/SichangHe/mdbook_ls/compare/mdbook_incremental_preview-v0.0.0...mdbook_incremental_preview-v0.0.1) - 2024-06-20

### Added
- *(incremental)* avoid copying assets in `src/`
- *(performance)* write build artifacts to temporary directory
- *(incremental)* configurable `execute`
- *(incremental)* patch individual chapter
- replicate handlebars renderer w/ caching;
- *(save rendering state)* copy `hbs_renderer` to `StatefulHtmlHbs` wrapper

### Fixed
- *(incremental)* write patch to correct path
- *(watching theme dir)* watch children
- *(incremental)* watch theme directory
- *(incremantal bin)* open browser after first build, socket address
- *(ci)* fetch submodules
- fix `notify` type import

### Other
- explain incremental preview usage&debugging
- *(incremental)* future work
- only pass in book root not book if possible
- reuse `mdbook` code via `mdbook_fork4ls`
- move book building to `rebuild_on_change`
- copy (mostly) `HtmlHandlebars` renderer for full rendering control
- basics for incremental updates: detect gitignore/config change,
- extract book building
- split source
- avoid double book init
- get file change event not paths;reuse gitingore
- copy mdbook serve into mdbook_incremental_preview
