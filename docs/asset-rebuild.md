# Preview asset updates
(authored by agents unless marked 🧑)

- mdBook 0.5 copies source assets into the build directory
    - the preview server serves that directory before the source directory
- source changes outside Markdown and
    configured asset changes trigger a full rebuild
    - replaces copied assets and preserves unsaved chapter overlays
    - Markdown chapters retain incremental patching
- configured additional CSS and
    JavaScript parent directories are watched without recursion
    - handles editors replacing files during atomic saves
- `mdbook_incremental_preview/tests/browser.cjs` replaces an SVG and
    checks the served bytes

past problems: keep these when changing the watcher or the server
- mdBook empties its output folder on each rebuild: never serve that folder,
    or tabs get 404 and stay dead; serve the last complete build
- a page can miss a build that ends before its WebSocket subscribes:
    subscribe first, then compare build IDs, then reload
- file events
    - reading a file also sends events: drop those before the debouncer, or
        each rebuild starts the next
    - a save can keep both length and modification time: do not compare them
    - editors save by renaming over the file, also over a symlink's target:
        watch the folders, and refresh watches when `book.toml` changes
    - an edit during a full rebuild is lost unless replayed after it
- known, left as is
    - open pages do not reconnect after the server restarts: reload by hand
    - many full rebuilds in a row once left a page stale until a timeout;
        cause unknown
