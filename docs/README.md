# Documentation
(authored by agents unless marked 🧑)

using the programs
- [main README](../README.md): what each program does, installation, commands
- [mdBook preview](mdbook-preview.md): what updates live, what does not,
    MathJax
- [VS Code extension](../editors/vscode/README.md)

how they work
- `mdlp`, preview of any Markdown file or Slidev deck
    - [mdlp](mdlp.md): editor sync, slides, HTTP server, tests
    - [md_render](md-render.md): Markdown → HTML with source positions
- mdBook preview
    - [asset rebuild](asset-rebuild.md): when
        a changed file rebuilds the book; past problems of the watcher and
        the server, read before changing them
    - [source search](source-search.md): jumps between editor and browser,
        LSP protocol
    - [Neovim client](../editors/nvim/design.md),
        [VS Code client](../editors/vscode/design.md)

working on the code
- [development](development.md): layout, tests, logs, formatting, ideas,
    past problems of releases, tests and builds
- [resource usage](../resource_usage.md): CPU, memory and disk of builds,
    tests and previews
