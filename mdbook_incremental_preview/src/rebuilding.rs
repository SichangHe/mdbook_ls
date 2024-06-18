use super::*;

// NOTE: Below is adapted from
// <https://github.com/rust-lang/mdBook/blob/3bdcc0a5a6f3c85dd751350774261dbc357b02bd/src/cmd/watch/native.rs>.

pub struct Rebuild<'a> {
    pub book: &'a mut MDBook,
    pub book_root: PathBuf,
    pub config_location: PathBuf,
    pub maybe_gitignore: Option<(Gitignore, PathBuf)>,
    pub render_context: &'a mut RenderContext,
    pub html_config: Option<HtmlConfig>,
    pub theme: &'a mut Theme,
    pub handlebars: &'a mut Option<Handlebars<'a>>,
    pub rendering: Option<StatefulHtmlHbs<'a>>,
    pub post_build: &'a dyn Fn(),
}

pub fn rebuild_on_change(book: &mut MDBook, post_build: &dyn Fn()) -> Result<()> {
    // Create a channel to receive the events.
    let (tx, rx) = channel();
    let _debouncer_to_keep_watcher_alive = watch_file_changes(book, tx);

    let book_root = book.root.clone();
    let config_location = book_root.join("book.toml");
    let mut maybe_gitignore = maybe_make_gitignore(&book_root);
    config_book_for_live_reload(book)?;
    let mut render_context = make_render_context(book)?;
    let (mut html_config, mut theme, mut handlebars) =
        make_html_config_theme_and_handlebars(&render_context)?;
    let mut rendering = StatefulHtmlHbs::render(&render_context, html_config, &theme, &handlebars)?;
    info!(
        ?config_location,
        len_rendering_path2ctxs = rendering.path2ctxs.len()
    );
    /*
        let rebuilder = Rebuild {
            book,
            book_root,
            config_location,
            maybe_gitignore,
            render_context: &mut render_context,
            html_config,
            theme: &mut theme,
            handlebars: &mut handlebars,
            rendering,
            post_build,
        };

        todo!()
    */
    loop {
        let paths = recv_changed_paths(&book_root, &maybe_gitignore, &rx);
        if !paths.is_empty() {
            info!(?paths, "Directories change");
            let full_rebuild = match &maybe_gitignore {
                Some((_, gitignore_path)) if paths.contains(gitignore_path) => {
                    // Gitignore file changed, update the gitignore and make
                    // a full reload.
                    maybe_gitignore = maybe_make_gitignore(&book_root);
                    debug!("reloaded gitignore");
                    true
                }
                // Config file changed, make a full reload.
                _ if paths.contains(&config_location) => true,
                _ => false,
            };
            debug!(full_rebuild);
            if full_rebuild {
                match MDBook::load(&book_root) {
                    Ok(mut b) => {
                        if let Err(err) = config_book_for_live_reload(&mut b) {
                            error!(?err, "configuring the book for live reload");
                        }

                        drop(rendering); // Needed to reassign `render_context`.
                        drop(handlebars);
                        render_context = make_render_context(book)?;
                        (html_config, theme, handlebars) =
                            make_html_config_theme_and_handlebars(&render_context)?;
                        rendering = StatefulHtmlHbs::render(
                            &render_context,
                            html_config,
                            &theme,
                            &handlebars,
                        )?;

                        *book = b;
                        info!("rebuilt the book");
                    }
                    Err(err) => error!(?err, "failed to load book config"),
                }
            } else {
                paths
                    .iter()
                    .filter_map(|path| rendering.path2ctxs.get_key_value(path))
                    .for_each(|(path, (ctx, chapter))| {
                        // TODO: Shananigans to avoid a full rebuild.
                        debug!(?path, ?chapter.name, ?ctx.is_index, "patching");
                    });
            }
            post_build();
        }
    }
}

impl<'a> Rebuild<'a> {
    fn full_rebuild(&mut self) -> Result<()> {
        Ok(())
    }

    fn patch(&mut self, paths: HashSet<PathBuf>) -> Result<()> {
        paths
            .iter()
            .filter_map(|path| {
                self.rendering
                    .as_ref()
                    .unwrap()
                    .path2ctxs
                    .get_key_value(path)
            })
            .for_each(|(path, (ctx, chapter))| {
                // TODO: Shananigans to avoid a full rebuild.
                debug!(?path, ?chapter.name, ?ctx.is_index, "patching");
            });
        Ok(())
    }
}

impl<'a> Bctor for Rebuild<'a> {
    type L = ();

    type T = notify::Result<Vec<DebouncedEvent>>;

    type R = ();

    fn handle_cast(&mut self, maybe_events: Self::T, _env: &mut BctorRef<Self>) -> Result<()> {
        let events = match maybe_events {
            Ok(events) => {
                trace!(len_events = events.len(), "Received events");
                events
            }
            Err(err) => {
                warn!(?err, "Watching for changes");
                vec![]
            }
        };
        let paths = debounce_event_paths(events, &self.maybe_gitignore, &self.book_root);
        if !paths.is_empty() {
            info!(?paths, "Directories change");
            let full_rebuild = match &self.maybe_gitignore {
                Some((_, gitignore_path)) if paths.contains(gitignore_path) => {
                    // Gitignore file changed, update the gitignore and make
                    // a full reload.
                    self.maybe_gitignore = maybe_make_gitignore(&self.book_root);
                    debug!("reloaded gitignore");
                    true
                }
                // Config file changed, make a full reload.
                _ if paths.contains(&self.config_location) => true,
                _ => false,
            };
            debug!(full_rebuild);
            match full_rebuild {
                true => {
                    match MDBook::load(&self.book_root) {
                        Ok(mut b) => {
                            if let Err(err) = config_book_for_live_reload(&mut b) {
                                error!(?err, "configuring the book for live reload");
                            }

                            drop(self.rendering.take()); // Needed to reassign `render_context`.
                            drop(self.handlebars.take());
                            *self.render_context = make_render_context(self.book)?;
                            let (html_config, handlebars);
                            (html_config, *self.theme, handlebars) =
                                make_html_config_theme_and_handlebars(&self.render_context)?;
                            (self.html_config, *self.handlebars) =
                                (Some(html_config), Some(handlebars));
                            self.rendering = Some(StatefulHtmlHbs::render(
                                &self.render_context,
                                self.html_config.take().unwrap(),
                                &self.theme,
                                &self.handlebars.as_ref().unwrap(),
                            )?);

                            *self.book = b;
                            info!("rebuilt the book");
                        }
                        Err(err) => error!(?err, "failed to load book config"),
                    }
                }
                false => self.patch(paths)?,
            }
            (self.post_build)();
        }

        Ok(())
    }
}
