//! `render [--map] FILE.md...`: writes each file's HTML beside `OUT_DIR/FILE.html`, in parallel.
use md_render::{MathCache, Options, render};
use std::path::Path;

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    let out = std::env::var("OUT_DIR").expect("set OUT_DIR");
    std::thread::scope(|scope| {
        for files in files.chunks(files.len().div_ceil(4).max(1)) {
            let out = &out;
            scope.spawn(move || {
                let mut cache = MathCache::default();
                for file in files {
                    let source = std::fs::read_to_string(file).expect("readable Markdown");
                    let html = render(&source, &Options::default(), &mut cache).html();
                    let to = Path::new(out).join(file).with_extension("html");
                    std::fs::create_dir_all(to.parent().expect("has a parent")).expect("mkdir");
                    std::fs::write(to, html).expect("write");
                }
            });
        }
    });
}
