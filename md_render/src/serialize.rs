//! Turns the page tree into HTML blocks, adapted from mdBook 0.5.4
//! `crates/mdbook-html/src/html/serialize.rs`, which is licensed under the Mozilla Public
//! License 2.0 (<https://mozilla.org/MPL/2.0/>), as is this file.
use crate::math::Extracted;
use crate::tree::{Element, Node, Text, first_src, is_void_element};
use crate::{Block, Heading, Rendered};
use ego_tree::iter::Edge;
use ego_tree::{NodeRef, Tree};
use std::fmt::Write;

struct Writer<'a> {
    math: &'a Extracted,
    source_map: bool,
    out: String,
    /// Source position that written positions are relative to.
    base: usize,
}

pub fn serialize(tree: &Tree<Node>, math: &Extracted, source_map: bool) -> Rendered {
    let mut w = Writer {
        math,
        source_map,
        out: String::new(),
        base: 0,
    };
    let mut starts: Vec<(usize, usize)> = Vec::new();
    let mut headings = Vec::new();
    for child in tree.root().children() {
        if starts.is_empty() || matches!(child.value(), Node::Element(_)) {
            w.base = first_src(child, math).unwrap_or(w.base);
            starts.push((w.out.len(), w.base));
        }
        w.node(child, &mut headings);
    }
    let ends = starts.iter().skip(1).map(|s| s.0).chain([w.out.len()]);
    let blocks = starts
        .iter()
        .zip(ends)
        .map(|(&(start, src), end)| Block {
            src,
            html: w.out[start..end].to_string(),
        })
        .collect();
    Rendered { blocks, headings }
}

impl Writer<'_> {
    fn node(&mut self, node: NodeRef<'_, Node>, headings: &mut Vec<Heading>) {
        let mut link_start = 0;
        for edge in node.traverse() {
            match edge {
                Edge::Open(node) => match node.value() {
                    Node::Element(el) => {
                        self.open(el, node);
                        if el.attr("class") == Some("header") {
                            link_start = self.out.len();
                        }
                    }
                    Node::Text(text) => self.text(text, is_code_block(node.parent())),
                    Node::Comment(comment) => {
                        self.out.push_str("<!--");
                        self.out.push_str(comment);
                        self.out.push_str("-->");
                    }
                    Node::Raw(raw) => self.out.push_str(raw),
                    Node::Math(k) => self.formula(*k),
                    Node::Fragment => {}
                },
                Edge::Close(node) => {
                    let Node::Element(el) = node.value() else {
                        continue;
                    };
                    if el.attr("class") == Some("header")
                        && let Some(Node::Element(parent)) = node.parent().map(|p| p.value())
                        && let (Some(level), Some(id)) = (parent.heading_level(), parent.attr("id"))
                    {
                        headings.push(Heading {
                            level,
                            id: id.to_string(),
                            html: self.out[link_start..].to_string(),
                        });
                    }
                    self.close(el);
                }
            }
        }
    }

    fn open(&mut self, el: &Element, node: NodeRef<'_, Node>) {
        if is_block(&el.name) && !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
        self.out.push('<');
        self.out.push_str(&el.name);
        for (name, value) in &el.attrs {
            self.attr(name, value);
        }
        if self.source_map {
            if let Some(src) = &el.src {
                self.position(src.start, src.end);
            }
            if is_code_block(Some(node)) {
                self.line_starts(node);
            }
        }
        self.out.push_str(if el.self_closing { " />" } else { ">" });
    }

    fn close(&mut self, el: &Element) {
        if el.self_closing || is_void_element(&el.name) {
            return;
        }
        self.out.push_str("</");
        self.out.push_str(&el.name);
        self.out.push('>');
        if is_block(&el.name) {
            self.out.push('\n');
        }
    }

    fn attr(&mut self, name: &str, value: &str) {
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        self.out.push_str(&escape_attr(value));
        self.out.push('"');
    }

    fn relative(&self, src: usize) -> i64 {
        src as i64 - self.base as i64
    }

    fn position(&mut self, start: usize, end: usize) {
        let (start, end) = (self.relative(start), self.relative(end));
        // writing to a `String` cannot fail
        let _ = write!(self.out, " data-s=\"{start}\" data-e=\"{end}\"");
    }

    /// Where each line of the code block `code` starts in the source. Lines are marked on the
    /// block, not in it, because syntax highlighting rebuilds its content.
    fn line_starts(&mut self, code: NodeRef<'_, Node>) {
        let Some(Node::Text(text)) = code.first_child().map(|n| n.value()) else {
            return;
        };
        let starts: Vec<String> = std::iter::once(0)
            .chain(text.text.match_indices('\n').map(|(at, _)| at + 1))
            .filter_map(|line| {
                let k = text.pieces.partition_point(|p| p.at <= line);
                let piece = text.pieces.get(k.checked_sub(1)?)?;
                Some(self.relative(piece.src.start + line - piece.at).to_string())
            })
            .collect();
        self.attr("data-l", &starts.join(","));
    }

    fn text(&mut self, text: &Text, in_code_block: bool) {
        if !self.source_map || in_code_block {
            return self.out.push_str(&escape(&text.text));
        }
        let mut done = 0;
        for piece in &text.pieces {
            let end = piece.at + piece.len;
            let content = &text.text[piece.at..end];
            self.out.push_str(&escape(&text.text[done..piece.at]));
            if content.trim().is_empty() {
                self.out.push_str(content);
            } else {
                self.out.push_str("<span");
                self.position(piece.src.start, piece.src.end);
                self.out.push('>');
                self.out.push_str(&escape(content));
                self.out.push_str("</span>");
            }
            done = end;
        }
        self.out.push_str(&escape(&text.text[done..]));
    }

    fn formula(&mut self, k: usize) {
        let formula = &self.math.formulas[k];
        self.out.push_str("<data class=\"katex-src\"");
        self.attr("value", &formula.tex);
        if self.source_map {
            self.position(formula.src.start, formula.src.end);
        }
        self.out.push('>');
        self.out.push_str(&formula.html);
        self.out.push_str("</data>");
    }
}

fn is_code_block(node: Option<NodeRef<'_, Node>>) -> bool {
    let is = |node: NodeRef<'_, Node>, name: &str| matches!(node.value(), Node::Element(el) if el.name == name && !el.was_raw);
    node.is_some_and(|node| is(node, "code") && node.parent().is_some_and(|p| is(p, "pre")))
}

/// Elements mdBook puts on their own line.
fn is_block(name: &str) -> bool {
    matches!(
        name,
        "blockquote"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "hr"
            | "li"
            | "ol"
            | "p"
            | "pre"
            | "table"
            | "tbody"
            | "thead"
            | "tr"
            | "ul"
    )
}

pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            c => out.push(c),
        }
    }
    out
}

fn escape_attr(text: &str) -> String {
    escape(text)
        .replace('\'', "&#39;")
        .replace('"', "&quot;")
        .replace('\\', "&#92;")
}
