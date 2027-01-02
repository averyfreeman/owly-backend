# Implementation Plan: Owly Brand & Mascot Refresh

**Branch**: `feat/owly-brand-and-mascot-refresh` | **Date**: 2027-01-01 | **Spec**: [spec.md](spec.md)

## Constitution Check

| Principle | Status | Notes |
| :--- | :--- | :--- |
| I. Secure and Explicit Boundaries | PASS | No permission, network, or secret boundary changes. |
| II. Preserve Module and Trait Boundaries | PASS | Touches only `triage/keywords.rs`, `triage/tests.rs`, `LICENSE`, `README.md`, `assets/`, and version metadata. |
| III. Keep Changes Small and Reversible | PASS | Four atomic vertical-slice tasks in an isolated worktree. |
| IV. Maintain Reproducible Quality Gates | PASS | Verified with `cargo fmt --all -- --check`, `cargo test --lib --quiet`, and `cargo test --test dockerignore_test`. |
| V. Support Only Defined Host Targets | PASS | Host target matrix unchanged. |

## Technical Strategy

1. **Constitution & Spec Kit Governance (`Task 1`, `#23`):** Bump `.specify/memory/constitution.md` to `v1.2.0` and commit `specs/003-owly-brand-and-mascot-refresh/{spec.md,plan.md,tasks.md}`.
2. **Code, Test & License Cleanup (`Task 2`, `#24`):** Update `LICENSE`, remove `"gloamy"` from `src/skills/triage/keywords.rs`, update `$HOME/build/gloamy` to `$HOME/build/owly` in `src/skills/triage/tests.rs`, and verify triage tests.
3. **Visual Asset Refresh (`Task 3`, `#25`):** Replace `assets/mascot.png`, `assets/owly.png`, `assets/owlytrans.png`, `assets/desktop.png`, and `assets/mobile_shots.png` with verified new graduated-owl / `"Owly"` PNGs; update `README.md` alt text; verify zero `gloam` matches across tracked files.
4. **Release Bump & OpenAPI Regeneration (`Task 4`, `#26`):** Bump workspace crates (`Cargo.toml`, `crates/owly-{cli,protocol}/Cargo.toml`, `crates/owlyd/Cargo.toml`) to `0.6.2`, refresh `Cargo.lock` and `docs/openapi.json` (`cargo run --quiet -- openapi > docs/openapi.json`), run full Rust verification gates, fast-forward merge to `main`, clean up worktree, tag `v0.6.2`, push, and close `#23`–`#26`.
