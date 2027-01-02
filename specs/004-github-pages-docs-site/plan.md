# Implementation Plan: GitHub Pages Documentation Site (`owly-backend`)

**Branch**: `feat/github-pages-docs-site` | **Date**: 2027-01-01 | **Spec**: [spec.md](spec.md) | **Blueprint**: [docs/blueprints/README.md](../../docs/blueprints/README.md)

## Constitution Check

| Principle | Status | Notes |
| :--- | :--- | :--- |
| I. Secure and Explicit Boundaries | PASS | Offline CLI demos use isolated temp fixture `HOME` with zero credentials; `pages.yml` uses least-privilege permissions (`contents: read`, `pages: write`, `id-token: write`). |
| II. Preserve Module and Trait Boundaries | PASS | Docstrings document existing traits and crates without altering runtime contracts. |
| III. Keep Changes Small and Reversible | PASS | Seven vertical slices executed sequentially via `task_queue.py` with atomic conventional commits. |
| IV. Maintain Reproducible Quality Gates | PASS | Verified with `cargo fmt --check`, `cargo test --lib --quiet`, `cargo doc --no-deps --workspace`, `mandoc -Tlint -Wstyle`, and `pnpm --dir site build`. |
| V. Support Only Defined Host Targets | PASS | Host target matrix unchanged. |

## Sequence

1. **Task 1 (`#27`):** Blueprint + Spec 004 artifacts.
2. **Task 2 (`#28`):** Clean stale `owly-fork-*` docs, delete obsolete `docs/i18n/`, prune verified dead imports/code, run `cargo update`, verify tests green.
3. **Task 3 (`#29`):** Add Rustdoc on `crates/*`, `src/lib.rs`, `src/*/traits.rs`, `src/gateway/{mod,openapi}.rs`; verify `cargo doc` with `-D broken_intra_doc_links`.
4. **Task 4 (`#30`):** Author `man/man1/{owly,owlyd,owly-cli}.1` (`mandoc -Tlint -Wstyle`) and record deterministic `site/public/demos/*.{cast,png}` via `asciinema` + `agg`.
5. **Task 5 (`#31`):** Add `scripts/gen_docs_reference.py` and Astro Starlight `site/` (with `CommandDemo.astro` unified Command Reference); verify `pnpm --dir site build`.
6. **Task 6 (`#32`):** Add `.github/workflows/pages.yml`, bump workspace + `docs/openapi.json` to `0.7.0`, run full verification.
7. **Task 7 (`#33`):** Fast-forward merge to `main`, remove worktree, tag & push `v0.7.0`, enable GitHub Pages, tidy About/Homepage/Topics, verify HTTP `200`, close `#27`–`#33`.
