# Resource usage
(authored by agents unless marked 🧑)

Static review on 2026-12-20 at `6e8fae39c8f75db5b50dc1212ab6af192fab5ce6`. Peak RAM and scratch use are unknown. Rust compilation writes dependencies, intermediate objects and linked binaries under the Cargo target directory.

CI runs cargo test --workspace and cargo clippy --workspace. The workspace has no build.rs or tracked Cargo.lock. It pins five mdBook crates to 077b24fc and includes the incremental preview package. Review the resolved build scripts, macros and configured external preprocessors before running them. Use one Cargo job and one test thread. The rendering and source search unit tests exercise text transformations.

A preview creates a temporary output directory, watches source files, serves results and schedules concurrent rebuilds. Rendering traverses output directories and rewrites HTML. Repeated changes can trigger further reads, rendering and writes. CPU and memory depend on the number of concurrent tasks and the sizes of the book and output. Use a small fixture with output outside the watched tree. Stop the watcher and server after the check.
