# Feature Specification: GitHub Pages Documentation Site & Pre-Docstring Maintenance

**Feature Branch**: `feat/github-pages-docs-site`  
**Created**: 2027-01-01  
**Status**: Approved  
**Tracking Issues**: `#27`, `#28`, `#29`, `#30`, `#31`, `#32`, `#33`

## Summary

Clean up pre-docstring technical debt and update SemVer-compatible Rust dependencies, add idiomatic Rustdoc across prioritized public surfaces, author Unix `mdoc(7)` man pages and deterministic offline `asciinema` CLI demos, build an Astro Starlight documentation site (`site/`), and publish it to `https://averyfreeman.github.io/owly-backend/` via GitHub Pages as release `v0.7.0`.

## User Stories & Acceptance Criteria

### US1: Architecture Blueprint & Spec (`#27`)
- `docs/blueprints/README.md` maps core workspace crates, traits, dependency seams, tech-debt inventory, and top-5 documentation priorities.
- `specs/004-github-pages-docs-site/{spec.md,plan.md,tasks.md}` capture requirements and executable task slices.

### US2: Pre-Docstring Technical Debt Removal & Dependency Maintenance (`#28`)
- All stale `owly-fork-ui` / `owly-fork-desktop-ui` links in `docs/` are replaced with canonical `averyfreeman/owly-web` and `averyfreeman/owly-desktop` URLs.
- Obsolete `docs/i18n/README.md` is removed per English-only documentation policy.
- Verified unused imports/dead items are pruned without breaking backward-compatible user migration paths (`enc:` → `enc2:`).
- Non-breaking `cargo update` completes with `cargo fmt --all -- --check && cargo test --lib --quiet` passing.

### US3: Public-Surface Rustdoc (`#29`)
- Crate/module (`//!`) and public item (`///`) Rustdoc covers `crates/owly-protocol`, `crates/owlyd`, `crates/owly-cli`, `src/lib.rs`, all 10 `src/*/traits.rs`, and `src/gateway/{mod,openapi}.rs`.
- `RUSTDOCFLAGS="-D broken_intra_doc_links" cargo doc --no-deps --workspace` succeeds with zero broken links.

### US4: Unix Man Pages & Deterministic CLI Demos (`#30`)
- `man/man1/owly.1`, `man/man1/owlyd.1`, and `man/man1/owly-cli.1` pass `mandoc -Tlint -Wstyle` cleanly.
- Deterministic offline `.cast` recordings (`--cols 72 --rows 14`) and `agg` PNG posters live under `site/public/demos/` with zero secrets or live network calls.

### US5: Astro Starlight Documentation Site (`#31`)
- `scripts/gen_docs_reference.py` generates OpenAPI, trait, and crate reference Markdown dynamically into `site/src/content/docs/reference/`.
- `site/` builds cleanly via `pnpm --dir site build` with `base: '/owly-backend'`, graduated-owl mascot branding, cross-ecosystem links, and a unified Command Reference page pairing `CommandDemo.astro` players (left) beside command/flag documentation (right).

### US6: GitHub Pages Workflow & `v0.7.0` Release (`#32`, `#33`)
- `.github/workflows/pages.yml` builds and deploys `site/dist` via least-privilege GitHub Pages actions.
- Workspace crates, `Cargo.lock`, and `docs/openapi.json` bump to `0.7.0`.
- `main` is fast-forward merged, tagged `v0.7.0`, pushed, GitHub Pages is enabled (`workflow`), GitHub About/Homepage/13 topics are tidied, `https://averyfreeman.github.io/owly-backend/` returns HTTP `200`, and issues `#27`–`#33` are closed.
