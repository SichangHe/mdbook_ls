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
- CI tests them, most of them in `browser.cjs`
    - serve the last complete build, never the output folder mdBook empties
    - on a new WebSocket: subscribe first, then compare build IDs, then reload
    - drop events of files being read, or each rebuild starts the next
    - watch folders, not files: editors save by renaming, also over the target
        of a symlink
    - replay edits made during a full rebuild
- no test: a save can keep both length and modification time,
    so do not compare them to skip a rebuild
- known, left as is
    - open pages do not reconnect after the server restarts: reload by hand
    - many full rebuilds in a row once left a page stale until a timeout;
        cause unknown
