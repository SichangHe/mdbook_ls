use super::*;

const DEBOUNCER_TIMEOUT: Duration = Duration::from_millis(20);

pub fn watch_file_changes<F>(book: &MDBook, event_handler: F) -> Debouncer<RecommendedWatcher>
where
    F: DebounceEventHandler,
{
    let mut debouncer = match notify_debouncer_mini::new_debouncer(DEBOUNCER_TIMEOUT, event_handler)
    {
        Ok(d) => d,
        Err(err) => {
            error!(?err, "Trying to watch files");
            std::process::exit(1)
        }
    };

    let watcher = debouncer.watcher();

    // Add the source directory to the watcher
    if let Err(err) = watcher.watch(&book.source_dir(), Recursive) {
        error!(source_dir = ?book.source_dir(), ?err, "watching");
        std::process::exit(1);
    };

    let _ = watcher.watch(&book.theme_dir(), Recursive);

    // Add the book.toml file to the watcher if it exists
    let _ = watcher.watch(&book.root.join("book.toml"), NonRecursive);

    for dir in &book.config.build.extra_watch_dirs {
        let path = book.root.join(dir);
        let canonical_path = path.canonicalize().unwrap_or_else(|err| {
            error!(?path, ?err, "Watching extra directory");
            std::process::exit(1);
        });

        if let Err(err) = watcher.watch(&canonical_path, Recursive) {
            error!(?canonical_path, ?err, "Watching extra directory",);
            std::process::exit(1);
        }
    }

    info!("Listening for file changes.");
    debouncer
}

const EVENT_RECEIVE_TIMEOUT: Duration = Duration::from_millis(50);

pub fn recv_changed_paths<P: AsRef<Path>>(
    book_root: P,
    maybe_gitignore: &Option<(Gitignore, PathBuf)>,
    rx: &Receiver<notify::Result<Vec<DebouncedEvent>>>,
) -> HashSet<PathBuf> {
    let book_root = book_root.as_ref();
    let first_event = rx.recv().unwrap();
    sleep(EVENT_RECEIVE_TIMEOUT);
    let other_events = rx.try_iter();

    std::iter::once(first_event)
        .chain(other_events)
        .filter_map(|maybe_events| match maybe_events {
            Ok(events) => {
                trace!(len_events = events.len(), "Received events");
                Some(events)
            },
            Err(err) => {
                warn!(?err, "Watching for changes");
                None
            }
        })
        .flatten()
        .filter_map(|event| {
            let path = event.path;
            // If we are watching files outside the current repository (via extra-watch-dirs), then they are definitionally
            // ignored by gitignore. So we handle this case by including such files into the watched paths list.
            match path.starts_with(book_root) {
                true if matches!(
                    maybe_gitignore, Some((ignore, ignore_root)) if is_ignored_file(ignore, ignore_root, &path)
                ) => None,
                _ => Some(path),
            }
        })
        .collect()
}

pub fn debounce_event_paths<I: IntoIterator<Item = DebouncedEvent>, P: AsRef<Path>>(
    events: I,
    maybe_gitignore: &Option<(Gitignore, PathBuf)>,
    book_root: P,
) -> HashSet<PathBuf> {
    let book_root = book_root.as_ref();
    events.into_iter().filter_map( |event| {
            let path = event.path;
            // If we are watching files outside the current repository (via extra-watch-dirs), then they are definitionally
            // ignored by gitignore. So we handle this case by including such files into the watched paths list.
            match path.starts_with(book_root) {
                true if matches!(
                    maybe_gitignore, Some((ignore, ignore_root)) if is_ignored_file(ignore, ignore_root, &path)
                ) => None,
                _ => Some(path),
            }
        }
        ).collect()
}
