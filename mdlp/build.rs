//! Puts the pinned KaTeX styles and fonts and highlight.js in `OUT_DIR` for embedding, from the
//! npm registry, or from `MDLP_ASSETS_DIR` if it holds the unpacked `katex` and `highlight`.
use std::{
    fmt::Write,
    path::{Path, PathBuf},
    process::Command,
};

/// (directory, tarball URL, its SHA-256). KaTeX's version must match the HTML katex-rs writes.
const PACKAGES: [(&str, &str, &str); 2] = [
    (
        "katex",
        "https://registry.npmjs.org/katex/-/katex-0.18.5.tgz",
        "3a37c3713a2cdda03b135f717dd8dcf908d4fddac688b38128c38afa21119ec5",
    ),
    (
        "highlight",
        "https://registry.npmjs.org/@highlightjs/cdn-assets/-/cdn-assets-11.11.1.tgz",
        "28a06bf6ebcc2218c6e842bdb4f1c8353508a8cada59e85110f91892f5726195",
    ),
];

fn run(command: &mut Command, what: &str) -> String {
    let output = command.output().unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(
        output.status.success(),
        "{what} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn fetch(dir: &Path, url: &str, sha256: &str) {
    if dir.join("package/package.json").exists() {
        return;
    }
    std::fs::create_dir_all(dir).expect("OUT_DIR is writable");
    let tgz = dir.with_extension("tgz");
    run(
        Command::new("curl")
            .args(["-fsSL", "--retry", "3", "-o"])
            .arg(&tgz)
            .arg(url),
        url,
    );
    let sum = if cfg!(target_os = "macos") {
        run(
            Command::new("shasum").args(["-a", "256"]).arg(&tgz),
            "shasum",
        )
    } else {
        run(Command::new("sha256sum").arg(&tgz), "sha256sum")
    };
    assert!(sum.starts_with(sha256), "{url} has an unexpected checksum");
    run(
        Command::new("tar").arg("-xzf").arg(&tgz).arg("-C").arg(dir),
        "tar",
    );
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MDLP_ASSETS_DIR");
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let assets = std::env::var("MDLP_ASSETS_DIR").map_or_else(|_| out.clone(), PathBuf::from);
    if assets == out {
        for (name, url, sha256) in PACKAGES {
            fetch(&out.join(name), url, sha256);
        }
    }
    let (katex, highlight) = (
        assets.join("katex/package/dist"),
        assets.join("highlight/package"),
    );
    let mut files = vec![
        ("katex.css".to_string(), katex.join("katex.min.css")),
        ("highlight.js".into(), highlight.join("highlight.min.js")),
        ("light.css".into(), highlight.join("styles/github.min.css")),
        (
            "dark.css".into(),
            highlight.join("styles/github-dark.min.css"),
        ),
    ];
    for font in std::fs::read_dir(katex.join("fonts")).expect("KaTeX has fonts") {
        let font = font.expect("readable font directory");
        let name = font.file_name().to_string_lossy().into_owned();
        if name.ends_with(".woff2") {
            files.push((format!("fonts/{name}"), font.path()));
        }
    }
    let mut table = String::from("pub const VENDORED: &[(&str, &[u8])] = &[\n");
    for (name, path) in files {
        writeln!(table, "({name:?}, include_bytes!({path:?})),").expect("writes to a String");
    }
    table.push_str("];\n");
    std::fs::write(out.join("vendored.rs"), table).expect("OUT_DIR is writable");
}
