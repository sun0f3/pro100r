# AGENTS.md

## Project

- This is a 3D CAD application for furniture, inspired by Pro100.
- The UI is built with Rust and GPUI.
- Treat **Panel** as the primary domain entity: a sheet piece of chipboard (ДСП) or MDF. Preserve panel identity and its material in domain models, serialization, selection, and editing flows.

## Repository state

- The repository currently contains no application source or build configuration. Avoid inventing package names, commands, directory boundaries, or architecture until those files exist.
- When adding the Rust workspace, use Cargo's standard workspace conventions so `cargo build`, `cargo test`, `cargo fmt --check`, and `cargo clippy --all-targets --all-features -- -D warnings` work from the repository root.

## Agent skills

### Issue tracker

Issues and specs are tracked as local Markdown under `.scratch/`. See `docs/agents/issue-tracker.md`.

### Domain docs

This is a single-context repository. See `docs/agents/domain.md`.
