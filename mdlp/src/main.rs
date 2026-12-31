//! `mdlp`: Markdown live preview language server with a browser viewer; see `docs/mdlp.md`.
//! One actor (`Server`) owns all state; stdin and HTTP connections send it `Msg`s.
mod http;
mod lsp;
mod slides;
mod text;

use md_render::{Block, MathCache, Options, render};
use serde_json::{Value, json};
use slides::Slides;
use std::{
    collections::HashMap,
    io::Write,
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    time::{Duration, SystemTime},
};

/// How often shown files that are not open in the editor are checked for changes.
const POLL: Duration = Duration::from_millis(500);
// `--help` states the main resources used.
const USAGE: &str = "mdlp: Markdown live preview in the browser, in sync with the editor

usage:
  mdlp            run as a language server on stdin/stdout (for editors)
  mdlp FILE.md    preview FILE.md without an editor; clicks print FILE:LINE:COLUMN
  mdlp --version

env: MDLP_PORT (viewer port, default random; slides use the next port)

resource usage: very little CPU, memory and I/O;
  previewing a Slidev deck also runs a Node process with Vite, which takes more";

pub enum Msg {
    Lsp(Value),
    Quit,
    /// A viewer of this document connected.
    Viewer(PathBuf, TcpStream),
    /// Asks for this document's HTML.
    Render(PathBuf, Sender<String>),
    /// This byte of this document was clicked.
    Click(PathBuf, usize),
    /// A message from the Slidev of this deck.
    Slides(u32, Value),
}

#[derive(Default)]
struct Doc {
    text: String,
    /// The editor owns the text; the file on disk is ignored.
    is_open: bool,
    /// Modification time and size of the file when read. Two writes within 1 tick of the file
    /// system's clock have the same time.
    modified: Option<(SystemTime, u64)>,
    blocks: Vec<Block>,
    is_stale: bool,
}

struct Viewer {
    doc: PathBuf,
    stream: TcpStream,
}

impl Viewer {
    /// Whether the event could be sent.
    fn send(&mut self, event: &Value) -> bool {
        self.stream
            .write_all(format!("data: {event}\n\n").as_bytes())
            .is_ok()
    }
}

struct Server {
    tx: Sender<Msg>,
    root: PathBuf,
    port: Option<u16>,
    docs: HashMap<PathBuf, Doc>,
    viewers: Vec<Viewer>,
    math: MathCache,
    /// Where the editor's cursor is, and whether viewers know.
    cursor: Option<(PathBuf, usize, usize)>,
    is_cursor_new: bool,
    /// Clicks go to standard output instead of an editor.
    is_standalone: bool,
    n_requests: u64,
    slides: Option<Slides>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (tx, rx) = channel();
    let mut server = Server {
        tx: tx.clone(),
        root: PathBuf::new(),
        port: None,
        docs: HashMap::new(),
        viewers: Vec::new(),
        math: MathCache::default(),
        cursor: None,
        is_cursor_new: false,
        is_standalone: false,
        n_requests: 0,
        slides: None,
    };
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {
            std::thread::spawn(move || {
                let mut stdin = std::io::stdin().lock();
                while let Some(msg) = lsp::read(&mut stdin) {
                    if tx.send(Msg::Lsp(msg)).is_err() {
                        return;
                    }
                }
                // fails only when already quitting
                let _ = tx.send(Msg::Quit);
            });
        }
        ["--version"] => return println!("mdlp {}", env!("CARGO_PKG_VERSION")),
        [file] if !file.starts_with('-') => {
            let file = text::canonical(Path::new(file));
            if !file.is_file() {
                eprintln!("mdlp: no file {}", file.display());
                std::process::exit(1);
            }
            server.is_standalone = true;
            server.root = project_root(&file);
            match server.listen(None).and_then(|()| server.url(&file)) {
                Ok(url) => println!("preview at {url}"),
                Err(e) => {
                    eprintln!("mdlp: {e}");
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
    server.run(&rx);
}

/// The viewer port the user set, or 0 for any.
fn port_wanted() -> Result<u16, String> {
    match std::env::var("MDLP_PORT") {
        Ok(port) => port
            .parse()
            .map_err(|_| format!("MDLP_PORT is not a port: {port}")),
        Err(_) => Ok(0),
    }
}

/// The closest folder above `file` with a `.git`, else the file's own folder.
fn project_root(file: &Path) -> PathBuf {
    file.ancestors()
        .skip(1)
        .find(|dir| dir.join(".git").exists())
        .or(file.parent())
        .unwrap_or(file)
        .to_path_buf()
}

impl Server {
    fn run(&mut self, rx: &Receiver<Msg>) {
        loop {
            let msg = match rx.recv_timeout(POLL) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if msg.is_none() {
                self.check_disk();
            }
            // handle all waiting messages before rendering: fast typing renders the newest text only
            for msg in msg.into_iter().chain(rx.try_iter()) {
                if !self.handle(msg) {
                    return;
                }
            }
            self.update_viewers();
        }
    }

    /// Whether to go on.
    fn handle(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Quit => return false,
            Msg::Lsp(msg) => return self.on_lsp(&msg),
            Msg::Viewer(doc, stream) => {
                self.load(&doc);
                self.refresh(&doc);
                let mut viewer = Viewer { doc, stream };
                let blocks = &self.docs[&viewer.doc].blocks;
                let mut is_live = viewer.send(&update_event(&[], blocks));
                let doc = &self.docs[&viewer.doc];
                if !doc.is_open && doc.modified.is_none() {
                    is_live &= viewer.send(&json!({ "type": "missing" }));
                }
                // only the cursor moving brings viewers to its document: this one may follow a link
                if let Some((path, at)) = self.cursor_byte()
                    && path == viewer.doc
                {
                    is_live &= viewer.send(&json!({ "type": "reveal", "at": at }));
                }
                if is_live {
                    self.viewers.push(viewer);
                }
            }
            Msg::Render(doc, reply) => {
                self.load(&doc);
                self.refresh(&doc);
                let html = self.docs[&doc].blocks.iter().map(|b| b.html.as_str());
                // the asking connection may be gone
                let _ = reply.send(html.collect());
            }
            Msg::Click(doc, at) => self.on_click(&doc, at),
            Msg::Slides(process, msg) => self.on_slides(process, &msg),
        }
        true
    }

    /// Makes sure `path` is in `docs`, from disk if the editor did not open it.
    fn load(&mut self, path: &Path) {
        let doc = self.docs.entry(path.to_path_buf()).or_default();
        if !doc.is_open {
            read_if_changed(path, doc);
        }
    }

    fn check_disk(&mut self) {
        for viewer in &self.viewers {
            if let Some(doc) = self.docs.get_mut(&viewer.doc)
                && !doc.is_open
            {
                read_if_changed(&viewer.doc, doc);
            }
        }
    }

    /// Renders `path` if its text changed, and tells its viewers what to change.
    fn refresh(&mut self, path: &Path) {
        let Some(doc) = self.docs.get_mut(path).filter(|doc| doc.is_stale) else {
            return;
        };
        doc.is_stale = false;
        let options = Options {
            source_map: true,
            link: &str::to_string,
            ..Options::default()
        };
        let blocks = render(&doc.text, &options, &mut self.math).blocks;
        let event = update_event(&doc.blocks, &blocks);
        doc.blocks = blocks;
        self.viewers.retain_mut(|v| v.doc != path || v.send(&event));
    }

    /// The cursor's document and byte offset in it.
    fn cursor_byte(&self) -> Option<(PathBuf, usize)> {
        let (path, line, column) = self.cursor.as_ref()?;
        let at = text::to_byte(&self.docs.get(path)?.text, *line, *column);
        Some((path.clone(), at))
    }

    fn update_viewers(&mut self) {
        let mut stale: Vec<PathBuf> = self.viewers.iter().map(|v| v.doc.clone()).collect();
        stale.sort();
        stale.dedup();
        for doc in stale {
            self.refresh(&doc);
        }
        if !std::mem::take(&mut self.is_cursor_new) {
            return;
        }
        let Some((path, at)) = self.cursor_byte() else {
            return;
        };
        let Ok(url) = self.url(&path) else {
            return;
        };
        let reveal = json!({ "type": "reveal", "at": at });
        let go = json!({ "type": "go", "url": url });
        self.viewers
            .retain_mut(|v| v.send(if v.doc == path { &reveal } else { &go }));
    }

    fn on_click(&mut self, path: &Path, at: usize) {
        let Some(doc) = self.docs.get(path) else {
            return;
        };
        let (line, column) = text::to_position(&doc.text, at);
        self.show_in_editor(path, line, column);
    }

    fn show_in_editor(&mut self, path: &Path, line: usize, column: usize) {
        if self.is_standalone {
            println!("{}:{}:{}", path.display(), line + 1, column + 1);
            return;
        }
        let position = json!({ "line": line, "character": column });
        self.n_requests += 1;
        self.send(json!({
            "id": self.n_requests,
            "method": "window/showDocument",
            "params": {
                "uri": format!("file://{}", text::percent_encode(path)),
                "takeFocus": true,
                "selection": { "start": position, "end": position },
            },
        }));
    }

    /// Handles a message from the Slidev that runs as `process`.
    fn on_slides(&mut self, process: u32, msg: &Value) {
        let Some(slides) = self.slides.as_mut().filter(|s| s.id() == process) else {
            return;
        };
        let number = |name: &str| msg[name].as_u64().unwrap_or(0) as usize;
        match msg["type"].as_str().unwrap_or_default() {
            "url" => {
                slides.url = msg["url"].as_str().map(String::from);
                for id in std::mem::take(&mut slides.waiting) {
                    self.respond(&id, Ok(msg["url"].clone()));
                }
            }
            "click" => {
                let file = PathBuf::from(msg["file"].as_str().unwrap_or_default());
                self.show_in_editor(&file, number("line"), number("column"));
            }
            // stopped, or cannot go on: the next preview request starts anew
            _ => {
                let reason = msg["message"].as_str().unwrap_or("it stopped");
                let message = format!("Slidev: {reason}");
                let waiting = std::mem::take(&mut slides.waiting);
                self.slides = None;
                if waiting.is_empty() {
                    self.send(json!({
                        "method": "window/showMessage",
                        "params": { "type": 1, "message": message },
                    }));
                }
                for id in waiting {
                    self.respond(&id, Err(message.clone()));
                }
            }
        }
    }

    /// Answers request `id` with the address of `deck`'s slides, now or once Slidev is up.
    fn open_slides(&mut self, id: &Value, deck: PathBuf) -> Result<(), String> {
        if self.slides.as_ref().is_none_or(|s| s.entry != deck) {
            // stop the other deck's Slidev first: they may share a port
            for id in self
                .slides
                .take()
                .into_iter()
                .flat_map(|mut s| std::mem::take(&mut s.waiting))
            {
                self.respond(&id, Err("another deck was opened".into()));
            }
            let mut slides = Slides::start(deck, self.tx.clone())?;
            for (file, doc) in self.docs.iter().filter(|(_, doc)| doc.is_open) {
                slides.set_text(file, Some(&doc.text));
            }
            self.slides = Some(slides);
        }
        let Some(slides) = &mut self.slides else {
            return Ok(());
        };
        match slides.url.clone() {
            Some(url) => self.respond(id, Ok(url.into())),
            None => slides.waiting.push(id.clone()),
        }
        Ok(())
    }

    fn respond(&self, id: &Value, result: Result<Value, String>) {
        self.send(match result {
            Ok(result) => json!({ "id": id, "result": result }),
            Err(message) => json!({ "id": id, "error": { "code": -32803, "message": message } }),
        });
    }

    fn send(&self, msg: Value) {
        lsp::write(&mut std::io::stdout().lock(), msg);
    }

    fn listen(&mut self, css: Option<PathBuf>) -> Result<(), String> {
        let port = port_wanted()?;
        let listener = TcpListener::bind(("127.0.0.1", port))
            .map_err(|e| format!("cannot listen on port {port}: {e}"))?;
        self.port = Some(listener.local_addr().map_err(|e| e.to_string())?.port());
        http::serve(listener, self.root.clone(), css, self.tx.clone());
        Ok(())
    }

    fn url(&self, path: &Path) -> Result<String, String> {
        let port = self.port.ok_or("the preview server is not running")?;
        let relative = path
            .strip_prefix(&self.root)
            .map_err(|_| format!("{} is outside {}", path.display(), self.root.display()))?;
        let relative = text::percent_encode(relative);
        if http::project_file(&self.root, &relative).is_none() {
            return Err(format!("{relative} is hidden, so it is not shown"));
        }
        Ok(format!("http://127.0.0.1:{port}/view/{relative}"))
    }

    /// Handles a message from the editor; whether to go on.
    fn on_lsp(&mut self, msg: &Value) -> bool {
        let params = &msg["params"];
        let document = &params["textDocument"];
        let path = || text::uri_to_path(document["uri"].as_str().unwrap_or_default());
        let mut result = Ok(Value::Null);
        match msg["method"].as_str().unwrap_or_default() {
            "initialize" => {
                let root = params["rootUri"].as_str().unwrap_or("file://.");
                self.root = text::uri_to_path(root);
                let css = params["initializationOptions"]["css"].as_str();
                result = self.listen(css.map(PathBuf::from)).map(|()| {
                    json!({
                        "capabilities": {
                            "positionEncoding": "utf-16",
                            "textDocumentSync": 1,
                            "executeCommandProvider": { "commands": ["mdlp.previewUrl"] },
                        },
                        "serverInfo": { "name": "mdlp", "version": env!("CARGO_PKG_VERSION") },
                    })
                });
            }
            "exit" => return false,
            "textDocument/didOpen" => self.set_text(path(), &document["text"]),
            "textDocument/didChange" => {
                self.set_text(path(), &params["contentChanges"][0]["text"]);
            }
            "textDocument/didClose" => {
                if let Some(doc) = self.docs.get_mut(&path()) {
                    doc.is_open = false;
                    doc.modified = None;
                }
                if let Some(slides) = &mut self.slides {
                    slides.set_text(&path(), None);
                }
            }
            "mdlp/cursor" => {
                let number = |name: &str| params["position"][name].as_u64().unwrap_or(0) as usize;
                self.cursor = Some((path(), number("line"), number("character")));
                self.is_cursor_new = true;
                if let (Some(slides), Some((path, line, column))) = (&mut self.slides, &self.cursor)
                {
                    slides.set_cursor(path, *line, *column);
                }
            }
            "workspace/executeCommand" => {
                let uri = params["arguments"][0].as_str().unwrap_or_default();
                let file = text::uri_to_path(uri);
                let text = self.docs.get(&file).map_or("", |doc| &doc.text);
                result = match slides::deck_of(&file, text) {
                    Some(deck) => match self.open_slides(&msg["id"], deck) {
                        Ok(()) => return true,
                        Err(message) => Err(message),
                    },
                    None => self.url(&file).map(Value::from),
                };
            }
            _ => {}
        }
        // only requests, which have both, are answered
        if let (Some(id), true) = (msg.get("id"), msg.get("method").is_some()) {
            self.respond(id, result);
        }
        true
    }

    fn set_text(&mut self, path: PathBuf, text: &Value) {
        if let Some(text) = text.as_str() {
            if let Some(slides) = &mut self.slides {
                slides.set_text(&path, Some(text));
            }
            let doc = self.docs.entry(path).or_default();
            doc.is_open = true;
            doc.is_stale = true;
            doc.text = text.to_string();
        }
    }
}

/// Reads the file if it changed since it was last read. A file that vanished keeps its last text:
/// editors often replace files.
fn read_if_changed(path: &Path, doc: &mut Doc) {
    let stamp = |m: std::fs::Metadata| Some((m.modified().ok()?, m.len()));
    let modified = std::fs::metadata(path).ok().and_then(stamp);
    if modified.is_none() || modified == doc.modified {
        return;
    }
    if let Ok(bytes) = std::fs::read(path) {
        doc.modified = modified;
        doc.is_stale = true;
        doc.text = String::from_utf8_lossy(&bytes).into_owned();
    }
}

/// Tells viewers showing `old` how to show `new`: which run of blocks to replace, and where all
/// blocks start in the source.
fn update_event(old: &[Block], new: &[Block]) -> Value {
    let same = |(a, b): &(&Block, &Block)| a.html == b.html;
    let n_before = old.iter().zip(new).take_while(same).count();
    let n_after = old[n_before..]
        .iter()
        .rev()
        .zip(new[n_before..].iter().rev())
        .take_while(same)
        .count();
    let html: Vec<&str> = new[n_before..new.len() - n_after]
        .iter()
        .map(|b| b.html.as_str())
        .collect();
    let starts: Vec<usize> = new.iter().map(|b| b.src).collect();
    json!({
        "type": "update",
        "from": n_before,
        "nOld": old.len(),
        "nRemoved": old.len() - n_before - n_after,
        "html": html,
        "starts": starts,
    })
}
