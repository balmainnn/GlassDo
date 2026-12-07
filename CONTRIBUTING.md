# Contributing to GlassDo

Thank you for your interest in contributing to **GlassDo**!

## Development Setup
1. Install [Rust](https://rustup.rs/) (stable MSVC or GNU toolchain on Windows 10/11).
2. Clone the repository and run tests:
   ```powershell
   cargo test
   ```
3. Run formatting and Clippy before opening a PR:
   ```powershell
   cargo fmt --all
   cargo clippy --all-targets -- -D warnings
   ```

## Guidelines
- Keep dependencies minimal — binary size and idle memory are core product features.
- Never introduce polling loops or background timers when idle.
- Preserve existing JSON schema compatibility or increment `schema_version` with a migration path.
- Ensure changes degrade gracefully on Windows 10 (build 1909+) as well as Windows 11.
