# Workflow Directory

GitHub Actions loads runnable workflows from `.github/workflows/*.yml`.

## Active Workflows

- `.github/workflows/ci.yml` (`CI`)
  - Runs on pushes and pull requests to `main`.
  - Checks `cargo fmt --all -- --check`, `cargo test --workspace --locked`, OpenAPI parity (`owlyd openapi` vs `docs/openapi.json`), and release builds for all three supported targets (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin`).
- `.github/workflows/release.yml` (`Release`)
  - Runs automatically on pushes to `main` (whenever `v<Cargo.toml version>` has not yet been published as a complete GitHub Release), on `v*` tag pushes, and on manual `workflow_dispatch`.
  - Validates version consistency across `Cargo.toml`, `crates/*/Cargo.toml`, and `docs/openapi.json`, runs workspace formatting/tests, builds `owly`, `owlyd`, and `owly-cli` for all three supported targets, verifies OpenAPI parity, packages `owly-<target>.tar.gz` + `openapi.json` + `SHA256SUMS`, and publishes the GitHub Release consumed by `owly-desktop` and `owly-mobile`.

See [`docs/ci-map.md`](../../docs/ci-map.md) and [`docs/release-process.md`](../../docs/release-process.md) for operational details.
