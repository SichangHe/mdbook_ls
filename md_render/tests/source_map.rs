//! Every recorded position must point at the text shown there. Runs on a fixture, and on all
//! Markdown under `MD_CORPUS` if set.
use html5ever::tokenizer::Token;
use md_render::{MathCache, Options, render};
use std::path::{Path, PathBuf};

const FIXTURE: &str = include_str!("fixture.md");

fn attr(tag: &html5ever::tokenizer::Tag, name: &str) -> Option<String> {
    let attr = tag.attrs.iter().find(|a| &*a.name.local == name)?;
    Some(attr.value.to_string())
}

/// Checks one document; returns (exactly mapped bytes of text, problems).
fn check(source: &str, cache: &mut MathCache) -> (usize, Vec<String>) {
    let options = |source_map| Options {
        source_map,
        ..Options::default()
    };
    let mapped = render(source, &options(true), cache);
    let (mut n_exact, mut problems) = (0, Vec::new());
    for block in &mapped.blocks {
        let at = |rel: &str| (block.src as i64 + rel.parse::<i64>().expect("a number")) as usize;
        let tokens = md_render::tokens_for_test(&block.html);
        for (k, token) in tokens.iter().enumerate() {
            let Token::TagToken(tag) = token else {
                continue;
            };
            let (Some(start), Some(end)) = (attr(tag, "data-s"), attr(tag, "data-e")) else {
                continue;
            };
            let Some(src) = source.get(at(&start)..at(&end)) else {
                problems.push(format!("bad range {start}..{end} in {}", block.html));
                continue;
            };
            let shown: String = match &*tag.name {
                "data" => {
                    let tex = attr(tag, "value").expect("formulas carry their TeX");
                    if src.trim_matches('$') != tex.trim_matches('$') {
                        problems.push(format!("formula {tex:?} maps to {src:?}"));
                    }
                    continue;
                }
                "span" => tokens[k + 1..]
                    .iter()
                    .map_while(|t| match t {
                        Token::CharacterTokens(chars) => Some(&**chars),
                        _ => None,
                    })
                    .collect(),
                _ => continue,
            };
            if shown == src {
                n_exact += shown.len();
            } else if shown.len() == src.len() && !matches!(src, "..." | "---") {
                problems.push(format!("{shown:?} maps to {src:?}"));
            }
        }
    }
    (n_exact, problems)
}

fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir)
        .expect("readable directory")
        .flatten()
    {
        let path = entry.path();
        if path.is_dir() {
            markdown_files(&path, out);
        } else if path.is_file() && path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

#[test]
fn positions_point_at_the_text_shown() {
    let (n_exact, problems) = check(FIXTURE, &mut MathCache::default());
    assert!(problems.is_empty(), "{problems:#?}");
    assert!(n_exact > FIXTURE.len() / 3, "only {n_exact} bytes mapped");
    let Ok(corpus) = std::env::var("MD_CORPUS") else {
        return;
    };
    let mut files = Vec::new();
    markdown_files(Path::new(&corpus), &mut files);
    let n_problems: usize = std::thread::scope(|scope| {
        let workers: Vec<_> = files
            .chunks(files.len().div_ceil(4))
            .map(|files| {
                scope.spawn(move || {
                    let mut cache = MathCache::default();
                    let mut n_problems = 0;
                    for file in files {
                        let source = std::fs::read_to_string(file).expect("readable");
                        let (_, problems) = check(&source, &mut cache);
                        for problem in problems.iter().take(3) {
                            println!("{}: {problem}", file.display());
                        }
                        n_problems += problems.len();
                    }
                    n_problems
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().expect("no panic"))
            .sum()
    });
    assert_eq!(n_problems, 0);
}

#[test]
fn front_matter_is_hidden() {
    let html = |source: &str| render(source, &Options::default(), &mut MathCache::default()).html();
    assert_eq!(html("---\ntitle: a\ncost: $5\n---\n\nb\n"), html("b\n"));
    assert_eq!(html("---\r\ntitle: a\r\n---\r\nb\n"), html("b\n"));
    let shown = html("---\nTitle\n---\nb\n");
    assert!(shown.contains("<hr") && shown.contains("Title"));
    assert!(html("---\na: b\n").contains("a: b"));
}

#[test]
fn hidden_and_literal_math() {
    let html = |source: &str| render(source, &Options::default(), &mut MathCache::default()).html();
    assert!(html("    a $x$ b\n").contains("a $x$ b"));
    for prose in ["costs $5 and $10 today", "$HOME or $PATH", "$5-$10"] {
        assert!(!html(prose).contains("katex"), "{prose}");
    }
    assert!(html("$a ⇒ $ b").contains("\"katex\""));
    assert!(
        html("costs $5 and $10, so $x$")
            .matches("\"katex\"")
            .count()
            == 1
    );
    let n_formulas = |source: &str| html(source).matches("\"katex\"").count();
    assert_eq!(n_formulas("5$\\times$10 GB, $\\approx$3 s"), 2);
    assert_eq!(n_formulas("costs $5 $\\times$ 3, or $10"), 1);
    assert_eq!(n_formulas("so $a = \\alpha\n- b$ holds"), 1);
    assert_eq!(n_formulas("- costs $5\n- $\\alpha$ costs $6\n"), 1);
    // looks like a placeholder, but is not one
    assert!(html("$x$\n\n    <m-0></m-€€\n").contains("€€"));
    assert!(html("`$x$` \\$5 and \\$6").contains("$x$"));
    assert!(html("| a |\n| --- |\n| $|x|$ |\n").contains("katex"));
    assert!(!html("costs $5 [now](a)\n\nor $6").contains("katex"));
    assert!(html("$\\begin{matrix}\na\n\nb\n\\end{matrix}$").contains("katex-src"));
    assert!(!html("- costs $5\n- or $6\n").contains("katex"));
    assert!(html("[x](../a/b.md#c) [y](https://a.b/c.md)").contains("../a/b.html#c"));
}
