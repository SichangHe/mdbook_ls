//! Finds math exactly as mdbook-katex does, swaps each formula for a short placeholder element
//! before Markdown parsing, and maps positions in the swapped text back to the source.
use katex::{KatexContext, OutputFormat, Settings};
use std::{collections::HashMap, ops::Range, rc::Rc};

/// Rendered formulas to keep before starting over.
const MAX_CACHED: usize = 20_000;

/// Rendered formulas, keyed by (display, TeX); `None` for text that KaTeX rejects.
#[derive(Default)]
pub struct MathCache {
    katex: KatexContext,
    rendered: HashMap<(bool, String), Option<Rc<str>>>,
}

impl MathCache {
    fn render(&mut self, tex: &str, display: bool) -> Option<Rc<str>> {
        let key = (display, tex.to_string());
        if let Some(html) = self.rendered.get(&key) {
            return html.clone();
        }
        let settings = Settings::builder()
            .display_mode(display)
            .output(OutputFormat::Html)
            .throw_on_error(false)
            .build();
        let html = katex::render_to_string(&self.katex, tex, &settings)
            .ok()
            .map(|html| Rc::from(html.replace('\n', " ")));
        if self.rendered.len() >= MAX_CACHED {
            self.rendered.clear();
        }
        self.rendered.insert(key, html.clone());
        html
    }
}

pub struct Formula {
    /// Where it is in the source, delimiters included.
    pub src: Range<usize>,
    pub tex: String,
    pub html: Rc<str>,
}

/// Markdown with formulas swapped for placeholders.
pub struct Extracted {
    pub markdown: String,
    pub formulas: Vec<Formula>,
    /// (start in `markdown`, start in source) of each stretch of unchanged text.
    stretches: Vec<(usize, usize)>,
}

impl Extracted {
    /// The formula a placeholder tag name stands for.
    pub fn formula(&self, tag: &str) -> Option<usize> {
        let k = tag.strip_prefix("m-")?.parse().ok()?;
        (k < self.formulas.len()).then_some(k)
    }

    /// Source position of position `at` in `markdown` within unchanged text.
    pub fn to_source(&self, at: usize) -> usize {
        let k = self.stretches.partition_point(|&(start, _)| start <= at);
        match k.checked_sub(1).map(|k| self.stretches[k]) {
            Some((start, src)) => src + (at - start),
            None => at,
        }
    }

    /// Puts formulas' source text back where placeholders ended up in literal text, e.g. in
    /// indented code.
    pub fn restore<'t>(&self, text: &'t str) -> std::borrow::Cow<'t, str> {
        if self.formulas.is_empty() || !text.contains("<m-") {
            return text.into();
        }
        let (mut out, mut rest) = (String::new(), text);
        while let Some(at) = rest.find("<m-") {
            let found = rest[at + 1..].find("></m-").and_then(|len| {
                let tag = &rest[at + 1..at + 1 + len];
                let whole = format!("<{tag}></{tag}>");
                let k = self.formula(tag)?;
                rest[at..]
                    .starts_with(&whole)
                    .then_some((k, at + whole.len()))
            });
            let Some((k, end)) = found else {
                out.push_str(&rest[..at + 3]);
                rest = &rest[at + 3..];
                continue;
            };
            let formula = &self.formulas[k];
            let delimiter = if formula.src.len() - formula.tex.len() == 4 {
                "$$"
            } else {
                "$"
            };
            out.push_str(&rest[..at]);
            out.push_str(delimiter);
            out.push_str(&formula.tex);
            out.push_str(delimiter);
            rest = &rest[end..];
        }
        out.push_str(rest);
        out.into()
    }
}

pub fn extract(source: &str, cache: &mut MathCache) -> Extracted {
    let mut out = Extracted {
        markdown: String::with_capacity(source.len()),
        formulas: Vec::new(),
        stretches: Vec::new(),
    };
    let mut done = front_matter_len(source);
    for (range, display) in scan(source, done) {
        let n_delimiter = if display { 2 } else { 1 };
        let tex = &source[range.start + n_delimiter..range.end - n_delimiter];
        // like mdbook-katex, leave what KaTeX rejects as Markdown: often prose between two prices
        let Some(html) = cache.render(tex, display) else {
            continue;
        };
        out.stretches.push((out.markdown.len(), done));
        out.markdown.push_str(&source[done..range.start]);
        let k = out.formulas.len();
        out.markdown.push_str(&format!("<m-{k}></m-{k}>"));
        out.formulas.push(Formula {
            html,
            tex: tex.to_string(),
            src: range.clone(),
        });
        done = range.end;
    }
    out.stretches.push((out.markdown.len(), done));
    out.markdown.push_str(&source[done..]);
    out
}

/// Bytes of YAML front matter, which is not shown: from a first line `---` to the next one, with a
/// `key:` right after the first, so that a rule and a heading stay.
fn front_matter_len(source: &str) -> usize {
    let mut lines = source.split_inclusive('\n');
    let first = lines.next().unwrap_or_default();
    let mut len = first.len();
    for (n, line) in lines.enumerate() {
        len += line.len();
        if first.trim_end() != "---" || (n == 0 && !line.contains(':')) {
            return 0;
        }
        if n > 0 && matches!(line.trim_end(), "---" | "...") {
            return len;
        }
    }
    0
}

/// Formulas in `text` from `start`: their range with delimiters, and whether they are display math.
/// Follows mdbook-katex's scanner: `\` escapes one byte, code between equal runs of backticks is
/// skipped, and an unclosed delimiter or code span ends the scan. Unlike it, but like TeX,
/// `$...$` cannot span paragraphs or list items, except inside an environment, and cannot end at a
/// `$` that starts a price or variable: two of these are not a formula.
fn scan(text: &str, start: usize) -> Vec<(Range<usize>, bool)> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = start;
    while at < bytes.len() {
        match bytes[at] {
            b'$' => {
                let display = bytes.get(at + 1) == Some(&b'$');
                let Some(end) = math_end(text, at, display) else {
                    break;
                };
                // `$5 and $10`, `$HOME or $PATH`, `$5 $\times$`; `$a ⇒ $` and `$\times$10` have formulas
                let opens_next = bytes.get(end).is_some_and(|&next| {
                    next.is_ascii_digit() && !has_command(&text[at..end])
                        || bytes[end - 2].is_ascii_whitespace()
                            && (next.is_ascii_alphabetic() || b"_{\\".contains(&next))
                });
                if !display && (opens_next || spans_paragraphs(&text[at..end])) {
                    at += 1;
                    continue;
                }
                found.push((at..end, display));
                at = end;
            }
            b'\\' => at += 2,
            b'`' => match code_end(text, at) {
                Some(end) => at = end,
                None => break,
            },
            _ => at += 1,
        }
    }
    found
}

/// Whether `text` has a TeX command, e.g. `\times`, which prose hardly has.
fn has_command(text: &str) -> bool {
    text.as_bytes()
        .windows(2)
        .any(|pair| pair[0] == b'\\' && pair[1].is_ascii_alphabetic())
}

/// Whether `tex` has a blank line or, unless it has a command, a list item's start outside
/// `\begin...\end`, i.e. is not one formula.
fn spans_paragraphs(tex: &str) -> bool {
    let mut n_open = 0;
    let can_be_list = !has_command(tex);
    tex.split('\n').enumerate().any(|(n, line)| {
        n_open += line.matches("\\begin").count() as i64 - line.matches("\\end").count() as i64;
        n > 0 && n_open <= 0 && (line.trim().is_empty() || can_be_list && starts_item(line))
    })
}

fn starts_item(line: &str) -> bool {
    let line = line.trim_start();
    let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let after_marker = if rest.len() < line.len() {
        rest.strip_prefix(['.', ')'])
    } else {
        line.strip_prefix(['-', '*', '+'])
    };
    after_marker.is_some_and(|rest| rest.starts_with(' '))
}

/// End of the math opening at `start`: after the first closing delimiter not escaped by an odd
/// number of backslashes.
fn math_end(text: &str, start: usize, display: bool) -> Option<usize> {
    let delimiter = if display { "$$" } else { "$" };
    let mut at = start + delimiter.len();
    loop {
        at += text[at..].find(delimiter)?;
        let n_backslashes = text.as_bytes()[..at]
            .iter()
            .rev()
            .take_while(|&&b| b == b'\\')
            .count();
        at += delimiter.len();
        if n_backslashes % 2 == 0 {
            return Some(at);
        }
    }
}

/// End of the code opening with the run of backticks at `start`.
fn code_end(text: &str, start: usize) -> Option<usize> {
    let run = |at: usize| {
        text.as_bytes()[at..]
            .iter()
            .take_while(|&&b| b == b'`')
            .count()
    };
    let n_open = run(start);
    let mut at = start + n_open;
    loop {
        at += text[at..].find('`')?;
        let n_close = run(at);
        at += n_close;
        if n_close == n_open {
            return Some(at);
        }
    }
}

/// Text of rendered KaTeX, which mdBook uses in heading ids.
pub fn plain_text(html: &str) -> String {
    let mut text = String::new();
    for token in crate::tokenizer::parse_html(html) {
        if let html5ever::tokenizer::Token::CharacterTokens(chars) = token {
            text.push_str(&chars);
        }
    }
    text
}
