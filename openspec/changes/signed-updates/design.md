# Design

## Context

See proposal.md for the motivation. What matters here, from the code of the `updates` change on main:

- `src/updates/source.rs`: `Source::details` reads `botcito-update.json` (at most 16 KB) from `https://github.com/ejmarino/botcito/releases/latest/download/` or `…/download/alpha/`, and `parse_details` checks its fields (schema 1, safe tag and name, 64-hex SHA-256, size up to 200 MB). The JSON is parsed with serde without `deny_unknown_fields`, so new fields would be ignored by 0.1.1.
- `src/updates/check.rs`: `decide` picks the newest found version and returns `Offer`, `Ahead` (a main build newer than the latest release: the "Install anyway" button), `UpToDate`, `NothingPublished` or `Failed`. Equal or older versions are never offered.
- `src/updates/download.rs`: download to `<name>.part`, SHA-256 while reading, size and hash compared, renamed to `botcito-setup-<version>.exe`; `verified` reads the whole file again. `src/updates/mod.rs::run_installer` calls `verified` and then `install::start`, which spawns the installer with `std::process::Command`. A verified download can be kept for later (`Download::Ready`, in memory only).
- Release builds are `windows_subsystem = "windows"`: the `eprintln!` messages of the updater go nowhere.
- The workflow has one job with `contents: write` and `github.token`; it publishes on a push to main and on tags `v[0-9]+.[0-9]+.[0-9]+*` and `[0-9]+.[0-9]+.[0-9]+*`. Releases `v0.1.1` and `alpha` exist (both at commit 49b652b, both with the updater, both unsigned).
- The owner's Git credential for github.com lacks the `workflow` scope: no commit that changes a file under `.github/workflows/` can be pushed with it, on any branch. The owner edits the workflow in GitHub's web editor.
- `sha2` 0.11.3 is already used by the program and xtask.

## Goals / Non-Goals

**Goals:** an installer runs only if a details file signed by a key compiled into the program says so; the private key never touches the repository or the build job; key loss and key leak have a written plan; the workflow change is one file the owner can paste; old versions keep updating.

**Non-Goals:** the ones in the proposal (Authenticode, compromised workflow/PC/build/GitHub, freeze attacks, re-signing old releases, post-quantum keys). Also: signing the plugins or assistants, and any telemetry to learn how many installs have moved to a new key.

## Decisions

### D1. Sign the details file, not the installer

What Botcito runs is decided by `botcito-update.json`: it names the installer, its size and its SHA-256, and the version and channel. Signing those bytes ties the signature to exactly one installer, because SHA-256 is collision and second-preimage resistant: nobody can make a different file with the same hash. So:

- **Signing the installer as well** (a second `.sig` for the `.exe`) adds no protection, costs one more download, and leaves the version and channel unsigned unless the JSON is signed anyway.
- **Per-file hashes** (of the files inside the installer) add nothing: Botcito never runs anything from the installer except the installer itself, which the signed hash already covers; Inno Setup checks its own compressed data.
- **CRCs** detect accidents, not attacks: anyone can make a file with any CRC. SHA-256 already detects both.
- The signature covers the bytes as received, before parsing, so there is no question of how two programs serialize the same JSON: what was signed is what is parsed. The JSON format does not change (schema 1), so 0.1.1 keeps reading it.

### D2. Format and crates: minisign

| | Format | In the program | Adds to a release exe (measured, minimal program, `--release`) | Notes |
|---|---|---|---|---|
| **minisign** (chosen) | standard minisign: key id, Ed25519 over BLAKE2b-512 of the file, signed trusted comment | `minisign-verify` 0.3.2, no dependencies | about +84 KB (139,264 → 223,744 bytes) | `minisign` 0.11 in xtask creates keys (scrypt-protected) and signs; anyone can verify by hand with the `minisign` CLI; Tauri's updater uses the same crates |
| ed25519-dalek | our own (key id + 64-byte signature) | `ed25519-dalek` 3.0.0 (curve25519-dalek 5.1, shares our sha2 0.11.3) | about +68 KB (139,264 → 207,872) | more audited curve code; we would design and document the file format and the key file ourselves |

Both are about 0.3% of the 24 MB `botcito.exe`. **Decision: minisign**: a format others already use and can check with a common tool, key ids built in (needed for rotation, D5), optionally password-protected secret keys without our own crypto code, and the trusted comment. Ed25519 as the owner decided (minisign's "ED" algorithm is Ed25519 over a BLAKE2b-512 prehash; it does not use SLH-DSA unless asked). The trusted comment carries `botcito-update.json <version> <channel>` for people who verify by hand; Botcito ignores it beyond the library's own check.

**Signature file.** `botcito-update.json.sig` holds one or more minisign signature blocks (4 lines each), at most 4 blocks and 4 KB. Botcito accepts the file if any block is a valid signature by a trusted key (D5 needs two during a rotation). With a single block it is a plain minisign file: `minisign -Vm botcito-update.json -x botcito-update.json.sig -P <key>` works. Blocks that are malformed are an error for the whole file.

### D3. Order of the checks in Botcito

For each place (latest release; main build when following main):

1. Fetch `botcito-update.json` (≤16 KB) and `botcito-update.json.sig` (≤4 KB) from the same release path, with the same URL and redirect rules as today (D7 of `updates`). A 404 for the JSON is still "nothing published". A 404 for the `.sig` with a JSON present is `Unsigned`.
2. **Verify** the signature over the exact bytes with the embedded keys. Failure: `BadSignature` (malformed, unknown key id, not valid). Only then parse with `parse_details`.
3. **Match the place**: main build ⇒ channel `main` and tag `alpha`; latest release ⇒ channel `release`, tag not `alpha`, no pre-release part. Failure: `Mismatch` (shown the same way as a bad signature: "could not be verified"), so a signed main build can't be served as a release, nor an old main build replayed at the release address.
4. **Version**: `decide` as today. Newer ⇒ offered. Older and following releases from a main build ⇒ `Ahead` ("Install anyway"), which can only exist for a details file that passed 2 and 3. A replayed older signed release is just "up to date".
5. **Download**: size and SHA-256 against the verified details, as today.
6. **Right before running**: open the file with `share_mode(FILE_SHARE_READ)` (no write, no delete sharing), hash it from that handle, start the installer with the handle still open, close it after `spawn` returns. Windows lets the process loader open the file for reading and executing while our handle denies writes, so nobody can swap it between the hash and the start. If the share mode turns out to block `CreateProcess`, the fallback is to copy the verified bytes into a new file in a fresh folder with a random name and run that (task 3.4 checks which).

The verified `Details` lives only in memory (`Download::Ready`); `state.json` keeps only versions. After a restart a leftover installer is deleted as today, never run.

**On any failure:** nothing runs; the `.part` or the downloaded `.exe` of that version is deleted; Botcito keeps running; the Updates section shows the message; the tray does not offer that version; the detail is appended to `updates.log` (D4). There is no button to install a file that failed. In `decide`, a place that failed verification counts like a failed fetch for that place only: when following main, the other place is still offered if valid and newer (spec "Mixed results").

### D4. Messages and log

New problems in the Updates section (en / es):

- Bad signature or mismatch: "The signature of the published version couldn't be verified. Botcito won't install it." / "No se pudo verificar la firma de la versión publicada. Botcito no la va a instalar."
- Unsigned: "The published version isn't signed. Botcito won't install it." / "La versión publicada no está firmada. Botcito no la va a instalar."
- Changed before running: the existing "The downloaded file doesn't match the published one. Try again." / "El archivo descargado no coincide con el publicado. Probá de nuevo."
- When following main and only one place failed, a second line: "The latest release couldn't be verified." / "No se pudo verificar la última versión publicada." (or the main build).
- A short line under them: "Details in updates.log" with "Show the log" / "Ver el registro" (the existing button pattern, opening the file in Notepad).

`%LOCALAPPDATA%\botcito\updates\updates.log`: one line per event, `2026-12-22T14:03:11Z signature release https://github.com/…/latest/download/botcito-update.json.sig key=0x1A2B… reason=invalid` (also unsigned, mismatch with expected/found channel and tag, hash expected/found). When it passes 256 KB it is renamed `updates.log.old` (replacing the previous one). It also gets the existing `eprintln!` messages of the updater, which today are lost in release builds. Nothing in it is sent anywhere.

### D5. Keys: the list, rotation, loss and leak

`keys/update-keys.pub`, in the repository, one minisign public key per line, `#` comments:

```
# signing, since 2027-01-05 (GitHub environment update-signing)
RWQ...base64...
# recovery, since 2027-01-05 (offline only, never on GitHub)
RWQ...base64...
```

`build.rs` reads it, checks every non-comment line is a valid minisign public key (decoding it with the same crate), embeds the list, and fails release builds that have none (debug builds without keys only warn, so a fresh clone still builds and tests). A key whose comment line says `test` fails every release build, so a throwaway key can't ship by mistake. `BOTCITO_ALLOW_NO_KEYS=1` lets a release build compile without keys, for local trials such as measuring the exe before the owner has made the keys; such a build trusts nothing and installs no update. The workflow never sets it, and the repository holds no keys until the owner adds the real ones (D9). Debug builds also trust `BOTCITO_UPDATE_TEST_KEY` (one public key), used with `fake-release`; release builds compile without that code (`cfg(debug_assertions)`), like `BOTCITO_UPDATE_SOURCE`.

**Two keys from day one (decided by the owner).** The signing key (its private part in GitHub and in the owner's offline backup) and a recovery key (its private part only offline, used only in an emergency). This is what makes a lost or leaked signing key survivable without asking every user to reinstall.

**Planned rotation** (for example every few years, or when changing how the secret is kept):

1. `cargo xtask keygen` makes the new key; its public line is added to `keys/update-keys.pub`. A release N ships with both keys, signed with the old one.
2. The new key is added to the environment as a second secret; the workflow signs with both (two blocks in the `.sig`, D2). Every install, before or after N, can verify.
3. After a transition the owner chooses (no telemetry exists to tell how many installs moved; recommend at least two releases and three months), a release removes the old key from the list, the workflow stops using it and its secret is deleted. Installs that never updated during the whole transition can't verify the next release and need a manual reinstall; the release notes say so.

**Signing key leaked** (the secret was exposed or a malicious workflow ran): delete the secret; make a new signing key; publish at once a release that removes the leaked key and adds the new one, signed with the new key and with the recovery key, done by hand (below), and with the leaked key too, so installs that trust only that one can still move. Until an install updates, an attacker who has the key and can also serve files (D7) can make it install something; nothing can revoke a key inside an install that never updates. This is said plainly in `docs/release/signing.md`.

**Signing key lost** (secret deleted, no backup): with a recovery key in the program, sign one release by hand with it, adding a new signing key; installs move on without noticing. Without a recovery key, or if both are lost, no existing install can verify anything new: every user has to download and run the new installer by hand (the browser download shows SmartScreen, as today), and the release notes and README must say so.

**Signing by hand** (recovery only): `cargo xtask sign publish\botcito-update.json --installer <installer> --key <file outside the repo>` asks for the recovery key's password, adds its block to an existing `.sig` if there is one, and checks it; the owner uploads with `gh release upload <tag> botcito-update.json.sig --clobber`.

**Offline backup** (in `docs/release/signing.md`): `keygen --role signing` writes the signing key without a password (the owner's decision: one secret, nothing to type in the workflow); its text is the GitHub secret `UPDATE_SIGNING_KEY`. Because the file alone is enough to sign, its offline copies must themselves be protected: a password manager that stores files, or an encrypted drive (BitLocker To Go or a VeraCrypt volume), in two places away from the PC; then the owner deletes it from the PC's disk. `keygen --role recovery` writes the recovery key with a password (asked twice; it is used by hand, rarely): two offline copies, the password in a password manager, never next to the file.

### D6. The secret on GitHub

- **Environment `update-signing`**, created by the owner (Settings → Environments): deployment branches and tags "Selected", rules `main` (branch) and `v*` (tag). One secret, `UPDATE_SIGNING_KEY` (the text of the unprotected key file). No required reviewers (owner's decision; it can be turned on later without code changes).
- **A tag ruleset** (Settings → Rules) for `refs/tags/v*`: only the owner (repository admin) can create, update or delete them. Without it, any write access could push a `v*` tag that points to a commit with a changed workflow, and that tag would be allowed into the environment.
- **Two jobs.** `build`: `permissions: contents: read`, no secrets; checks, installer, `cargo xtask update-info`, uploads `publish/` (installer and details) as an artifact. `publish`: `needs: build`, only on a push to main or a `v*` tag, `environment: update-signing`, `permissions: contents: write`; checks out the same commit, downloads the artifact, runs `cargo xtask sign` with the two secrets in its environment (only that step), and creates the release with `gh` as today. The secrets are never in the job that compiles the dependencies and runs the tests.
- **Tags:** the trigger becomes only `v[0-9]+.[0-9]+.[0-9]+*`; bare `1.2.3` tags no longer publish (the environment would refuse them anyway). Both releases so far used `v`.

**What it protects against:** a leaked `github.token` or a token that can upload assets (it can't sign); a malicious step in the build job, for example a compromised dependency's build script (no secret there; but see below); pull requests from forks and branches (never reach the environment); someone who intercepts the traffic, even with a trusted root certificate; an attacker who can change files on GitHub's download host.

**What it does not protect against:** anyone who can change the workflow on main or push a `v*` tag (the owner's account and session, a collaborator, a token with `workflow` scope) can make the workflow print or use the secret; a compromised owner PC (the backup, the password manager, the browser session); a compromised build: the publish job signs whatever the build job made, so a malicious dependency that alters the installer during the build gets signed too; GitHub itself (Actions runners and secret storage). The owner's current Git credential, without `workflow` scope, can't change the workflow, which helps against a stolen copy of it.

### D7. Tooling

- `cargo xtask keygen --role <signing|recovery> --out <file>`: refuses a path inside the repository's working tree (resolved with `git rev-parse --show-toplevel` and canonical paths) and an existing file; for `recovery` asks the password twice, for `signing` writes the key without one; writes the minisign secret key file; prints the public key line, the key id and the lines to paste into `keys/update-keys.pub`. Never prints the private key.
- `cargo xtask sign <details.json> --installer <file>`: key from `UPDATE_SIGNING_KEY` (no password), or `--key <file outside the repo>` (with a password prompt when the key has one); recomputes size and SHA-256 of the installer, validates the details with the same rules as the program (channel and tag, D3 step 3), signs, appends to `<details>.sig` if it exists, then verifies the result with `keys/update-keys.pub` and fails if no key accepts it. Masks nothing in logs because it never prints the key.
- `cargo xtask verify <details.json> [--installer <file>] [--keys <file>]`: checks the signature (and the installer if given); for the README section "Checking a download by hand".
- `cargo xtask fake-release … --sign-test-key <dir>`: creates a throwaway key in that (temporary) folder if missing, signs, and prints the `BOTCITO_UPDATE_TEST_KEY` value to use.
- Tests: throwaway keys created in temporary folders with the same crate; no key file of any kind in the repository except public keys in `keys/update-keys.pub`. A test fails if a file under the repository looks like a minisign secret key (`untrusted comment: minisign encrypted secret key` or an `Ed` secret box).

### D8. The first signed version and the releases already published

- Botcito 0.1.1 and the current `alpha` build have the updater but no signature checking. They read `botcito-update.json` (unchanged schema 1), ignore `botcito-update.json.sig`, and install the first signed version after checking size and SHA-256, exactly as today. That step is unprotected: it trusts GitHub and HTTPS like any manual download. There is no way around it short of asking users to reinstall by hand, which gives the same trust (a browser download from the same place).
- From that version on, every update is verified.
- A new verifying build that follows releases while the latest release is still the unsigned `v0.1.1` shows "The published version isn't signed" and offers nothing; following main, it offers a signed main build and notes the unsigned release. So **the owner should publish a signed release (for example `v0.2.0`) soon after the signed workflow is in place**, and should expect: 0.1.1 users get it as a normal update; users of verifying builds see "not signed" only until then.
- `v0.1.1` and the old `alpha` are not re-signed: the key will not exist before this change, and signing old files by hand would only help builds that already update to newer ones anyway.

### D9. The order of the rollout (the owner)

1. Create the signing and recovery keys with `cargo xtask keygen`, back them up (D5), and add their public lines to `keys/update-keys.pub` on this branch (the only commit the owner makes for keys).
2. Create the environment, its secrets and the tag ruleset (D6).
3. Merge the branch into main with Git as usual. That push runs the **old** workflow (still on main), which publishes an unsigned `alpha` built with checking; it is harmless (it can't verify anything yet and installs nothing).
4. Paste `docs/release/build.yml` into `.github/workflows/build.yml` with GitHub's web editor and commit to main. That run signs the `alpha` build.
5. Tag `v0.2.0` (or the next version) and push the tag.

Pasting the workflow before merging would fail on `cargo xtask sign`, which does not exist on main yet; the window between 3 and 4 is minutes.

## Risks / Trade-offs

- [A malicious build is signed: the signer trusts the build job] → Keep the build job without secrets or write access; the signer recomputes the hash of what it signs; dependencies stay pinned with `=` versions and `Cargo.lock`. A reproducible-build check is out of scope.
- [Key leak, nothing revokes a key in an install that doesn't update] → Recovery key, an immediate release without the leaked key, and the plan in `signing.md`; the attacker also needs to serve the files to the victim (control of a release or of the traffic).
- [Losing the key makes every install unable to update] → Recovery key from day one, two offline copies of each (the signing key's on protected storage, since it has no password), the recovery key's password in a password manager.
- [Forgetting to sign, or the secret is wrong] → `xtask sign` verifies with the repository's keys and fails the workflow before anything is published; the previous release stays as it was (for main, the old `alpha` is deleted only after signing succeeded: the publish job deletes and recreates the release in one step after signing).
- [Verifying builds see "not signed" until the first signed release] → Publish a signed release right after the rollout (D8, D9).
- [`minisign-verify` has its own Ed25519 code, less reviewed than dalek] → It comes from the author of libsodium and minisign, it is what Tauri uses, and it is pinned with `=`; switching to ed25519-dalek later changes only `signature.rs` and the format stays.
- [The required environment and ruleset are settings, not code] → `docs/release/signing.md` lists them with screenshots-free steps, and the publish job fails if the secret is missing.

## Migration Plan

See D9 for the order. Nothing changes in `config.json` or `state.json`. Rollback: revert the merge and paste the previous `build.yml`; installs that already verify then see "not signed" and stop offering updates until a signed release exists again, so a rollback should keep signing even if other parts are reverted.

## Notes from the implementation

- Keys file lines are `<public key> <signing|recovery|test> [notes]`. A `test` key fails every release build; an empty file fails release builds unless `BOTCITO_ALLOW_NO_KEYS=1` (such a build trusts nothing). The repository holds no keys until the owner adds the real ones.
- `xtask/src/keys.rs` (std only: the keys file, base64, the blocks of a `.sig`) is shared by `build.rs`, the program and xtask; `xtask/src/sigcheck.rs` (with `minisign-verify`) by the program and xtask, so `cargo xtask verify` and Botcito accept exactly the same files.
- `cargo xtask sign` also requires a release's tag to be `v` plus its version.
- "Install anyway" (`Ahead`) is offered only to a main build (design D4 of `updates`); a release that finds an older latest release is up to date.
- The size of the release exe: 24,155,648 bytes on main, 24,316,416 with this change (+160,768, about 0.7%), more than the +84 KB of the minimal program because of the new code around it.
- Debug-only `confirm=<ms>` step in `BOTCITO_OPTIONS`, to answer the question before installing in trial runs.

## Decisions on the open questions

On 2026-12-22 the owner approved this change and answered:

1. Offline recovery key from day one: **yes** (D5).
2. Signing key: **without a password, one secret** `UPDATE_SIGNING_KEY` (D5, D6). The recovery key, used only by hand, keeps a password.
3. Required reviewer on the environment: **no**, for now (D6).
4. Only `v1.2.3` tags publish; bare `1.2.3` tags no longer do (D6).
5. Format: **minisign** (D2). First signed release: **v0.2.0** (D8).
