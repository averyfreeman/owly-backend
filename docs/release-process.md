# Owly Backend Release Process

This runbook describes the release flow implemented by `.github/workflows/release.yml`.

## Supported Targets & Release Assets

Every release publishes checksummed archives for all three supported host targets plus the canonical OpenAPI contract:
- `owly-x86_64-unknown-linux-gnu.tar.gz`
- `owly-aarch64-unknown-linux-gnu.tar.gz`
- `owly-aarch64-apple-darwin.tar.gz`
- `openapi.json`
- `SHA256SUMS`

Each archive contains `owly`, `owlyd`, and `owly-cli` at archive root, matching `owly-desktop/scripts/prepare-backend-sidecar.sh`.

## Automated Push-to-`main` Release Procedure

1. Bump the version `X.Y.Z` consistently in `Cargo.toml`, `crates/*/Cargo.toml`, and regenerate `docs/openapi.json` (`cargo run --quiet --bin owly -- openapi > docs/openapi.json`).
2. Push to `main`.
3. `.github/workflows/release.yml` automatically checks whether a published GitHub Release `vX.Y.Z` with all required assets already exists:
   - **If not published yet:** runs `cargo fmt --all -- --check` + `cargo test --workspace --locked`, builds all three target archives in parallel, verifies `owlyd openapi == docs/openapi.json`, updates any unpublished stale `vX.Y.Z` tag to `HEAD`, and publishes GitHub Release `vX.Y.Z`.
   - **If already published:** exits cleanly as a no-op so routine commits to `main` never overwrite existing release artifacts.
4. Pushing a `v*` tag or running `workflow_dispatch` (for `stable` or `beta` channels) is also supported at any time.
5. Verify published assets:
   ```bash
   gh release view vX.Y.Z -R averyfreeman/owly-backend --json assets -q '.assets[].name'
   ```
6. Update `owly-desktop/backend-version.txt` (if bumping version) and sync `owly-mobile` contracts from the released `openapi.json`.

## Recovery

If a release job fails partway through (e.g., runner capacity), re-run the failed workflow, push a fix commit to `main`, or dispatch `Release` manually with the same version; `publish` uses `gh release upload --clobber` when a release already exists.
