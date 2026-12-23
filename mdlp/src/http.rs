//! Viewer HTTP server on 127.0.0.1: the viewer page, its assets, project files, the event stream
//! and clicks. Each connection gets a thread; state changes go to the actor.
use crate::{Msg, text};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Component, Path, PathBuf},
    sync::mpsc::{Sender, channel},
    time::Duration,
};

include!(concat!(env!("OUT_DIR"), "/vendored.rs"));

const PAGE: &str = r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Markdown preview</title>
<link rel="stylesheet" href="/_/katex.css">
<link rel="stylesheet" href="/_/light.css">
<link rel="stylesheet" href="/_/dark.css" media="(prefers-color-scheme: dark)">
<link rel="stylesheet" href="/_/viewer.css">
<link rel="stylesheet" href="/_/user.css">
</head>
<body class="markdown-body">
<div id="status">connecting</div>
<main></main>
<script src="/_/highlight.js"></script>
<script type="module" src="/_/viewer.js"></script>
</body>
</html>
"#;
const MAX_BODY: usize = 1 << 20;
/// A viewer that does not read for this long is dropped, so it cannot stall the others.
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| ["md", "markdown", "mdx", "qmd"].iter().any(|m| e == *m))
}

pub fn serve(listener: TcpListener, root: PathBuf, css: Option<PathBuf>, tx: Sender<Msg>) {
    let port = listener.local_addr().map_or(0, |a| a.port());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (root, css, tx) = (root.clone(), css.clone(), tx.clone());
            std::thread::spawn(move || {
                // a browser that went away needs no answer
                let _ = handle(stream, port, &root, css.as_deref(), &tx);
            });
        }
    });
}

struct Request {
    method: String,
    path: String,
    host: String,
    origin: Option<String>,
    body: Vec<u8>,
}

fn parse(r: &mut BufReader<TcpStream>) -> std::io::Result<Request> {
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut words = line.split_whitespace().map(String::from);
    let mut request = Request {
        method: words.next().unwrap_or_default(),
        path: words.next().unwrap_or_default(),
        host: String::new(),
        origin: None,
        body: Vec::new(),
    };
    let mut len = 0;
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => request.host = value.to_string(),
            "origin" => request.origin = Some(value.to_string()),
            "content-length" => len = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    request.body = vec![0; len.min(MAX_BODY)];
    r.read_exact(&mut request.body)?;
    Ok(request)
}

fn respond(s: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    let port = s.local_addr()?.port();
    // only the viewer's own scripts run: others, even files of the project, could read its files
    write!(
        s,
        "HTTP/1.1 {status}\r\nconnection: close\r\ncache-control: no-store\r\n\
         content-type: {kind}\r\ncontent-security-policy: \
         script-src http://127.0.0.1:{port}/_/ http://localhost:{port}/_/; \
         object-src 'none'; base-uri 'none'\r\n\
         x-content-type-options: nosniff\r\ncontent-length: {}\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)
}

fn content_type(path: &Path) -> &'static str {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match extension.to_ascii_lowercase().as_str() {
        "avif" => "image/avif",
        "css" => "text/css",
        "gif" => "image/gif",
        "htm" | "html" => "text/html",
        "jpeg" | "jpg" => "image/jpeg",
        "js" => "text/javascript",
        "mp4" => "video/mp4",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webm" => "video/webm",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        _ => "text/plain; charset=utf-8",
    }
}

/// The project file a URL path names, unless it is hidden or outside `root`, itself or as a link.
pub fn project_file(root: &Path, path: &str) -> Option<PathBuf> {
    let is_plain = |path: &Path| {
        path.components().all(
            |c| matches!(c, Component::Normal(name) if !name.as_encoded_bytes().starts_with(b".")),
        )
    };
    let relative = PathBuf::from(text::percent_decode(path));
    let file = text::canonical(&root.join(&relative));
    (is_plain(&relative) && file.strip_prefix(root).is_ok_and(is_plain)).then_some(file)
}

fn handle(
    mut s: TcpStream,
    port: u16,
    root: &Path,
    css: Option<&Path>,
    tx: &Sender<Msg>,
) -> std::io::Result<()> {
    s.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let request = parse(&mut BufReader::new(s.try_clone()?))?;
    // other websites must not reach this server through the user's browser
    let host_ok =
        [format!("127.0.0.1:{port}"), format!("localhost:{port}")].contains(&request.host);
    let origin_ok = request
        .origin
        .is_none_or(|origin| origin == format!("http://{}", request.host));
    if !host_ok || !origin_ok {
        return respond(&mut s, "403 Forbidden", "text/plain", b"");
    }
    let path = request.path.split(['?', '#']).next().unwrap_or("");
    let not_found = |s: &mut TcpStream| respond(s, "404 Not Found", "text/plain", b"not found");
    if let Some(doc) = path.strip_prefix("/_/events/") {
        let Some(file) = project_file(root, doc) else {
            return not_found(&mut s);
        };
        write!(
            s,
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncache-control: no-store\r\n\r\n"
        )?;
        // fails only when the server is quitting
        let _ = tx.send(Msg::Viewer(file, s));
        return Ok(());
    }
    if let Some(doc) = path.strip_prefix("/_/render/") {
        let (reply, answer) = channel();
        if let Some(file) = project_file(root, doc) {
            let _ = tx.send(Msg::Render(file, reply));
        }
        return match answer.recv() {
            Ok(html) => respond(
                &mut s,
                "200 OK",
                "text/plain; charset=utf-8",
                html.as_bytes(),
            ),
            Err(_) => not_found(&mut s),
        };
    }
    if path == "/_/click" && request.method == "POST" {
        let click: Value = serde_json::from_slice(&request.body).unwrap_or_default();
        let file = click["doc"].as_str().and_then(|d| project_file(root, d));
        if let (Some(file), Some(at)) = (file, click["at"].as_u64()) {
            let _ = tx.send(Msg::Click(file, at as usize));
        }
        return respond(&mut s, "204 No Content", "text/plain", b"");
    }
    if let Some(name) = path.strip_prefix("/_/") {
        let own: Option<Vec<u8>> = match name {
            "viewer.js" => Some(include_bytes!("../viewer/viewer.js").to_vec()),
            "viewer.css" => Some(include_bytes!("../viewer/viewer.css").to_vec()),
            "user.css" => Some(css.and_then(|p| std::fs::read(p).ok()).unwrap_or_default()),
            _ => VENDORED
                .iter()
                .find(|(vendored, _)| *vendored == name)
                .map(|(_, body)| body.to_vec()),
        };
        return match own {
            Some(body) => respond(&mut s, "200 OK", content_type(Path::new(name)), &body),
            None => not_found(&mut s),
        };
    }
    let Some(file) = path
        .strip_prefix("/view/")
        .and_then(|p| project_file(root, p))
    else {
        return not_found(&mut s);
    };
    if is_markdown(&file) {
        return respond(&mut s, "200 OK", "text/html", PAGE.as_bytes());
    }
    match std::fs::read(&file) {
        Ok(body) => respond(&mut s, "200 OK", content_type(&file), &body),
        Err(_) => {
            let reason = if file.is_dir() {
                "is a folder"
            } else {
                "cannot be read"
            };
            let name = text::percent_decode(path.trim_start_matches("/view/"));
            let message = format!("{name} {reason}");
            respond(
                &mut s,
                "404 Not Found",
                "text/plain; charset=utf-8",
                message.as_bytes(),
            )
        }
    }
}
