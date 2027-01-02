# Owly Brand & Mascot Refresh Implementation Plan

> **For agentic workers:** Use `task-runner:run-tasks` to implement this plan task-by-task.

**Goal:** Align `owly-backend`'s Spec Kit constitution with `AGENTS.md`, remove/replace all legacy `gloamy` text and flat-green owl assets with new Owly mascot imagery, and release `v0.6.2`.
**Spec:** `specs/003-owly-brand-and-mascot-refresh/spec.md`

## Global Constraints
- Execute inside `.worktrees/feat-owly-brand-and-mascot-refresh` on branch `feat/owly-brand-and-mascot-refresh`.
- Keep commits atomic and conventional, one per task.
- Pass `cargo fmt --all -- --check && cargo test --lib --quiet` before completion.

## Review Focus
- Zero case-insensitive `gloam` matches anywhere in tracked code, docs, license, or binary asset metadata (outside `specs/`).
- Every replaced PNG under `assets/` visually inspected for accurate `"Owly"` branding and graduated-owl mascot.

---

### Task 1: Align constitution v1.2.0 and add Spec 003 artifacts (#23)

**Blocked by:** None (can start immediately)

**Files:**
- Modify: `.specify/memory/constitution.md`
- Create: `specs/003-owly-brand-and-mascot-refresh/spec.md`
- Create: `specs/003-owly-brand-and-mascot-refresh/plan.md`
- Create: `specs/003-owly-brand-and-mascot-refresh/tasks.md`

**Interfaces:**
- Consumes: `AGENTS.md`
- Produces: Constitution `v1.2.0` and executable task list for `task_queue.py`

- [ ] **Step 1:** Update `.specify/memory/constitution.md` to `v1.2.0` resolving stale repo names and workflow rules.
- [ ] **Step 2:** Write `spec.md`, `plan.md`, and `tasks.md` under `specs/003-owly-brand-and-mascot-refresh/`.
- [ ] **Step 3:** Verify constitution version and absence of `owly-fork-` strings.
- [ ] **Step 4:** Commit atomically referencing `#23`.

---

### Task 2: Replace legacy gloamy text in LICENSE, triage keywords, and tests (#24)

**Blocked by:** Task 1

**Files:**
- Modify: `LICENSE`
- Modify: `src/skills/triage/keywords.rs`
- Modify: `src/skills/triage/tests.rs`

**Interfaces:**
- Consumes: `BucketId::EngineeringAnalytics` keyword table
- Produces: Clean `owly`-only branding in code, tests, and `LICENSE`

- [ ] **Step 1:** Confirm existing `gloam` matches in `LICENSE`, `keywords.rs`, and `tests.rs`.
- [ ] **Step 2:** Update `LICENSE` copyright holder, remove `"gloamy"` from `keywords.rs`, update `$HOME/build/gloamy` to `$HOME/build/owly` in `tests.rs`.
- [ ] **Step 3:** Run `cargo test --lib skills::triage --quiet` and `cargo fmt --all -- --check`.
- [ ] **Step 4:** Commit atomically referencing `#24`.

---

### Task 3: Replace flat-green owl and Gloamy assets with new Owly mascot imagery (#25)

**Blocked by:** Task 2

**Files:**
- Modify: `README.md`
- Modify: `assets/mascot.png`
- Modify: `assets/owly.png`
- Modify: `assets/owlytrans.png`
- Modify: `assets/desktop.png`
- Modify: `assets/mobile_shots.png`

**Interfaces:**
- Consumes: Verified new graduated-owl PNGs and regenerated Owly showcase imagery
- Produces: Consistent Owly visual identity across `README.md` and `assets/`

- [ ] **Step 1:** Replace all 5 PNGs in `assets/` and update `README.md` alt text.
- [ ] **Step 2:** Visually verify all replaced assets and confirm zero `gloam` matches across tracked files outside `specs/`.
- [ ] **Step 3:** Run `cargo test --test dockerignore_test`.
- [ ] **Step 4:** Commit atomically referencing `#25`.

---

### Task 4: Bump owly-backend to v0.6.2, regenerate OpenAPI spec, and verify (#26)

**Blocked by:** Task 3

**Files:**
- Modify: `Cargo.toml`
- Modify: `crates/owly-cli/Cargo.toml`
- Modify: `crates/owly-protocol/Cargo.toml`
- Modify: `crates/owlyd/Cargo.toml`
- Modify: `Cargo.lock`
- Modify: `docs/openapi.json`

**Interfaces:**
- Consumes: Updated workspace source and assets
- Produces: `v0.6.2` release commit and `docs/openapi.json` (`0.6.2`) for `owly-web` and `owly-desktop`

- [ ] **Step 1:** Bump workspace and crate versions from `0.6.1` to `0.6.2`.
- [ ] **Step 2:** Regenerate `docs/openapi.json` via `cargo run --quiet -- openapi > docs/openapi.json`.
- [ ] **Step 3:** Run `cargo fmt --all -- --check && cargo test --lib --quiet && cargo test --test dockerignore_test`.
- [ ] **Step 4:** Commit atomically referencing `#26`.
