use super::*;
use notify::{
    event::{AccessKind, AccessMode},
    EventKind, Watcher,
};
use notify_debouncer_mini::DebounceEventResult;

const DEBOUNCER_TIMEOUT: Duration = Duration::from_millis(20);

/// Discard reads before the debouncer loses the event kind.
pub(super) struct ChangeWatcher(RecommendedWatcher);

fn change_event(mut event: notify::Result<notify::Event>) -> Option<notify::Result<notify::Event>> {
    // The debouncer keeps only paths. An empty path cannot name a watched file.
    let Ok(e) = &mut event else {
        return Some(event);
    };
    if e.need_rescan() {
        e.paths = vec![PathBuf::new()];
    } else if matches!(
        e.kind,
        EventKind::Access(
            AccessKind::Open(_) | AccessKind::Read | AccessKind::Close(AccessMode::Read)
        )
    ) {
        return None;
    }
    Some(event)
}

#[test]
fn rescan_requests_a_full_reload_even_without_a_path() -> Result<()> {
    for paths in [vec![], vec![PathBuf::from("book")]] {
        let mut event = notify::Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan);
        event.paths = paths;
        let event = change_event(Ok(event)).context("rescan was discarded")??;
        assert!(matches!(
            watch_message(event.paths),
            RebuildInfo::Rebuild(true)
        ));
    }
    Ok(())
}

pub(super) fn watch_message(paths: Vec<PathBuf>) -> RebuildInfo {
    if paths.iter().any(|p| p.as_os_str().is_empty()) {
        RebuildInfo::Rebuild(true)
    } else {
        RebuildInfo::ChangedPaths(paths)
    }
}

impl Watcher for ChangeWatcher {
    fn new<F: notify::EventHandler>(
        mut handler: F,
        config: notify::Config,
    ) -> notify::Result<Self> {
        RecommendedWatcher::new(
            move |event: notify::Result<notify::Event>| {
                if let Some(event) = change_event(event) {
                    handler.handle_event(event);
                }
            },
            config,
        )
        .map(Self)
    }

    fn watch(&mut self, path: &Path, mode: notify::RecursiveMode) -> notify::Result<()> {
        self.0.watch(path, mode)
    }

    fn unwatch(&mut self, path: &Path) -> notify::Result<()> {
        self.0.unwatch(path)
    }

    fn kind() -> notify::WatcherKind {
        RecommendedWatcher::kind()
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn reading_assets_does_not_trigger_rebuilds() -> Result<()> {
    let root = tempdir()?;
    let dir = root.path();
    let asset = dir.join("image.svg");
    let chapter = dir.join("chapter.md");
    std::fs::write(&asset, "<svg/>")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let _watcher = watch_with::<ChangeWatcher>(
        dir,
        dir,
        &dir.join("theme"),
        &dir.join("book.toml"),
        &[],
        &[],
        tx,
    );
    std::fs::read(&asset)?;
    std::fs::write(&chapter, "# New")?;
    loop {
        let events = rx
            .recv_timeout(Duration::from_secs(3))?
            .map_err(|e| anyhow::anyhow!("{e:?}"))?;
        assert!(!events.iter().any(|event| event.path == asset));
        if events.iter().any(|event| event.path == chapter) {
            return Ok(());
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn watch_survives_replacing_book_toml() -> Result<()> {
    let root = tempdir()?;
    let dir = root.path();
    let src = dir.join("src");
    std::fs::create_dir(&src)?;
    let config = dir.join("book.toml");
    std::fs::write(&config, "[book]")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let _watcher: Debouncer<RecommendedWatcher> =
        watch_file_changes(dir, &src, &dir.join("theme"), &config, &[], &[], tx);
    check_config_saves(&config, &config, rx)
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn watch_symlinked_book_toml() -> Result<()> {
    let root = tempdir()?;
    let dir = root.path().join("book");
    let src = dir.join("src");
    std::fs::create_dir_all(&src)?;
    let target = root.path().join("settings.toml");
    std::fs::write(&target, "[book]")?;
    let config = dir.join("book.toml");
    std::os::unix::fs::symlink(&target, &config)?;
    let (tx, rx) = std::sync::mpsc::channel();
    let _watcher =
        watch_with::<ChangeWatcher>(&dir, &src, &dir.join("theme"), &config, &[], &[], tx);
    check_config_saves(&config, &target, rx)
}

#[cfg(all(test, target_os = "linux"))]
fn check_config_saves(
    config: &Path,
    target: &Path,
    rx: std::sync::mpsc::Receiver<DebounceEventResult>,
) -> Result<()> {
    let wait_for_config = || -> Result<()> {
        loop {
            let events = rx
                .recv_timeout(Duration::from_secs(3))?
                .map_err(|e| anyhow::anyhow!("{e:?}"))?;
            if events.iter().any(|event| event.path == config) {
                break;
            }
        }
        // One save can span batches; the rest must not count for the next save.
        while rx.recv_timeout(DEBOUNCER_TIMEOUT * 10).is_ok() {}
        Ok(())
    };
    for title in ["first", "second"] {
        let tmp = target.with_extension("tmp");
        std::fs::write(&tmp, format!("[book]\ntitle = '{title}'"))?;
        std::fs::rename(tmp, target)?;
        wait_for_config()?;
    }
    std::fs::write(config, "[book]\ntitle = 'edited'")?;
    wait_for_config()
}

pub fn watch_file_changes<F>(
    book_root: &Path,
    src_dir: &Path,
    theme_dir: &Path,
    book_toml: &Path,
    extra_watch_dirs: &[PathBuf],
    additional_assets: &[PathBuf],
    event_handler: F,
) -> Debouncer<RecommendedWatcher>
where
    F: DebounceEventHandler,
{
    watch_with(
        book_root,
        src_dir,
        theme_dir,
        book_toml,
        extra_watch_dirs,
        additional_assets,
        event_handler,
    )
}

pub(super) fn watch_with<W: Watcher>(
    book_root: &Path,
    src_dir: &Path,
    theme_dir: &Path,
    book_toml: &Path,
    extra_watch_dirs: &[PathBuf],
    additional_assets: &[PathBuf],
    mut event_handler: impl DebounceEventHandler,
) -> Debouncer<W> {
    let target = book_toml
        .is_symlink()
        .then(|| book_toml.canonicalize().ok())
        .flatten();
    let target_parent = target
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    let config_path = book_toml.to_path_buf();
    let forward = move |mut events: DebounceEventResult| {
        if let (Some(target), Ok(changes)) = (&target, &mut events) {
            for change in changes {
                if change.path == *target {
                    change.path.clone_from(&config_path);
                }
            }
        }
        event_handler.handle_event(events);
    };
    let config = notify_debouncer_mini::Config::default().with_timeout(DEBOUNCER_TIMEOUT);
    let mut debouncer = match notify_debouncer_mini::new_debouncer_opt::<_, W>(config, forward) {
        Ok(d) => d,
        Err(err) => {
            error!(?err, "Trying to watch files");
            std::process::exit(1)
        }
    };

    let watcher = debouncer.watcher();

    let parents: HashSet<_> = additional_assets
        .iter()
        .filter_map(|asset| book_root.join(asset).parent().map(Path::to_path_buf))
        .chain(book_toml.parent().map(Path::to_path_buf))
        .chain(target_parent)
        .collect();
    for parent in parents {
        if let Err(err) = watcher.watch(&parent, NonRecursive) {
            error!(
                ?parent,
                ?err,
                "Watching book configuration and additional assets"
            );
            std::process::exit(1);
        }
    }

    // Add the source directory to the watcher
    if let Err(err) = watcher.watch(src_dir, Recursive) {
        error!(?src_dir, ?err, "watching");
        std::process::exit(1);
    };

    let _ = watcher.watch(theme_dir, Recursive);

    for dir in extra_watch_dirs {
        let path = book_root.join(dir);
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

pub async fn recv_changed_paths<P: AsRef<Path>>(
    book_root: P,
    maybe_gitignore: &Option<(Gitignore, PathBuf)>,
    rx: &mut mpsc::Receiver<Vec<PathBuf>>,
) -> HashSet<PathBuf> {
    let book_root = book_root.as_ref();
    let first_event = rx.recv().await.unwrap();
    let mut other_events = Vec::with_capacity(rx.len() * 2);
    timeout(
        EVENT_RECEIVE_TIMEOUT,
        rx.recv_many(&mut other_events, usize::MAX),
    )
    .await
    .drop_result();

    std::iter::once(first_event)
        .chain(other_events)
        .flatten()
        .filter_map(|path| {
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
