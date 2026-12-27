use std::io::stderr;

use anyhow::Result;
use clap::Parser;
use mdbook_ls::run_mdbook_ls;
use tracing::*;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(stderr)
        .with_env_filter(EnvFilter::from_default_env())
        .init();
    let app = App::parse();
    debug!(?app);
    run_mdbook_ls().await
}

// 🧑 "Pretty much all our CLI should specify how much resource they take, mainly the significant ones."
#[derive(Clone, Debug, Parser)]
#[command(
    version,
    about,
    after_help = "Resource usage:
Very little until the preview is opened.
A full rebuild renders the whole book and copies its assets into a temporary directory (under TMPDIR).
Each live update of a chapter copies the assets again,
so disk writes while typing grow with the size of the book's assets.
Allow disk space for at least 2 copies of the built book.
The preprocessors that the book configures run as extra processes."
)]
struct App {}
