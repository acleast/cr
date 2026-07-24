# Repository Guidelines

## Project Structure & Module Organization

This is a small Rust 2021 CLI project named `cr`. The binary entrypoint is `src/main.rs`, which is also exposed as the `cr` library target for integration tests. Public helpers such as config loading, report generation, verdict parsing, and Git metadata handling live in this file. Integration tests are in `tests/integration_test.rs`. There are no checked-in assets; build output belongs under `target/` and is ignored.

## Build, Test, and Development Commands

- `cargo build` compiles the debug binary.
- `cargo build --release` creates the optimized CLI at `target/release/cr`.
- `cargo test` runs integration tests under `tests/`.
- `cargo fmt --check` verifies Rust formatting; run `cargo fmt` before committing formatting fixes.
- `cargo clippy --all-targets -- -D warnings` checks lint quality when Clippy is installed.
- `cargo run -- push [git push args...]` runs the review-and-push flow locally.
- `cargo run -- upload-report <report.md>` uploads an existing report through the configured upload method.

## Coding Style & Naming Conventions

Use standard Rust formatting with 4-space indentation and Rust 2021 idioms. Prefer `snake_case` for functions and variables, `PascalCase` for structs and enums, and clear enum variants such as `Verdict::Approve`. Keep fallible operations returning `anyhow::Result` with actionable `.context(...)` messages, matching existing code. The current code includes Chinese user-facing messages and comments; keep that style for CLI output that users will read.

## Testing Guidelines

Add integration tests in `tests/integration_test.rs` for public behavior exposed by the `cr` library target. Use descriptive test names such as `test_verdict_reject_takes_priority`. Prefer temporary files or directories via `tempfile` for filesystem behavior. Cover parsing, filename generation, report content, and config handling before changing push or upload logic.

## Commit & Pull Request Guidelines

Recent history uses Conventional Commit prefixes, primarily `feat:`, `fix:`, and `chore:`. Keep subjects concise and behavior-focused, for example `fix: resolve remote branch from refspec`. Pull requests should describe the CLI behavior changed, list verification commands run, and call out any configuration or network/upload assumptions. Link related issues when available and include terminal output snippets only when they clarify behavior.

## Security & Configuration Tips

Runtime config is created under the user config directory as `cr/config.toml`. Do not commit personal config, upload tokens, generated reports, or local secrets. Treat HTTP bearer tokens and SMB paths as sensitive, and prefer tests that avoid real network or Git push side effects.
