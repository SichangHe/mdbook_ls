# Live Markdown previews

<!-- authored by agents unless marked 🧑 -->

See your Markdown in the browser as you type, without saving, and
jump between a place in the text and the same place in the preview.

This repository has 3 programs. Pick one by what you write:

| You write | Use | Editor |
| --- | --- | --- |
| Any Markdown file, or [Slidev](https://sli.dev) slides | [`mdlp`](#mdlp-any-markdown-file) | Neovim |
| An [mdBook](https://rust-lang.github.io/mdBook/) | [`mdbook-ls`](#mdbook-ls-mdbook-projects) | Neovim, VS Code |
| An mdBook, updating only when you save, without jumps | [`mdbook-incremental-preview`](#mdbook-incremental-preview-any-editor) | Any |

All are built from source, so you need [Rust](https://rustup.rs) and
a few minutes; `mdlp` also needs `curl` and `tar`.
The Neovim plugins need Neovim 0.11 or newer.
In other editors, plain Markdown files can be previewed with
[`mdlp` on its own](#mdlp-without-neovim).

## `mdlp`: any Markdown file

[![Neovim beside the browser: the preview updates while typing, follows the cursor, and a click jumps back to the text](https://github.com/SichangHe/mdbook_ls/releases/download/demo-videos/mdlp_demo.gif)](https://github.com/SichangHe/mdbook_ls/releases/download/demo-videos/mdlp_demo.mp4)

The preview follows your cursor to the exact character, and
clicking the preview moves the cursor there.
It renders math with KaTeX, highlights code, and
shows a link's target when you hover over it.

With [lazy.nvim](https://github.com/folke/lazy.nvim):

```lua
{
    "SichangHe/mdbook_ls",
    build = "cargo build --release -p mdlp",
    cmd = { "MdlpPreview", "MdlpStop", "MdlpSync" },
    config = function(plugin)
        vim.opt.rtp:append(plugin.dir .. "/editors/nvim")
        require("mdlp").setup({ cmd = { plugin.dir .. "/target/release/mdlp" } })
    end,
}
```

| In Neovim | |
| --- | --- |
| `:MdlpPreview` | open the preview |
| `:MdlpStop` | stop it |
| `:MdlpSync [on\|off]` | follow the cursor or not |

| In the browser | |
| --- | --- |
| click | move the editor's cursor there; on a link, follow the link |
| Alt+click a link | go to the link's source |
| `[` and `]` | go back and forward |

- **Slides**: `:MdlpPreview` in a Slidev deck runs the Slidev installed in
    that deck.
    Alt+drag an element to try a new position. The deck does not change;
    the old and new position are copied, for you or an AI agent to turn into CSS.
- **Options** for `setup`: `css`, a stylesheet to add; `cursor_delay_ms`.

### `mdlp` without Neovim

```sh
cargo install --git https://github.com/SichangHe/mdbook_ls mdlp
mdlp FILE.md
```

Open the address it prints; the preview updates when you save the file.
Clicking the preview prints the place in the file as `FILE:LINE:COLUMN`.
The port is random unless you set the environment variable `MDLP_PORT`;
slides use the next one.

## `mdbook-ls`: mdBook projects

<https://github.com/SichangHe/mdbook_ls/assets/84777573/f75eb653-a143-4191-9c87-e6cb6064e6bc>

Shows your book with its own theme and preprocessors, and
patches the chapter you are editing as you type.
Changing `book.toml`, `SUMMARY.md`, the theme or an asset rebuilds
the whole book.
Some things do not update live: see [mdBook preview](docs/mdbook-preview.md).

First install the language server, the program the editor plugins talk to:

```sh
cargo install --git https://github.com/SichangHe/mdbook_ls mdbook_ls
```

It goes to `~/.cargo/bin`, which must be on your `PATH`.

### Neovim

With lazy.nvim:

```lua
{
    "SichangHe/mdbook_ls",
    ft = "markdown",
    config = function(plugin)
        vim.opt.rtp:append(plugin.dir .. "/editors/nvim")
        require("mdbook_ls").setup()
    end,
}
```

<details><summary>To use both <code>mdlp</code> and <code>mdbook-ls</code>, use this entry instead.</summary>

```lua
{
    "SichangHe/mdbook_ls",
    build = "cargo build --release -p mdlp",
    ft = "markdown",
    config = function(plugin)
        vim.opt.rtp:append(plugin.dir .. "/editors/nvim")
        require("mdlp").setup({ cmd = { plugin.dir .. "/target/release/mdlp" } })
        require("mdbook_ls").setup()
    end,
}
```

</details>

Open a chapter of a book, then:

- `:MDBookLSOpenPreview` opens the preview at this chapter.
- `:MDBookLSForwardSearch` shows the cursor's place in the preview.
- `:MDBookLSStopPreview` stops the preview.
- Ctrl, Command or Alt+click in the browser jumps back to the text.

The preview is at `127.0.0.1:33000`; to change this, use
`setup({ address = "127.0.0.1:PORT" })`.
Each book you preview at the same time needs its own port.

### VS Code

Download `mdbook-ls-0.1.1.vsix` from the
[editor extensions release](https://github.com/SichangHe/mdbook_ls/releases/tag/editor-bundles-20261006)
and install it with **Extensions: Install from VSIX**.
Open the folder that has `book.toml`, open a chapter, and
run **mdBook: Open Preview**.
[More about the extension](editors/vscode/README.md).

## `mdbook-incremental-preview`: any editor

Like `mdbook serve`, but it patches only the chapter you saved instead of
rebuilding the whole book, so updates are instant.

```sh
cargo install --git https://github.com/SichangHe/mdbook_ls mdbook_incremental_preview --features build-binary
```

Run `mdbook-incremental-preview` in the folder that has `book.toml`.
It opens the book in your browser, at `127.0.0.1:3000` unless you
set `--port`.

## More

- [Documentation](docs/README.md): how everything works, and how to develop it
- [Changelog](CHANGELOG.md)
- 🧑 I welcome high-quality issues and pull requests.
- License: [Universal Permissive License 1.0](LICENSE), except files that say
    they are adapted from mdBook, which are under the
    [Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/)
