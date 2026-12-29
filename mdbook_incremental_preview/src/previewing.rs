use super::*;

pub type IgnoredPaths = Arc<RwLock<HashSet<PathBuf>>>;

pub struct Previewer {
    build_temp_dir: TempDir,
    book_root: Arc<Path>,
    socket_address: SocketAddr,
    open_browser_at: Option<PathBuf>,
    versions: HashMap<PathBuf, i32>,
    contents: HashMap<PathBuf, String>,
    ignored_paths: IgnoredPaths,
    patch_registry: Option<(
        JoinHandle<ActorRunResult<PatchRegistry>>,
        ActorRef<PatchRegistry>,
    )>,
    rebuilder: Option<(JoinHandle<ActorRunResult<Rebuilder>>, ActorRef<Rebuilder>)>,
    server: Option<JoinHandle<()>>,
    reverse_search: Option<mpsc::Sender<SearchLocation>>,
    start_errors: Option<mpsc::Sender<String>>,
    forward_search: broadcast::Sender<String>,
}

impl Previewer {
    pub fn try_new() -> Result<Self> {
        Ok(Self {
            build_temp_dir: tempdir()?,
            book_root: Path::new("").into(),
            socket_address: ([127, 0, 0, 1], 3000).into(),
            open_browser_at: Some("".into()),
            versions: Default::default(),
            contents: Default::default(),
            ignored_paths: Default::default(),
            patch_registry: None,
            rebuilder: None,
            server: None,
            reverse_search: None,
            start_errors: None,
            forward_search: broadcast::channel(8).0,
        })
    }

    /// Send browser modifier-click source positions to the editor.
    pub fn with_reverse_search(mut self, sender: mpsc::Sender<SearchLocation>) -> Self {
        self.reverse_search = Some(sender);
        self
    }

    /// Send why the preview cannot start or build here.
    /// Without this, being unable to start ends the actor with the error.
    pub fn with_start_errors(mut self, sender: mpsc::Sender<String>) -> Self {
        self.start_errors = Some(sender);
        self
    }

    /// Start, unless the user has to fix something first.
    async fn try_start(&mut self, env: &ActorRef<Self>) -> Result<()> {
        if let Err(err) = check_can_start(&self.book_root, self.socket_address) {
            let Some(sender) = &self.start_errors else {
                return Err(err);
            };
            error!(?err, "Cannot start the preview.");
            sender.send(format!("{err:#}")).await.drop_result();
            return Ok(());
        }
        self.start(env).await;
        Ok(())
    }

    /// This function does not check if the actors and
    /// tasks have already been started;
    /// the caller is responsible for stopping them.
    async fn start(&mut self, env: &ActorRef<Self>) {
        let (info_tx, info_rx) = mpsc::channel(8);
        info!(?self.socket_address, ?self.open_browser_at, "Starting live patching.");

        let (publish, current) = watch::channel(None);
        let mut rebuilder = Rebuilder::new(
            self.book_root.clone(),
            self.build_dir().into(),
            self.socket_address,
            info_tx.clone(),
            self.get_or_make_patch_registry(env),
            self.open_browser_at.take(),
            (
                self.ignored_paths.clone(),
                self.forward_search.clone(),
                self.contents.clone(),
            ),
        );
        rebuilder.publish = Some(publish);
        rebuilder.errors = self.start_errors.clone();
        yield_now().await;
        let (handle, rebuilder_ref) =
            rebuilder.spawn_with_token(env.cancellation_token.child_token());
        self.rebuilder = Some((handle, rebuilder_ref.clone()));

        // TODO: Rid `serve_reloading` and combine the functionality into
        // `LivePatcher`.
        yield_now().await;
        self.server = Some(spawn(serve_reloading(
            self.socket_address,
            BuildDir(self.build_dir().to_owned(), Some(current)),
            info_rx,
            self.get_or_make_patch_registry(env),
            self.reverse_search.clone(),
            self.forward_search.clone(),
        )));
    }

    fn build_dir(&self) -> &Path {
        self.build_temp_dir.path()
    }

    async fn stop(&mut self) {
        self.maybe_stop_web_server();
        if let Some(handle) = mem::take(&mut self.server) {
            handle.await.drop_result();
        }
        if let Some((handle, actor_ref)) = mem::take(&mut self.rebuilder) {
            let msg = "shutting down the Rebuilder.";
            shut_down_actor_n_log_err::<Rebuilder>(handle, actor_ref, msg).await;
        }
        if let Some((_, actor_ref)) = &self.patch_registry {
            if let Err(err) = actor_ref.cast(PatchRegistryRequest::Clear).await {
                warn!(?err, "PatchRegistry died. Marking it dead.");
                let (handle, actor_ref) = mem::take(&mut self.patch_registry).unwrap();
                let msg = "shutting down the PatchRegistry.";
                shut_down_actor_n_log_err::<PatchRegistry>(handle, actor_ref, msg).await;
            }
        }
    }

    fn maybe_stop_web_server(&self) {
        if let Some(handle) = &self.server {
            debug!("Stopping web server.");
            handle.abort();
        }
    }

    fn get_or_make_patch_registry(&mut self, env: &ActorRef<Self>) -> ActorRef<PatchRegistry> {
        if let Some((_, actor_ref)) = &self.patch_registry {
            actor_ref.clone()
        } else {
            let (handle, actor_ref) =
                PatchRegistry::default().spawn_with_token(env.cancellation_token.child_token());
            self.patch_registry = Some((handle, actor_ref.clone()));
            actor_ref
        }
    }
}

fn check_can_start(book_root: &Path, socket_address: SocketAddr) -> Result<()> {
    if !book_root.join("book.toml").exists() && !book_root.join("src/SUMMARY.md").exists() {
        bail!(
            "No mdBook here: `{}` has no `book.toml`.",
            book_root.display()
        );
    }
    std::net::TcpListener::bind(socket_address).with_context(|| {
        format!(
            "Cannot listen on {socket_address}; is another preview using it? Choose another port"
        )
    })?;
    Ok(())
}

impl Actor for Previewer {
    type Call = ();
    type Cast = PreviewInfo;
    type Reply = ();
    async fn handle_cast(&mut self, msg: Self::Cast, env: &mut ActorEnv<Self>) -> Result<()> {
        match msg {
            PreviewInfo::ForwardSearch {
                socket_address,
                path,
                line,
                character,
            } => {
                if self.rebuilder.is_none() {
                    _ = socket_address.map(|v| self.socket_address = v);
                    self.open_browser_at = None;
                    self.try_start(&env.ref_).await?;
                }
                if let Some((_, rebuilder)) = &self.rebuilder {
                    rebuilder
                        .cast(RebuildInfo::ForwardSearch(SearchLocation {
                            path,
                            line,
                            character,
                        }))
                        .await?;
                }
            }
            PreviewInfo::BookRoot(book_root) if book_root == *self.book_root => {
                debug!(?book_root, "Ignoring unchanged.");
            }
            PreviewInfo::BookRoot(book_root) => {
                debug!(?book_root, "Updating.");
                self.book_root = book_root.into();
                if self.rebuilder.is_some() {
                    info!("Restarting live patching.");
                    self.stop().await;
                    self.try_start(&env.ref_).await?;
                }
            }
            PreviewInfo::OpenPreview {
                socket_address,
                open_browser_at,
            } => {
                debug!(?socket_address, ?open_browser_at, "Opening preview.");
                _ = socket_address.map(|v| self.socket_address = v);
                _ = open_browser_at.map(|v| self.open_browser_at = Some(v));
                match &self.rebuilder {
                    Some((_, ref_)) => {
                        info!("Already started live patching; not restarting.");
                        if let Some(open_browser_at) = mem::take(&mut self.open_browser_at) {
                            let msg = RebuildInfo::OpenBrowser(open_browser_at);
                            ref_.cast(msg).await.drop_result();
                        }
                    }
                    None => self.try_start(&env.ref_).await?,
                }
            }
            PreviewInfo::StopPreview => {
                info!("Stopping live patching.");
                self.stop().await;
            }
            PreviewInfo::Opened {
                path,
                version,
                content,
            } => {
                debug!(?path, version, "Opened. Starting ignoring its file events.");
                self.ignored_paths.write().unwrap().insert(path.clone());
                self.contents.insert(path.clone(), content.clone());
                if let Some((_, rebuilder)) = &self.rebuilder {
                    rebuilder
                        .cast(RebuildInfo::ModifiedContent {
                            path: path.clone(),
                            content,
                        })
                        .await?;
                }
                self.versions
                    .entry(path)
                    .and_modify(|v| *v = version.max(*v))
                    .or_insert(version);
            }
            PreviewInfo::ModifiedContent {
                path,
                version,
                content,
            } => {
                let updated = match self.versions.get_mut(&path) {
                    Some(v) if *v < version => {
                        *v = version;
                        true
                    }
                    Some(_) => {
                        debug!(?path, version, "Ignoring out-of-order modification update.");
                        false
                    }
                    None => {
                        self.versions.insert(path.clone(), version);
                        true
                    }
                };
                if updated {
                    self.contents.insert(path.clone(), content.clone());
                    match &self.rebuilder {
                        Some((_, rebuilder_ref)) => {
                            debug!(?path, version, "Modified content.");
                            let msg = RebuildInfo::ModifiedContent { path, content };
                            rebuilder_ref.cast(msg).await.expect("Rebuilder died.");
                        }
                        None => debug!(?path, "Ignoring modified content, without rebuilder."),
                    }
                }
            }
            PreviewInfo::Closed(path) => {
                debug!(?path, "Closed. Stopping ignoring its file events.");
                self.versions.remove(&path);
                self.contents.remove(&path);
                if let Some((_, rebuilder)) = &self.rebuilder {
                    rebuilder.cast(RebuildInfo::Closed(path.clone())).await?;
                }
                self.ignored_paths.write().unwrap().remove(&path);
            }
        }
        Ok(())
    }

    async fn before_exit(
        &mut self,
        run_result: Result<()>,
        _env: &mut ActorEnv<Self>,
    ) -> Result<()> {
        self.stop().await;
        if let Some((handle, actor_ref)) = mem::take(&mut self.patch_registry) {
            let msg = "shutting down the PatchRegistry.";
            shut_down_actor_n_log_err::<PatchRegistry>(handle, actor_ref, msg).await;
        }
        run_result
    }
}

#[derive(Clone, Debug)]
pub enum PreviewInfo {
    // 🧑 "implement forward and reverse searches and integrate with nvim and vscode"
    ForwardSearch {
        /// Where to listen if this starts the preview.
        socket_address: Option<SocketAddr>,
        path: PathBuf,
        line: u32,
        character: u32,
    },
    /// Update the book root.
    BookRoot(PathBuf),
    OpenPreview {
        socket_address: Option<SocketAddr>,
        /// Absolute path of the chapter file to open the browser at.
        open_browser_at: Option<PathBuf>,
    },
    /// Stop the preview server.
    StopPreview,
    /// Opened path.
    Opened {
        path: PathBuf,
        version: i32,
        content: String,
    },
    /// Content of a modified path.
    ModifiedContent {
        path: PathBuf,
        version: i32,
        content: String,
    },
    /// Closed path.
    Closed(PathBuf),
}

/// An absolute source path and zero-based editor position.
#[derive(Clone, Debug)]
pub struct SearchLocation {
    pub path: PathBuf,
    pub line: u32,
    pub character: u32,
}

impl Drop for Previewer {
    fn drop(&mut self) {
        self.maybe_stop_web_server();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_a_taken_port_and_a_folder_without_a_book() {
        let dir = tempdir().unwrap();
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = taken.local_addr().unwrap();
        let why = |root: &Path| format!("{:#}", check_can_start(root, address).unwrap_err());
        assert!(why(dir.path()).contains("No mdBook here"));
        std::fs::write(dir.path().join("book.toml"), "").unwrap();
        assert!(why(dir.path()).contains(&format!("Cannot listen on {address}")));
        drop(taken);
        check_can_start(dir.path(), address).unwrap();
    }
}
