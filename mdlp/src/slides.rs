//! Slidev decks: runs the deck's own Slidev through `mdlp/slidev/serve.js` and passes text,
//! cursor and clicks between it and the server.
use crate::Msg;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::Sender,
};

pub struct Slides {
    pub entry: PathBuf,
    /// Known once Slidev is up.
    pub url: Option<String>,
    /// Editor requests waiting for `url`.
    pub waiting: Vec<Value>,
    process: Child,
    input: ChildStdin,
}

/// The deck that Markdown file `file` belongs to: the file itself if it sets a `theme`, else the
/// closest `slides.md` above it, else itself if it starts with front matter. `None` where Slidev
/// is not installed.
pub fn deck_of(file: &Path, text: &str) -> Option<PathBuf> {
    let project = file
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("node_modules/@slidev/cli/package.json").is_file())?;
    let mut lines = text.lines();
    let has_front_matter = lines.next().is_some_and(|line| line.trim_end() == "---");
    let has_theme = has_front_matter
        && lines
            .take_while(|line| line.trim_end() != "---")
            .any(|line| line.starts_with("theme:"));
    if has_theme {
        return Some(file.to_path_buf());
    }
    // a README beside a deck is not one of its slides
    let is_plain = file
        .file_stem()
        .is_some_and(|stem| stem.eq_ignore_ascii_case("readme"));
    if is_plain {
        return None;
    }
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(project))
        .map(|dir| dir.join("slides.md"))
        .find(|slides| slides.is_file())
        .or(has_front_matter.then(|| file.to_path_buf()))
}

impl Slides {
    /// Starts Slidev for `entry`; its messages arrive as `Msg::Slides`.
    pub fn start(entry: PathBuf, tx: Sender<Msg>) -> Result<Self, String> {
        let mut process = Command::new("node")
            .args(["--input-type=module", "--eval"])
            .arg(include_str!("../slidev/serve.js"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot run node for Slidev: {e}"))?;
        let (Some(input), Some(output)) = (process.stdin.take(), process.stdout.take()) else {
            return Err("node has no pipes".into());
        };
        let from = entry.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let msg = serde_json::from_str(&line).unwrap_or_default();
                if tx.send(Msg::Slides(from.clone(), msg)).is_err() {
                    return;
                }
            }
            // fails only when already quitting
            let _ = tx.send(Msg::Slides(from, json!({ "type": "exit" })));
        });
        let mut slides = Self {
            entry,
            url: None,
            waiting: Vec::new(),
            process,
            input,
        };
        slides.send(json!({
            "type": "start",
            "entry": slides.entry,
            "port": match crate::port_wanted()? {
                0 => 0,
                // the Markdown viewer has the wanted port itself
                port => port + 1,
            },
            "match": include_str!("../slidev/match.js"),
            "client": include_str!("../slidev/client.js"),
        }));
        Ok(slides)
    }

    fn send(&mut self, msg: Value) {
        // if node is gone, its `exit` message reports that
        let _ = writeln!(self.input, "{msg}");
    }

    /// Shows `text` for `file` instead of what is on disk, or stops doing so.
    pub fn set_text(&mut self, file: &Path, text: Option<&str>) {
        if self.entry.parent().is_some_and(|dir| file.starts_with(dir)) {
            self.send(json!({ "type": "text", "file": file, "text": text }));
        }
    }

    pub fn set_cursor(&mut self, file: &Path, line: usize, column: usize) {
        self.send(json!({ "type": "cursor", "file": file, "line": line, "column": column }));
    }
}

impl Drop for Slides {
    fn drop(&mut self) {
        // both fail only if node already exited
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
