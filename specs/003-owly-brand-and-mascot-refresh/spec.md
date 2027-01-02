# Feature Specification: Owly Brand & Mascot Refresh

**Feature Branch**: `feat/owly-brand-and-mascot-refresh`  
**Created**: 2027-01-01  
**Status**: Approved  
**Tracking Issues**: `#23`, `#24`, `#25`, `#26`

## Summary

Align `owly-backend`'s Spec Kit constitution with the updated `AGENTS.md` engineering workflow and remove or replace all remaining legacy `gloamy` branding text and flat-green owl mascot assets with updated Owly-branded versions featuring the graduated-owl mascot.

## User Stories & Acceptance Criteria

### US1: Aligned Spec Kit Constitution (`#23`)
- **Given** `.specify/memory/constitution.md` references legacy repo names (`owly-fork-ui`, `owly-fork-desktop-ui`) and localized docs,
- **When** bumped to `v1.2.0`,
- **Then** it references `owly-web`, `owly-desktop`, and `owly-mobile`, enforces English-only documentation, and codifies the 6-step `AGENTS.md` task/worktree/release workflow.

### US2: Zero Legacy `gloamy` Text in Code, Tests & License (`#24`)
- **Given** `LICENSE`, `src/skills/triage/keywords.rs`, and `src/skills/triage/tests.rs` contain legacy `gloamy` references,
- **When** updated to `Owly` / `owly`,
- **Then** all Rust unit tests pass and zero case-insensitive `gloam` strings remain in `src/`, `tests/`, `docs/`, `README.md`, or `LICENSE`.

### US3: Updated Owly Mascot & Product Showcase Imagery (`#25`)
- **Given** `assets/{mascot,owly,owlytrans,desktop,mobile_shots}.png` contain the legacy flat-green/mossy owl mascot or `"GLOAMY"` UI branding,
- **When** replaced with updated graduated-owl and `"Owly"`-branded PNGs and `README.md` alt text is updated,
- **Then** every asset under `assets/` visually displays the new Owly mascot and `"Owly"` branding with zero `gloam` strings in file bytes or metadata.

### US4: Verified `v0.6.2` Release & OpenAPI Sync (`#26`)
- **Given** all code, license, doc, and asset updates pass `cargo fmt --all -- --check && cargo test --lib --quiet && cargo test --test dockerignore_test`,
- **When** workspace crate versions are bumped to `0.6.2` and `docs/openapi.json` is regenerated,
- **Then** `main` is fast-forward merged, tagged `v0.6.2`, pushed to `origin`, and issues `#23`–`#26` are closed.

## Non-Goals
- No runtime API behavior or endpoint contract breaks (only patch version increment in OpenAPI info metadata).
- No changes to third-party dependencies or supported host target triples.
