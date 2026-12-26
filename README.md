# mdBook Language Server

(authored by human unless marked 🤖)

mdBook-LS provides a language server to preview mdBook projects live,
patching the edited chapter instantly and asynchronously as you type in
your editor.

## mdBook-LS Features

<https://github.com/SichangHe/mdbook_ls/assets/84777573/f75eb653-a143-4191-9c87-e6cb6064e6bc>

- **Live preview**: Instantly see the latest preview as you type in the editor.
- **Asynchronous patching**: No blocking your editor; under high load,
    always tries to render the latest version while
    showing intermediate feedbacks, using [a two-JoinSet].
- **Peripheral watching**:
    Change the important files of your project (`.gitignore`, `book.toml`,
    `SUMMARY.md`, and the theme directory) and see the book fully rebuilt;
    it reloads the file watcher and the web server as needed.
    🤖 So does changing an asset or an additional JS or CSS file.
- 🤖 Refresh a patched page to retain the latest unsaved preview.
    Stop and reopen the preview to force a full rebuild.

## Editor Setup

<details><summary>Installation with, e.g., Cargo.</summary>

```sh
cargo install --git https://github.com/SichangHe/mdbook_ls mdbook_ls
```

</details>

### ✅ NeoVim setup with LSPConfig

Please paste the below `register_mdbook_ls` function in
your Nvim configuration, call it, and then set up `mdbook_ls`
like any other LSPConfig language server. [Please see my config for an
example](https://github.com/SichangHe/.config/blob/a01e81bb84dd24ef350882e912d56feb1c3ef9db/nvim/lua/plugins/lsp.lua#L256).

The snippet provides two Vim commands: `MDBookLSOpenPreview`
starts the preview (if not already started) and
opens the browser at the chapter you are editing; `MDBookLSStopPreview`
stops updating the preview (Warp may keep serving on
the port despite being cancelled).

<details>
<summary>The <code>register_mdbook_ls</code> function.</summary>

```lua
local function register_mdbook_ls()
    local lspconfig = require('lspconfig')
    local function execute_command_with_params(params)
        local clients = lspconfig.util.get_lsp_clients {
            bufnr = vim.api.nvim_get_current_buf(),
            name = 'mdbook_ls',
        }
        for _, client in ipairs(clients) do
            client.request('workspace/executeCommand', params, nil, 0)
        end
    end
    local function open_preview()
        local params = {
            command = 'open_preview',
            arguments = { "127.0.0.1:33000", vim.api.nvim_buf_get_name(0) },
        }
        execute_command_with_params(params)
    end
    local function stop_preview()
        local params = {
            command = 'stop_preview',
            arguments = {},
        }
        execute_command_with_params(params)
    end

    require('lspconfig.configs').mdbook_ls = {
        default_config = {
            cmd = { 'mdbook-ls' },
            filetypes = { 'markdown' },
            root_dir = lspconfig.util.root_pattern('book.toml'),
        },
        commands = {
            MDBookLSOpenPreview = {
                open_preview,
                description = 'Open mdBook-LS preview',
            },
            MDBookLSStopPreview = {
                stop_preview,
                description = 'Stop mdBook-LS preview',
            },
        },
        docs = {
            description = [[The mdBook Language Server for previewing mdBook projects live.]],
        },
    }
end
```

</details>

I plan to merge this into [nvim-lspconfig] in the future.

### 🤖 Visual Studio Code

Install the downloadable VSIX using **Extensions: Install from VSIX**.
See [the extension instructions](editors/vscode/README.md) for packaging,
server configuration, and preview commands.

### 🤖 Neovim forward and reverse search

For Neovim 0.11+, put [mdbook_ls.lua](editors/nvim/mdbook_ls.lua) on your Lua
module path and call `require('mdbook_ls').setup()`.
`MDBookLSForwardSearch` reveals the cursor in the preview.
The module also registers `MDBookLSOpenPreview` and `MDBookLSStopPreview`.
The browser sends reverse search through the language server to the editor.

## 🤖 `mdlp`: live preview for any Markdown file

Shows Markdown in the browser while you type, without saving and without mdBook.
The preview follows the cursor to the exact character, and clicking the preview
moves the cursor there. Hover over a link to see its target. See
[how it works](docs/mdlp.md).
[Slidev](https://sli.dev) decks work the same way: `:MdlpPreview` in a deck runs
its installed Slidev.
Alt+drag an element to copy its old and new position, for an agent to fit with CSS.

Neovim 0.11+ with lazy.nvim; building needs Rust, `curl` and `tar`:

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

- `:MdlpPreview` opens the preview, `:MdlpStop` stops it,
    `:MdlpSync [on|off]` toggles following the cursor.
- In the browser, `[` and `]` go back and forward, and Alt+click on a link goes
    to its source.
- Options for `setup`: `css` (a stylesheet to add), `cursor_delay_ms`.
- Without an editor: `mdlp FILE.md`. `MDLP_PORT` fixes the port;
    slides use the next one.

## mdBook Incremental Preview

mdBook-Incremental-Preview powers the live preview feature of mdBook-LS.
It can also be used standalone if you only wish to update the preview on
file saves.

mdBook-Incremental-Preview provides incremental preview building for
mdBook projects.
Unlike `mdbook watch` or `mdbook serve`, which are inefficient because
they rebuild the whole book on file changes, `mdBook-incremental-preview`
only patches the changed chapters, thus producing instant updates.

### Usage of mdBook Incremental Preview

🤖 The installation above does not include this program. Install it with:

```sh
cargo install --git https://github.com/SichangHe/mdbook_ls mdbook_incremental_preview --features build-binary
```

At your project root, run:

```sh
mdbook-incremental-preview
```

It has basically the same functionality as `mdbook serve` but incremental:

- Chapter changes are patched individually and pushed to the browser,
    without refresh.
- 🤖 Full rebuilds happen when the `book.toml`, `SUMMARY.md`,
    theme directory, a source file outside the chapter list (including
    Markdown fragments used by `{{#include}}`), or
    an additional JS or CSS file changes, or when preview is stopped and
    reopened.
    Changes to `.gitignore` at the book root also trigger a full rebuild.
    The preview does not filter file events using Git ignore rules.
    <!-- NOTE: We need to rebuild on theme changes because of templates. -->
- 🤖 Build artifacts, including copies of the source directory's assets, are
    stored in a temporary directory.

### Details of patching

When a chapter changes, we push its patched content to
the corresponding browser tabs and replace the contents of their `<main>`
elements.
So, the browser does not reload the page, but updates the content instantly.

🤖 After replacing the content, our injected script dispatches a [`load`
event][load-event] on `document`.
You should listen to this event to rerun any JavaScript code as needed.
An example is below in [the MathJax support section](#mathjax-support).

### Current limitations of patching

- Preprocessors that operate across multiple book item are not supported.
    The results may be incorrect, or the implementation may fall back to
    a full rebuild.
    This is because
    we feed the preprocessors the individual chapters rather than
    the whole book when patching.

    This is irrelevant for most preprocessors, which operate on
    a single chapter.
    Even the `link` preprocessor works because
    it reads the input files directly.
- 🤖 `print.html` is not updated incrementally.
    It is rebuilt when you stop and reopen the preview.
- The book template (`index.hbs`) has to include exactly `{{ content }}` in
    the `<main>` tag (the default),
    otherwise the patching will not work correctly.
    A workaround would be to allow custom injected scripts, but
    I will not implement that unless demanded.
- Search support has been disabled to reduce complexity and overhead.
    It is not that useful for live preview anyway.

### MathJax support

`MathJax.js` is too slow for live preview, so
you should instead consider [mdBook-KaTeX], [client-side KaTeX]
(with a custom script that listens to the `load` event, as mentioned above), or
other alternatives.

If you have to stick with MathJax, please add a custom script that listens to
the `load` event and reruns MathJax, like this:

```javascript
document.addEventListener("load", () => MathJax.Hub.Typeset());
```

## Debugging

We use `tracing-subscriber` with the `env-filter` feature to
emit logs[^tracing-env-filter].
Please configure the log level by setting the `RUST_LOG` environment variable.

## Contributing

I welcome high-quality issues and pull requests.

🤖 [fmtm](https://github.com/SichangHe/fmtm) formats the Markdown in `docs/`
before each commit.
To switch this on, run once in each clone:

```sh
git config core.hooksPath .githooks
```

## Future work

- Unit tests so I do not need to test it in the editor on every commit.
- Integrate with Open Telemetry so I do not need to stare at all the logs.

[^tracing-env-filter]: <https://docs.rs/tracing-subscriber/latest/tracing_subscriber/#feature-flags>

[a two-JoinSet]: https://docs.rs/tokio_two_join_set/latest/tokio_two_join_set/struct.TwoJoinSet.html
[client-side KaTeX]: https://katex.org/docs/browser.html
[load-event]: https://developer.mozilla.org/en-US/docs/Web/API/Window/load_event
[mdBook-KaTeX]: https://github.com/lzanini/mdbook-katex
[nvim-lspconfig]: https://github.com/neovim/nvim-lspconfig
