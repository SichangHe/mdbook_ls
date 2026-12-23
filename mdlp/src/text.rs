//! Positions and URIs, as the language server protocol writes them.
use std::path::{Path, PathBuf};

/// Byte offset of a zero-based line and UTF-16 column; past the end of a line, its end.
pub fn to_byte(text: &str, line: usize, utf16: usize) -> usize {
    let mut at = 0;
    for (n, content) in text.split_inclusive('\n').enumerate() {
        if n == line {
            let mut units = 0;
            for (i, c) in content.char_indices() {
                if units >= utf16 || c == '\n' {
                    return at + i;
                }
                units += c.len_utf16();
            }
            return at + content.len();
        }
        at += content.len();
    }
    text.len()
}

/// Zero-based line and UTF-16 column of byte `at`, or of the character it falls in.
pub fn to_position(text: &str, at: usize) -> (usize, usize) {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let before = &text[..at];
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let line = before.bytes().filter(|&b| b == b'\n').count();
    (line, before[line_start..].encode_utf16().count())
}

/// Decodes `%XX` in URI paths.
pub fn percent_decode(raw: &str) -> String {
    let raw = raw.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let hex = raw
            .get(i + 1..i + 3)
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (raw[i], hex) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode(path: &Path) -> String {
    let mut out = String::new();
    for &b in path.as_os_str().as_encoded_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The file a `file://` URI names, with symlinks resolved so that names compare equal.
pub fn uri_to_path(uri: &str) -> PathBuf {
    canonical(Path::new(&percent_decode(
        uri.strip_prefix("file://").unwrap_or(uri),
    )))
}

/// `path` with symlinks resolved, also when the file itself does not exist yet.
pub fn canonical(path: &Path) -> PathBuf {
    if let Ok(path) = path.canonicalize() {
        return path;
    }
    match (
        path.parent().and_then(|p| p.canonicalize().ok()),
        path.file_name(),
    ) {
        (Some(parent), Some(name)) => parent.join(name),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_round_trip() {
        let text = "aé𝒳b\n\n中文\r\nlast";
        for (at, _) in text.char_indices() {
            let (line, column) = to_position(text, at);
            assert_eq!(to_byte(text, line, column), at);
        }
        assert_eq!(to_byte(text, 0, 99), "aé𝒳b".len());
        assert_eq!(to_byte(text, 99, 0), text.len());
    }
}
