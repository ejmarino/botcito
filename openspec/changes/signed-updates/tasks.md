# Tasks

Approved by the owner on 2026-12-22 (design "Decisions on the open questions"): recovery key, minisign, no required reviewer, signing key without a password in one secret, only `v*` tags, first signed release v0.2.0. All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never create the real keys, never put a private key in the repository (tests make throwaway keys in temporary folders), never push, tag, create releases or touch GitHub secrets, environments or rules. Never install over `%LOCALAPPDATA%\Programs\Botcito` or use the real `%APPDATA%\botcito` or `%LOCALAPPDATA%\botcito`. Do not change `.github/workflows/build.yml`: the new workflow goes to `docs/release/build.yml` for the owner to paste.

## 1. Keys and crates

- [ ] 1.1 Add `minisign-verify = "=0.3.2"` to the program and `minisign = "=0.11.x"` (exact patch at the time) to xtask; record the release `botcito.exe` size before and after. Verify: `cargo build --release` succeeds and the growth is written in design "Notes from the implementation".
- [ ] 1.2 `keys/update-keys.pub` with only comments explaining the format (no keys yet), and `build.rs` embedding its valid lines: release builds fail with a message naming the file when there is none (unless `BOTCITO_ALLOW_NO_KEYS=1`) and always when a key is marked `test`, debug builds warn (design D5). Verify: unit tests of the parser for: no keys, a malformed line, a `test` key, two good keys; a release build with the empty file fails with that message, and compiles with `BOTCITO_ALLOW_NO_KEYS=1`.
- [ ] 1.3 A test that fails if any file in the repository looks like a minisign secret key (design D7). Verify: it passes, and fails on a throwaway secret key copied into a temp file under the test's control inside the tree, removed afterwards.

## 2. xtask

- [ ] 2.1 `cargo xtask keygen --role <signing|recovery> --out <file>`: refuses paths inside the working tree and existing files; signing key without a password, recovery key with a password asked twice; writes the minisign secret key, prints the public line and key id (design D7). Verify: unit tests for the path checks; runs into a temporary folder (the recovery password from a test-only environment variable) produce keys that `sign` and `verify` accept.
- [ ] 2.2 `cargo xtask sign <details> --installer <file>` (key from `UPDATE_SIGNING_KEY`, or `--key <file outside the tree>` with a password when it has one): recompute size and SHA-256, validate details and channel/tag, sign with trusted comment `botcito-update.json <version> <channel>`, append a block to an existing `.sig` (at most 4), then verify with `keys/update-keys.pub` (or `--keys`) and fail if no key accepts. Verify: unit tests with throwaway keys: good, installer changed, main with tag other than `alpha`, release with tag `alpha`, key not in the list, wrong recovery password, fifth block refused, two keys appended both verify.
- [ ] 2.3 `cargo xtask verify <details> [--installer] [--keys]`. Verify: unit tests for good, one byte changed in the JSON, changed installer, unknown key; and the `minisign` CLI, if installed, accepts a single-block `.sig` (otherwise note it as not checked).
- [ ] 2.4 `fake-release --sign-test-key <dir>`: create or reuse a throwaway key in `<dir>`, sign, print the `BOTCITO_UPDATE_TEST_KEY` value; `--unsigned` and `--bad-signature` to make failing releases for screenshots. Verify: the folder has the three files and `verify` with the test key accepts it.

## 3. Verification in Botcito

- [ ] 3.1 `src/updates/signature.rs`: trusted keys (embedded list, plus `BOTCITO_UPDATE_TEST_KEY` in debug builds only), parse 1–4 signature blocks (≤4 KB), accept if any verifies with a trusted key; errors `Unsigned`, `Malformed`, `UnknownKey`, `Invalid` with the key id (design D2, D3). Verify: unit tests with throwaway keys for each error, two blocks with one unknown key, and that a release build has no test-key code (`cfg(debug_assertions)`).
- [ ] 3.2 `source.rs`: fetch `.sig` next to every details file (same URL and redirect rules), verify before `parse_details`, then the place match (main ⇒ `main`/`alpha`; release ⇒ `release`, not `alpha`, no pre-release) (design D3 steps 1–3). Verify: unit tests with the folder source and the local test server: signed good, no `.sig` (404), changed byte, main details at the release address, release details at the main address, old signed release replayed (→ up to date), redirect rules still applied to the `.sig`.
- [ ] 3.3 `check.rs`: per-place results, so one failing place is reported and the other still offered; `Ahead` only for a verified release; new outcomes for the signature problems (design D3, spec "Mixed results"). Verify: unit tests added to the D4 table of `updates` for: unsigned release + signed newer main, bad release + following releases, bad main + good newer release, `Ahead` with a bad signature (no button).
- [ ] 3.4 Hash right before running from a handle opened without write or delete sharing, kept until the installer has started; on mismatch delete and report; on any failure delete the version's `.part`/`.exe` (design D3 step 6). Verify: a unit test that another open for writing fails while the handle is held; a test with `fake-installer` that the installer starts while the handle is open (if it does not, implement the copy-to-fresh-folder fallback and test that instead); a test that a file changed between download and install is deleted and not run.
- [ ] 3.5 `updates.log` in `%LOCALAPPDATA%\botcito\updates` (overridable folder in tests): one line per event with time, place, key id, reason, expected/found; rotation at 256 KB to `updates.log.old`; the updater's `eprintln!` messages also go there (design D4). Verify: unit tests for the line format and the rotation, in a temporary folder.

## 4. Options and texts

- [ ] 4.1 Messages of design D4 in `locales/en.json` and `locales/es.json`, shown in the Updates section with "Show the log" for `updates.log`; the tray never offers a version that failed. Verify: the i18n key test passes; screenshots in English and Spanish against fake releases (`--unsigned`, `--bad-signature`, mixed: unsigned release with signed main) saved in `docs/screenshots/updates/`.

## 5. Workflow and documents

- [ ] 5.1 `docs/release/build.yml`: the complete new workflow for the owner to paste (design D6): only `v*` tags; job `build` with `contents: read` and no secrets, uploading `publish/`; job `publish` with `needs: build`, `environment: update-signing`, `contents: write`, the secrets only in the sign step, signing before deleting and recreating `alpha` or creating the tag release. Verify: `actionlint` (Docker image `rhysd/actionlint`) on that file reports nothing; the PowerShell of the publish job runs locally in pwsh with a stub `gh` and a throwaway key, and prints the expected commands and a `.sig` that `verify` accepts.
- [ ] 5.2 `docs/release/signing.md` for the owner: keygen of the signing and recovery keys, offline backup, creating the environment, its two secrets and the `v*` tag ruleset, pasting the workflow, the rollout order (design D9), planned rotation, leaked key, lost key, signing by hand with the recovery key, and what it protects against and what not (design D5, D6). Verify: every command in it was run against throwaway keys and a fake release, except the GitHub settings.
- [ ] 5.3 README: updates are signed, how to check a download by hand (`cargo xtask verify` or `minisign -V`), the note on SmartScreen and Authenticode (proposal "Non-goals"), and that 0.1.1 updates once without checking. Verify: read through; links work.

## 6. Final check

- [ ] 6.1 `cargo xtask test` and `openspec validate signed-updates --strict` pass. A full update from a signed fake release with a debug build (`BOTCITO_UPDATE_SOURCE`, `BOTCITO_UPDATE_TEST_KEY`) using `fake-installer`: found, verified, downloaded, started. The same with `--bad-signature` and `--unsigned`: nothing offered, message shown, log written, no file left.

## Manual checks (the owner)

1. Create the two keys with `cargo xtask keygen` on your PC (outside the repository), back them up as `docs/release/signing.md` says, and commit their public lines to `keys/update-keys.pub` on this branch.
2. Create the environment `update-signing` with its two secrets and the tag ruleset for `v*`.
3. Merge into main; then paste `docs/release/build.yml` into `.github/workflows/build.yml` with GitHub's web editor. Check that the `alpha` prerelease now has `botcito-update.json.sig` and that `cargo xtask verify` accepts it.
4. Tag `v0.2.0` and push the tag: the release has its `.sig`. A Botcito 0.1.1 offers 0.2.0 and installs it as before (unchecked, as expected). The installed 0.2.0 then says "You're up to date".
5. Make a signed fake release, change one byte of its JSON and point a debug build at it: "could not be verified", nothing installed, a line in `updates.log`.
