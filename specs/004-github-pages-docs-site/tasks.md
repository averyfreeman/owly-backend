# GitHub Pages Documentation Site Implementation Plan (`owly-backend`)

> **For agentic workers:** Use `task-runner:run-tasks` to implement this plan task-by-task.

**Goal:** Clean up pre-docstring technical debt and update SemVer-compatible crates, add public-surface Rustdoc, author Unix man pages and deterministic CLI demos, build an Astro Starlight docs site, and publish to GitHub Pages as `v0.7.0`.
**Spec:** `specs/004-github-pages-docs-site/spec.md`

## Global Constraints
- Execute inside `.worktrees/feat-github-pages-docs-site` on branch `feat/github-pages-docs-site`.
- Complete technical debt cleanup and `cargo update` strictly BEFORE adding Rustdoc or building `site/`.
- Keep `site/dist/`, `site/.astro/`, and `site/node_modules/` gitignored.

## Review Focus
- Zero broken intra-doc links in `cargo doc --no-deps --workspace`.
- Zero `mandoc -Tlint -Wstyle` errors/warnings across `man/man1/*.1`.
- Offline `.cast` recordings contain zero secrets, real home paths, or live API calls.

---

### Task 1: Add architecture blueprint and Spec 004 artifacts (#27)

**Blocked by:** None (can start immediately)

**Files:**
- Create: `docs/blueprints/README.md`
- Create: `specs/004-github-pages-docs-site/spec.md`
- Create: `specs/004-github-pages-docs-site/plan.md`
- Create: `specs/004-github-pages-docs-site/tasks.md`

- [ ] **Step 1:** Write `docs/blueprints/README.md` and Spec 004 files.
- [ ] **Step 2:** Commit atomically referencing `#27`.

---

### Task 2: Clean up legacy fork links, obsolete docs/i18n, dead code, and run cargo update (#28)

**Blocked by:** Task 1

**Files:**
- Delete: `docs/i18n/README.md`
- Modify: `docs/{troubleshooting,SUMMARY,docs-inventory,operations-runbook,feature-overview,docker-deployment}.md`, `docs/{operations,structure}/README.md`
- Modify: Verified dead-code/unused-import sites in `src/`
- Modify: `Cargo.lock`

- [ ] **Step 1:** Remove `docs/i18n/README.md` and replace all `owly-fork-*` links in `docs/` with canonical `averyfreeman/owly-{web,desktop}` URLs.
- [ ] **Step 2:** Prune verified dead imports/code in `src/` and run non-breaking `cargo update`.
- [ ] **Step 3:** Run `cargo fmt --all -- --check && cargo test --lib --quiet` and commit referencing `#28`.

---

### Task 3: Add public-surface Rustdoc across crates, core traits, and gateway (#29)

**Blocked by:** Task 2

**Files:**
- Modify: `crates/owly-protocol/src/lib.rs`, `crates/owlyd/src/main.rs`, `crates/owly-cli/src/main.rs`
- Modify: `src/lib.rs`, `src/*/traits.rs`, `src/gateway/{mod,openapi}.rs`

- [ ] **Step 1:** Add concise, truthful `//!` and `///` Rustdoc comments preserving existing prose.
- [ ] **Step 2:** Run `cargo fmt --all -- --check && RUSTDOCFLAGS="-D broken_intra_doc_links" cargo doc --no-deps --workspace && cargo test --lib --quiet`.
- [ ] **Step 3:** Commit atomically referencing `#29`.

---

### Task 4: Author mdoc(7) man pages and deterministic asciinema CLI demos (#30)

**Blocked by:** Task 3

**Files:**
- Create: `man/man1/owly.1`, `man/man1/owlyd.1`, `man/man1/owly-cli.1`
- Create: `site/public/demos/{owly-help,owly-openapi,owlyd-help,owly-cli-help}.{cast,png}`

- [ ] **Step 1:** Author portable `mdoc(7)` man pages verified against compiled `--help` output and validate with `mandoc -Tlint -Wstyle`.
- [ ] **Step 2:** Record offline `--cols 72 --rows 14` `.cast` demos and render PNG posters via `agg`; verify zero secrets/personal paths.
- [ ] **Step 3:** Commit atomically referencing `#30`.

---

### Task 5: Build Astro Starlight docs site with unified Command Reference and OpenAPI generator (#31)

**Blocked by:** Task 4

**Files:**
- Create: `scripts/gen_docs_reference.py`
- Create: `site/package.json`, `site/astro.config.mjs`, `site/tsconfig.json`, `site/src/**`, `site/public/**`
- Modify: `.gitignore`

- [ ] **Step 1:** Write `scripts/gen_docs_reference.py` and scaffold Astro Starlight `site/` with `CommandDemo.astro` and Owly mascot branding.
- [ ] **Step 2:** Run `python3 scripts/gen_docs_reference.py && pnpm --dir site install && pnpm --dir site build`.
- [ ] **Step 3:** Commit atomically referencing `#31`.

---

### Task 6: Add GitHub Pages workflow and bump owly-backend to v0.7.0 (#32)

**Blocked by:** Task 5

**Files:**
- Create: `.github/workflows/pages.yml`
- Modify: `Cargo.toml`, `crates/*/Cargo.toml`, `Cargo.lock`, `docs/openapi.json`

- [ ] **Step 1:** Add least-privilege `.github/workflows/pages.yml`.
- [ ] **Step 2:** Bump workspace crates to `0.7.0`, regenerate `docs/openapi.json`, re-run `scripts/gen_docs_reference.py`.
- [ ] **Step 3:** Run full verification (`cargo fmt --check`, `cargo test --lib --quiet`, `cargo doc --no-deps --workspace`, `mandoc -Tlint -Wstyle man/man1/*.1`, `pnpm --dir site build`) and commit referencing `#32`.

---

### Task 7: Merge v0.7.0, enable GitHub Pages, update repo metadata, and verify live site (#33)

**Blocked by:** Task 6

- [ ] **Step 1:** Fast-forward merge to `main`, remove worktree & branch, tag & push `v0.7.0`.
- [ ] **Step 2:** Enable GitHub Pages (`build_type: workflow`), update About description/Homepage/13 topics, verify HTTP `200` on `https://averyfreeman.github.io/owly-backend/`, close `#27`–`#33`, and run parent `sync_docs_rollout_status.py`.
