# Changelog
(authored by human unless marked 🤖)
All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.0.10](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.9...mdbook_ls-v0.0.10) - 2026-12-29

### 🤖 Other

- Clearer comments; no change in behavior.

## [0.0.9](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.8...mdbook_ls-v0.0.9) - 2026-12-29

### 🤖 Fixed

- Show an error in the editor when the book cannot be built, e.g. `src/SUMMARY.md` is missing; opening the preview again retries.

## [0.0.8](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.7...mdbook_ls-v0.0.8) - 2026-12-29

### 🤖 Fixed

- Show an error in the editor when the port is taken or the folder is not a book. A taken port used to show the other program's page and fill the log.
- Neovim: say so when `mdbook-ls` is not installed or the file is not in a book, instead of doing nothing.

## [0.0.7](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.6...mdbook_ls-v0.0.7) - 2026-12-28

### 🤖 Changed

- License: UPL-1.0 instead of MIT; files adapted from mdBook stay MPL-2.0.
- Moved the Neovim module to `editors/nvim/lua/mdbook_ls.lua`, so plugin managers can load it.

### 🤖 Fixed

- Forward search no longer opens a new browser tab each time (Neovim, and VS Code extension 0.1.1).

## [0.0.6](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.5...mdbook_ls-v0.0.6) - 2026-10-07

### Added

- add editor source search and downloadable clients

### 🤖 Added

- Downloadable VS Code extension and Neovim 0.11 integration with forward and reverse source search.

### 🤖 Fixed

- Decode workspace and document file URIs correctly, including spaces.
- Preserve unsaved editor content when preview starts or rebuilds.

### 🤖 Changed

- Track the mdBook 0.5.4 fork through pinned Git dependencies.

## [0.0.5](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.4...mdbook_ls-v0.0.5) - 2025-05-01

### Other

- update to mdbook_fork4ls v0.4.48 & tokio_gen_server

## [0.0.4](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.3...mdbook_ls-v0.0.4) - 2025-02-18

### Other

- use mdbook 0.4.45

## [0.0.3](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.2...mdbook_ls-v0.0.3) - 2024-11-07

### Other

- separate workspace for mdbook_fork4ls;update mdbook_fork4ls

## [0.0.2](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.1...mdbook_ls-v0.0.2) - 2024-07-28

### Fixed
- *(rust edition)* for 2024
- post-processing in patch

### Other
- installation instruction

## [0.0.1](https://github.com/SichangHe/mdbook_ls/compare/mdbook_ls-v0.0.0...mdbook_ls-v0.0.1) - 2024-06-28

### Added
- *(lsp)* ignore file watch event for opened files
- *(lsp)* open browser at opened chapter
- Initial LSP implementation ([#3](https://github.com/SichangHe/mdbook_ls/pull/3))
