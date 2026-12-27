# Resource usage
(authored by agents unless marked 🧑)

Read from the code on 2026-12-23 at `841440c`; peak RAM of a whole build is not measured.

## Build and tests
- Cargo writes dependencies, intermediate objects and binaries under `target/`; release builds use LTO
- 2026-12-27 at `ed4ebac`, one Cargo job: the first debug build of the preview crate takes 1.5 min; compiling that crate alone peaks at 0.45 GB RAM; debug build, clippy and tests of the workspace together leave 1.4 GB on disk
- `mdlp/build.rs` downloads two npm tarballs (about 2 MB) and unpacks them, once each for debug and release builds
- CI runs `cargo test --workspace`, `cargo clippy --workspace` and a format check; on a shared machine, use one Cargo job and one test thread
- no `Cargo.lock` is tracked: review resolved build scripts and macros before building
- `md_render`: the corpus test (`MD_CORPUS=DIR`) reads all Markdown under `DIR`, on 4 threads; the `render` example also uses 4
- by hand only, each starts an editor or browser with a server
    - `mdlp/test/e2e.mjs`: headless Chrome and Neovim, under a minute, removes its temporary folder; `slides.mjs` adds Slidev
    - `mdlp/test`'s packages take about 850 MB
    - `browser.cjs`, `editors/nvim/test.lua` and the VS Code test (downloads VS Code) drive `mdbook-ls`

## `mdlp`
- 2026-12-26 at `f607054`, debug build, 3,600 unsaved random edits in a 20 KB note with formulas, 20 ms requested between edits. Server RSS in KiB every 600 edits starting at 0 was 9,088, 12,980, 15,836, 16,872, 18,224, 18,308, 18,792. This accelerated run does not establish a memory bound.
- renders only on edits, one core for milliseconds each; keeps up to 20,000 rendered formulas
- polls only shown files that are not open in the editor, twice a second
- writes nothing to disk itself; a Slidev deck adds a Node and Vite process, not measured

## mdBook preview
- the review build writes 1 build ID per full render and reads it on each live patch connection from a versioned page
- external preprocessors that the book configures run as programs
- a full rebuild renders the whole book into a temporary directory (under `TMPDIR`), copies the source directory's assets there and rewrites every HTML file; one runs at a time
    - Linux check 2026-12-26 at `16f16b7`. The preview keeps the last good build during rendering and retains older builds while responses stream. Budget for 2 copies plus any pinned by slow clients. SIGKILL bypasses cleanup.
    - With 1 chapter and an 8 MiB asset, 6 edits each wrote 9.25–9.27 MB according to process `wchar`, similar to `75835d8`. This includes sockets and temporary files on tmpfs, not a physical disk measurement.
- each chapter patch (on edit or save) also renders into a new temporary directory, writing the theme's files and copying every non-Markdown source file
    - so disk writes while typing grow with the size of the book's assets; try it on a small book
- stop the watcher and server after a check
