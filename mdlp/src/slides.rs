//! Slidev decks: runs the deck's own Slidev through `mdlp/slidev/serve.js` and passes text,
//! cursor and clicks between it and the server.
use crate::Msg;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, mpsc::Sender},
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

/// The deck that Markdown file `file` belongs to: itself if its front matter sets a `theme` or it
/// is a `slides.md`, else a `slides.md` in a folder above that imports it. `None` for others, e.g.
/// notes beside a deck, and where Slidev is not installed.
pub fn deck_of(file: &Path, text: &str) -> Option<PathBuf> {
    let project = file
        .ancestors()
        .skip(1)
        .find(|dir| dir.join("node_modules/@slidev/cli/package.json").is_file())?;
    let mut lines = text.lines();
    let has_theme = lines.next().is_some_and(|line| line.trim_end() == "---")
        && lines
            .take_while(|line| line.trim_end() != "---")
            .any(|line| line.starts_with("theme:"));
    if has_theme || file.file_name().is_some_and(|name| name == "slides.md") {
        return Some(file.to_path_buf());
    }
    file.ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(project))
        .map(|dir| dir.join("slides.md"))
        .find(|slides| imports(slides, file, &mut Vec::new()))
}

/// Whether slides in `from` import `file` with `src:`, directly or through other files.
fn imports(from: &Path, file: &Path, seen: &mut Vec<PathBuf>) -> bool {
    let (Some(dir), Ok(text)) = (from.parent(), std::fs::read_to_string(from)) else {
        return false;
    };
    seen.push(from.to_path_buf());
    text.lines()
        .filter_map(|line| line.strip_prefix("src:"))
        .any(|src| {
            // `#2-3` picks slides of the file
            let src = src.trim().trim_matches(['"', '\'']);
            let src = src.split('#').next().unwrap_or(src);
            let target = crate::text::canonical(&dir.join(src.trim_start_matches('/')));
            target == file || (!seen.contains(&target) && imports(&target, file, seen))
        })
}

impl Slides {
    /// Starts Slidev for `entry`; its messages arrive as `Msg::Slides`.
    pub fn start(entry: PathBuf, tx: Sender<Msg>) -> Result<Self, String> {
        let mut process = Command::new("node")
            .args(["--input-type=module", "--eval"])
            .arg(include_str!("../slidev/serve.js"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("NO_COLOR", "1")
            .spawn()
            .map_err(|e| format!("cannot run node for Slidev: {e}"))?;
        let (Some(input), Some(output), Some(log)) = (
            process.stdin.take(),
            process.stdout.take(),
            process.stderr.take(),
        ) else {
            return Err("node has no pipes".into());
        };
        let from = process.id();
        // Slidev may exit saying why only here
        let last_log = Arc::new(Mutex::new(String::from("it stopped")));
        let last = last_log.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(log).lines().map_while(Result::ok) {
                eprintln!("{line}");
                if let (false, Ok(mut last)) = (line.trim().is_empty(), last.lock()) {
                    *last = line.trim().to_string();
                }
            }
        });
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let msg = serde_json::from_str(&line).unwrap_or_default();
                if tx.send(Msg::Slides(from, msg)).is_err() {
                    return;
                }
            }
            // fails only when already quitting
            let reason = last_log.lock().map(|last| last.clone()).unwrap_or_default();
            let _ = tx.send(Msg::Slides(
                from,
                json!({ "type": "exit", "message": reason }),
            ));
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

    pub fn id(&self) -> u32 {
        self.process.id()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_imported_files_are_slides() {
        let deck = Path::new(env!("CARGO_MANIFEST_DIR")).join("test/deck");
        let slides = deck.join("slides.md");
        assert!(imports(
            &slides,
            &deck.join("pages/more.md"),
            &mut Vec::new()
        ));
        assert!(!imports(&slides, &deck.join("notes.md"), &mut Vec::new()));
    }
}
