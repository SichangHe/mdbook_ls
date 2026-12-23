//! Builds the page tree from Markdown events, adapted from mdBook 0.5.4
//! `crates/mdbook-html/src/html/tree.rs` and `hide_lines.rs`, which are licensed under the
//! Mozilla Public License 2.0 (<https://mozilla.org/MPL/2.0/>), as is this file.
//! Differences: source positions, formulas, and no playground, Font Awesome or warnings.
use crate::Options;
use crate::math::{Extracted, plain_text};
use crate::tokenizer::parse_html;
use ego_tree::{NodeId, NodeRef, Tree};
use html5ever::tokenizer::{TagKind, Token};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Tag, TagEnd};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

pub enum Node {
    Element(Element),
    Text(Text),
    Comment(String),
    /// Copied as is, e.g. scripts.
    Raw(String),
    /// Index of a formula.
    Math(usize),
    /// The root.
    Fragment,
}

/// Text to escape, and where stretches of it come from.
#[derive(Default)]
pub struct Text {
    pub text: String,
    pub pieces: Vec<Piece>,
}

/// The `len` bytes of text at `at` come from `src`; character by character if `exact`.
pub struct Piece {
    pub at: usize,
    pub len: usize,
    pub src: Range<usize>,
    pub exact: bool,
}

pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub self_closing: bool,
    /// Written as HTML in the Markdown.
    pub was_raw: bool,
    pub src: Option<Range<usize>>,
}

impl Element {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            attrs: Vec::new(),
            self_closing: false,
            was_raw: false,
            src: None,
        }
    }

    fn with(mut self, name: &str, value: impl Into<String>) -> Self {
        self.set_attr(name, value);
        self
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        let (_, value) = self.attrs.iter().find(|(k, _)| k == name)?;
        Some(value)
    }

    fn set_attr(&mut self, name: &str, value: impl Into<String>) {
        match self.attrs.iter_mut().find(|(k, _)| k == name) {
            Some((_, old)) => *old = value.into(),
            None => self.attrs.push((name.to_string(), value.into())),
        }
    }

    pub fn heading_level(&self) -> Option<u8> {
        match self.name.as_bytes() {
            [b'h', level @ b'1'..=b'6'] => Some(level - b'0'),
            _ => None,
        }
    }
}

struct Builder<'a, Events> {
    events: Events,
    source: &'a str,
    math: &'a Extracted,
    options: &'a Options<'a>,
    tree: Tree<Node>,
    current: NodeId,
    stack: Vec<NodeId>,
    in_table_head: bool,
    alignments: Vec<Alignment>,
    n_cell: usize,
    /// Footnote name → (displayed number, references so far).
    footnote_numbers: HashMap<String, (usize, u32)>,
    footnote_defs: HashMap<String, NodeId>,
}

pub fn build<'a>(
    events: impl Iterator<Item = (Event<'a>, Range<usize>)>,
    source: &'a str,
    math: &'a Extracted,
    options: &'a Options<'a>,
) -> Tree<Node> {
    let tree = Tree::new(Node::Fragment);
    let root = tree.root().id();
    let mut builder = Builder {
        events,
        source,
        math,
        options,
        tree,
        current: root,
        stack: vec![root],
        in_table_head: false,
        alignments: Vec::new(),
        n_cell: 0,
        footnote_numbers: HashMap::new(),
        footnote_defs: HashMap::new(),
    };
    while let Some((event, range)) = builder.events.next() {
        builder.event(event, range);
    }
    builder.current = root;
    builder.move_footnotes();
    builder.link_headings();
    if !options.source_map {
        builder.hide_rust_lines();
    }
    builder.tree
}

impl<'a, Events: Iterator<Item = (Event<'a>, Range<usize>)>> Builder<'a, Events> {
    fn append(&mut self, node: Node) -> NodeId {
        self.tree
            .get_mut(self.current)
            .expect("the current node is in the tree")
            .append(node)
            .id()
    }

    fn push(&mut self, element: Element) {
        self.current = self.append(Node::Element(element));
        self.stack.push(self.current);
    }

    /// Enters a wrapper that the next `pop` also leaves.
    fn push_wrapper(&mut self, element: Element) {
        self.current = self.append(Node::Element(element));
    }

    fn pop(&mut self) {
        self.stack.pop();
        self.current = *self.stack.last().expect("the root is never popped");
    }

    fn src(&self, range: &Range<usize>) -> Range<usize> {
        self.math.to_source(range.start)..self.math.to_source(range.end)
    }

    /// Appends `text` that came from `range` of the Markdown, merging it into a preceding text
    /// node so that later steps see whole texts.
    fn text(&mut self, text: &str, range: Option<Range<usize>>) {
        let text = self.math.restore(text);
        let src = range.map(|range| {
            let src = self.src(&range);
            let found = self
                .source
                .get(src.clone())
                .and_then(|whole| whole.find(&*text));
            match found {
                Some(at) => (src.start + at..src.start + at + text.len(), true),
                None => (src, false),
            }
        });
        let mut current = self
            .tree
            .get_mut(self.current)
            .expect("the current node is in the tree");
        if !matches!(
            current
                .last_child()
                .map(|mut n| matches!(n.value(), Node::Text(_))),
            Some(true)
        ) {
            current.append(Node::Text(Text::default()));
        }
        let mut last = current.last_child().expect("a text node was just ensured");
        let Node::Text(node) = last.value() else {
            return;
        };
        if let Some((src, exact)) = src {
            let piece = Piece {
                exact,
                at: node.text.len(),
                len: text.len(),
                src,
            };
            match node.pieces.last_mut() {
                Some(prev)
                    if prev.exact
                        && piece.exact
                        && prev.at + prev.len == piece.at
                        && prev.src.end == piece.src.start =>
                {
                    prev.len += piece.len;
                    prev.src.end = piece.src.end;
                }
                _ => node.pieces.push(piece),
            }
        }
        node.text.push_str(&text);
    }

    fn event(&mut self, event: Event<'a>, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text, Some(range)),
            Event::Code(code) => {
                self.push(Element::new("code"));
                self.text(&code, Some(range));
                self.pop();
            }
            Event::InlineHtml(html) => self.html(&html, &[(0, range.start)]),
            Event::FootnoteReference(name) => self.footnote_reference(&name),
            Event::SoftBreak => self.text("\n", Some(range)),
            Event::HardBreak => {
                self.append(Node::Element(Element::new("br")));
            }
            Event::Rule => {
                let mut rule = Element::new("hr");
                rule.src = Some(self.src(&range));
                self.append(Node::Element(rule));
            }
            Event::TaskListMarker(checked) => {
                let mut input = Element::new("input")
                    .with("disabled", "")
                    .with("type", "checkbox");
                if checked {
                    input.set_attr("checked", "");
                }
                self.push(input);
                self.append(Node::Text(Text {
                    text: " ".into(),
                    pieces: Vec::new(),
                }));
                self.pop();
            }
            // only inside `Tag::HtmlBlock`, or with math parsing on
            Event::Html(_) | Event::InlineMath(_) | Event::DisplayMath(_) => {}
        }
    }

    fn start(&mut self, tag: Tag<'a>, range: Range<usize>) {
        let element = match tag {
            Tag::Paragraph => Element::new("p"),
            Tag::Heading {
                level,
                id,
                classes,
                attrs,
            } => {
                let mut heading = Element::new(&level.to_string());
                for (name, value) in attrs {
                    heading.set_attr(&name, value.unwrap_or_else(|| "".into()));
                }
                if let Some(id) = id {
                    heading.set_attr("id", id);
                }
                if !classes.is_empty() {
                    heading.set_attr("class", classes.join(" "));
                }
                heading
            }
            Tag::BlockQuote(None) => Element::new("blockquote"),
            Tag::BlockQuote(Some(kind)) => {
                let (class, icon, title) = crate::admonitions::select_tag(kind);
                self.push(
                    Element::new("blockquote")
                        .with("class", format!("blockquote-tag blockquote-tag-{class}")),
                );
                self.push(Element::new("p").with("class", "blockquote-tag-title"));
                self.push(
                    Element::new("svg")
                        .with("viewbox", "0 0 16 16")
                        .with("width", "18")
                        .with("height", "18"),
                );
                self.append(Node::Raw(icon.to_string()));
                self.pop();
                self.text(title, None);
                self.pop();
                return;
            }
            Tag::CodeBlock(kind) => {
                let mut code = Element::new("code");
                if let CodeBlockKind::Fenced(info) = kind {
                    let words: Vec<_> = info
                        .split([' ', '\t', ','])
                        .filter(|word| !word.is_empty())
                        .collect();
                    if !words.is_empty() {
                        code.set_attr("class", format!("language-{}", words.join(" ")));
                    }
                }
                self.push_wrapper(Element::new("pre"));
                code
            }
            Tag::HtmlBlock => {
                let (mut html, mut lines) = (String::new(), Vec::new());
                for (event, range) in self.events.by_ref() {
                    match event {
                        Event::Html(text) | Event::Text(text) => {
                            lines.push((html.len(), range.start));
                            html.push_str(&text);
                        }
                        _ => break,
                    }
                }
                return self.html(&html, &lines);
            }
            Tag::List(Some(1)) => Element::new("ol"),
            Tag::List(Some(start)) => Element::new("ol").with("start", start.to_string()),
            Tag::List(None) => Element::new("ul"),
            Tag::Item => Element::new("li"),
            Tag::FootnoteDefinition(name) => {
                if self.footnote_defs.contains_key(&*name) {
                    return self.skip_to_end(|_| {});
                }
                self.push(Element::new("li").with("id", format!("footnote-{name}")));
                self.footnote_defs.insert(name.to_string(), self.current);
                return;
            }
            Tag::DefinitionList => Element::new("dl"),
            Tag::DefinitionListTitle => Element::new("dt"),
            Tag::DefinitionListDefinition => Element::new("dd"),
            Tag::Table(alignments) => {
                self.alignments = alignments;
                self.push_wrapper(Element::new("div").with("class", "table-wrapper"));
                Element::new("table")
            }
            Tag::TableHead => {
                self.in_table_head = true;
                self.n_cell = 0;
                self.push_wrapper(Element::new("thead"));
                Element::new("tr")
            }
            Tag::TableRow => {
                self.n_cell = 0;
                Element::new("tr")
            }
            Tag::TableCell => {
                let cell = Element::new(if self.in_table_head { "th" } else { "td" });
                match self.alignments.get(self.n_cell) {
                    Some(Alignment::Left) => cell.with("style", "text-align: left"),
                    Some(Alignment::Center) => cell.with("style", "text-align: center"),
                    Some(Alignment::Right) => cell.with("style", "text-align: right"),
                    Some(Alignment::None) | None => cell,
                }
            }
            Tag::Emphasis => Element::new("em"),
            Tag::Strong => Element::new("strong"),
            Tag::Strikethrough => Element::new("del"),
            Tag::Superscript => Element::new("sup"),
            Tag::Subscript => Element::new("sub"),
            Tag::Link {
                link_type,
                dest_url,
                title,
                ..
            } => {
                let href = match link_type {
                    LinkType::Email => format!("mailto:{dest_url}"),
                    _ => self.link(&dest_url),
                };
                let mut link = Element::new("a").with("href", href);
                if !title.is_empty() {
                    link.set_attr("title", self.math.restore(&title));
                }
                link
            }
            Tag::Image {
                dest_url, title, ..
            } => return self.image(&dest_url, &title, range),
            Tag::MetadataBlock(_) => return self.skip_to_end(|_| {}),
        };
        self.push(element);
    }

    /// An image; outside links, with mdBook's click-to-zoom wrapper.
    fn image(&mut self, url: &str, title: &str, range: Range<usize>) {
        let image = |alt: &str, this: &Self| {
            let mut image = Element::new("img").with("src", this.link(url));
            if !title.is_empty() {
                image.set_attr("title", this.math.restore(title));
            }
            image.set_attr("alt", alt);
            image.src = Some(this.src(&range));
            image
        };
        let mut alt = String::new();
        self.skip_to_end(|event| match event {
            Event::InlineHtml(text) | Event::Code(text) | Event::Text(text) => {
                alt.push_str(&text);
            }
            Event::SoftBreak | Event::HardBreak | Event::Rule => alt.push(' '),
            _ => {}
        });
        let alt = self.math.restore(&alt).into_owned();
        let in_link = self.stack.iter().any(|&id| {
            matches!(self.tree.get(id).map(|n| n.value()), Some(Node::Element(el)) if el.name == "a")
        });
        if in_link {
            self.append(Node::Element(image(&alt, self)));
            return;
        }
        self.push(Element::new("label").with("class", "checkbox-label"));
        self.append(Node::Element(
            Element::new("input")
                .with("class", "checkbox-img")
                .with("type", "checkbox"),
        ));
        self.append(Node::Element(image(&alt, self)));
        self.push_wrapper(Element::new("span").with("class", "img-wrapper"));
        self.append(Node::Element(image(&alt, self)));
        self.pop();
    }

    fn end(&mut self, tag: TagEnd) {
        // HTML tags left open end with the Markdown element around them
        while let Some(Node::Element(el)) = self.tree.get(self.current).map(|n| n.value())
            && el.was_raw
            && self.stack.len() > 1
        {
            self.pop();
        }
        self.pop();
        match tag {
            TagEnd::TableHead => {
                self.in_table_head = false;
                self.push(Element::new("tbody"));
            }
            TagEnd::TableCell => self.n_cell += 1,
            TagEnd::Table => self.pop(),
            _ => {}
        }
    }

    /// Consumes events up to the end of the element just started, passing each to `see`.
    fn skip_to_end(&mut self, mut see: impl FnMut(Event<'a>)) {
        let mut n_open = 0;
        for (event, _) in self.events.by_ref() {
            match event {
                Event::Start(_) => n_open += 1,
                Event::End(_) if n_open == 0 => return,
                Event::End(_) => n_open -= 1,
                event => see(event),
            }
        }
    }

    /// Appends HTML; `lines` maps offsets in it to offsets in the Markdown.
    fn html(&mut self, html: &str, lines: &[(usize, usize)]) {
        let mut at = 0;
        let mut is_raw = false;
        for token in parse_html(html) {
            match token {
                Token::TagToken(tag) => {
                    at = tag_end(html, at);
                    is_raw =
                        tag.kind == TagKind::StartTag && matches!(&*tag.name, "script" | "style");
                    if let Some(k) = self.math.formula(&tag.name) {
                        if tag.kind == TagKind::StartTag {
                            self.append(Node::Math(k));
                        }
                    } else if tag.kind == TagKind::StartTag {
                        self.start_html(tag);
                    } else if matches!(self.tree.get(self.current).map(|n| n.value()),
                        Some(Node::Element(el)) if el.name == *tag.name && el.was_raw)
                    {
                        self.pop();
                    }
                }
                Token::CommentToken(comment) => {
                    at = html[at..]
                        .find("-->")
                        .map_or(html.len(), |len| at + len + 3);
                    let comment = self.math.restore(&comment).into_owned();
                    self.append(Node::Comment(comment));
                }
                Token::CharacterTokens(chars) if is_raw => {
                    let raw = self.math.restore(&chars).into_owned();
                    self.append(Node::Raw(raw));
                }
                Token::CharacterTokens(chars) => {
                    let mut range = None;
                    if html[at..].starts_with(&*chars) {
                        let line = lines.partition_point(|&(start, _)| start <= at);
                        range = line.checked_sub(1).map(|line| {
                            let start = lines[line].1 + at - lines[line].0;
                            start..start + chars.len()
                        });
                        at += chars.len();
                    }
                    self.text(&chars, range);
                }
                Token::DoctypeToken(_)
                | Token::NullCharacterToken
                | Token::EOFToken
                | Token::ParseError(_) => {}
            }
        }
    }

    fn start_html(&mut self, tag: html5ever::tokenizer::Tag) {
        let mut element = Element::new(&tag.name);
        element.was_raw = true;
        element.self_closing = tag.self_closing;
        for attr in tag.attrs {
            let mut value = self.math.restore(&attr.value).into_owned();
            let is_url = matches!(
                (&*element.name, &*attr.name.local),
                ("a", "href" | "xlink:href")
            );
            if is_url {
                value = self.link(&value);
            }
            element.set_attr(&attr.name.local, value);
        }
        let is_closed = tag.self_closing || is_void_element(&tag.name);
        self.push(element);
        if is_closed {
            self.pop();
        }
    }

    fn link(&self, url: &str) -> String {
        let url = self.math.restore(url);
        if url.starts_with('#') || has_scheme(&url) {
            url.into_owned()
        } else {
            (self.options.link)(&url)
        }
    }

    fn footnote_reference(&mut self, name: &str) {
        let next = self.footnote_numbers.len() + 1;
        let (number, count) = self
            .footnote_numbers
            .entry(name.to_string())
            .or_insert((next, 0));
        *count += 1;
        let (number, count) = (*number, *count);
        let follows_another = self
            .tree
            .get(self.current)
            .and_then(|node| node.last_child())
            .is_some_and(|last| {
                matches!(last.value(), Node::Element(el) if el.attr("class") == Some("footnote-reference"))
            });
        if follows_another {
            self.text(" ", None);
        }
        self.push(
            Element::new("sup")
                .with("class", "footnote-reference")
                .with("id", format!("fr-{name}-{count}")),
        );
        self.push(Element::new("a").with("href", format!("#footnote-{name}")));
        self.text(&number.to_string(), None);
        self.pop();
        self.pop();
    }

    /// Moves referenced footnote definitions to the end, in order of first reference, with links
    /// back to the references. Unreferenced ones are dropped.
    fn move_footnotes(&mut self) {
        if self.footnote_defs.is_empty() {
            return;
        }
        let mut defs = Vec::new();
        for (name, id) in std::mem::take(&mut self.footnote_defs) {
            self.tree
                .get_mut(id)
                .expect("definitions are in the tree")
                .detach();
            if let Some(&(number, count)) = self.footnote_numbers.get(&name) {
                defs.push((number, count, name, id));
            }
        }
        defs.sort();
        self.append(Node::Element(Element::new("hr")));
        let list = self.append(Node::Element(
            Element::new("ol").with("class", "footnote-definition"),
        ));
        for (_, count, name, id) in defs {
            let ends_in_paragraph = self
                .tree
                .get(id)
                .and_then(|def| def.last_child())
                .filter(|last| matches!(last.value(), Node::Element(el) if el.name == "p"))
                .map(|last| last.id());
            self.current = ends_in_paragraph.unwrap_or(id);
            for usage in 1..=count {
                self.append(Node::Text(Text {
                    text: " ".into(),
                    pieces: Vec::new(),
                }));
                self.push(Element::new("a").with("href", format!("#fr-{name}-{usage}")));
                let nth = if usage == 1 {
                    String::new()
                } else {
                    usage.to_string()
                };
                self.text(&format!("↩{nth}"), None);
                self.stack.pop();
                self.current = ends_in_paragraph.unwrap_or(id);
            }
            self.tree
                .get_mut(list)
                .expect("the list was just added")
                .append_id(id);
        }
    }

    /// Gives headings and definition titles unique ids and wraps their content in `a.header`.
    fn link_headings(&mut self) {
        let mut used = HashSet::new();
        for id in
            self.elements(|el| !el.was_raw && (el.heading_level().is_some() || el.name == "dt"))
        {
            let mut text = String::new();
            let own_id = self.tree.get(id).and_then(|node| {
                node_text(node, self.math, &mut text);
                match node.value() {
                    Node::Element(el) => el.attr("id").map(String::from),
                    _ => None,
                }
            });
            let anchor = own_id.unwrap_or_else(|| unique_id(id_from_text(&text), &mut used));
            let mut link = self.tree.orphan(Node::Element(
                Element::new("a")
                    .with("class", "header")
                    .with("href", format!("#{anchor}")),
            ));
            link.reparent_from_id_append(id);
            let link = link.id();
            let mut heading = self.tree.get_mut(id).expect("headings are in the tree");
            heading.append_id(link);
            if let Node::Element(el) = heading.value() {
                el.set_attr("id", anchor);
            }
        }
    }

    /// Marks rustdoc's hidden lines in Rust code as `span.boring`.
    fn hide_rust_lines(&mut self) {
        for id in self.elements(|el| el.name == "code") {
            let mut code = self.tree.get_mut(id).expect("code is in the tree");
            let is_rust = matches!(code.value(), Node::Element(el)
                if el.attr("class").is_some_and(|c| c.split(' ').any(|c| c == "language-rust")));
            let Some(mut child) = code.first_child().filter(|_| is_rust) else {
                continue;
            };
            if child.has_siblings() {
                continue;
            }
            let Node::Text(text) = child.value() else {
                continue;
            };
            let text = std::mem::take(&mut text.text);
            child.detach();
            let mut lines = text.lines().peekable();
            while let Some(line) = lines.next() {
                let newline = if lines.peek().is_some() { "\n" } else { "" };
                let indent = &line[..line.len() - line.trim_start().len()];
                let rest = &line[indent.len()..];
                let (hidden, shown) = match rest.strip_prefix('#') {
                    Some(rest) if rest.starts_with('#') => (false, rest),
                    Some("") => (true, ""),
                    Some(rest) if rest.starts_with(' ') => (true, &rest[1..]),
                    _ => (false, rest),
                };
                let text = Node::Text(Text {
                    text: format!("{indent}{shown}{newline}"),
                    pieces: Vec::new(),
                });
                if hidden {
                    code.append(Node::Element(Element::new("span").with("class", "boring")))
                        .append(text);
                } else {
                    code.append(text);
                }
            }
        }
    }

    fn elements(&self, want: impl Fn(&Element) -> bool) -> Vec<NodeId> {
        self.tree
            .root()
            .descendants()
            .filter(|node| matches!(node.value(), Node::Element(el) if want(el)))
            .map(|node| node.id())
            .collect()
    }
}

/// End of the HTML tag starting at or after `at`.
fn tag_end(html: &str, at: usize) -> usize {
    let mut quote = None;
    let start = html[at..].find('<').map_or(html.len(), |len| at + len);
    for (i, b) in html.bytes().enumerate().skip(start) {
        match (quote, b) {
            (None, b'>') => return i + 1,
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), b) if q == b => quote = None,
            _ => {}
        }
    }
    html.len()
}

fn node_text(node: NodeRef<'_, Node>, math: &Extracted, out: &mut String) {
    for child in node.descendants() {
        match child.value() {
            Node::Text(text) => out.push_str(&text.text),
            Node::Math(k) => out.push_str(&plain_text(&math.formulas[*k].html)),
            _ => {}
        }
    }
}

fn id_from_text(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            c if c.is_alphanumeric() || c == '_' || c == '-' => Some(c),
            c if c.is_whitespace() => Some('-'),
            _ => None,
        })
        .collect()
}

fn unique_id(id: String, used: &mut HashSet<String>) -> String {
    if used.insert(id.clone()) {
        return id;
    }
    (1..)
        .map(|n| format!("{id}-{n}"))
        .find(|candidate| used.insert(candidate.clone()))
        .expect("numbers do not run out")
}

/// Whether `url` starts like `https:`; as in mdBook, only lowercase schemes count.
fn has_scheme(url: &str) -> bool {
    url.split_once(':').is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_lowercase())
            && scheme
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'+' | b'.' | b'-'))
    })
}

pub fn is_void_element(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// First source position in `node`.
pub fn first_src(node: NodeRef<'_, Node>, math: &Extracted) -> Option<usize> {
    node.descendants()
        .filter_map(|n| match n.value() {
            Node::Element(el) => el.src.as_ref().map(|src| src.start),
            Node::Text(text) => text.pieces.iter().map(|p| p.src.start).min(),
            Node::Math(k) => Some(math.formulas[*k].src.start),
            _ => None,
        })
        .min()
}
