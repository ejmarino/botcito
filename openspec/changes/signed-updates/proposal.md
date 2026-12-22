# Proposal

## Why

The `updates` change made Botcito check, download and install its own updates from the releases of ejmarino/botcito. It checks the installer's size and SHA-256 against `botcito-update.json`, but that file comes from the same place as the installer. The hash proves that the download is complete and is the file that was published; it does not prove who published it. Anyone who can upload an asset to a release (a leaked token, a stolen GitHub session, a compromised step of the workflow) or who can read and change the traffic (a proxy with its own root certificate trusted by Windows) can publish an installer and a matching hash, and Botcito would install it silently.

The owner decided to sign the updates with Ed25519: the private key lives in a GitHub secret (chosen over an offline key that the owner would have to use by hand for every build), the public key is in the repository and compiled into the program.

## How it works today

- The workflow (`.github/workflows/build.yml`) builds, tests and, on a push, publishes in one job with `contents: write`: a push to main replaces the `alpha` prerelease with `botcito-setup-latest.exe` and `botcito-update.json`; a tag (`v1.2.3` or `1.2.3`) creates a release with `botcito-setup-<version>.exe` and its `botcito-update.json`. It uses no secrets.
- Two releases exist on GitHub: `v0.1.1` and `alpha`. Both contain the updater of the `updates` change, and both are unsigned.
- Botcito downloads `botcito-update.json` (at most 16 KB), parses it, decides what to offer, downloads the installer, checks size and SHA-256 while it arrives and once more before running it, and runs it with `/SILENT … /RELAUNCH`. Release builds have no console, so its `eprintln!` messages are lost.

## What Changes

- **What is signed.** The exact bytes of `botcito-update.json` (schema, version, channel, tag, commit, date, installer name, size and SHA-256). The signature is published next to it as `botcito-update.json.sig`, in minisign format (Ed25519 over a BLAKE2b-512 hash of the file, with the id of the key). Signing this small file is enough because it fixes the installer by size and SHA-256; signing the installer too, per-file hashes or CRCs would add nothing (design D1).
- **What Botcito checks, in this order.** (1) The signature of the bytes received, with the public keys compiled into the program; only then are the bytes parsed. (2) That the signed file is for what was asked: the channel matches (`main` with tag `alpha`, `release` with a version without a `-` part and another tag), so a signed main build can't be served as a release or the reverse. (3) That the version is newer than the running one, as today; the only exception is the existing "Install <release> anyway" button, which also needs a valid signature. (4) Download, size and SHA-256, as today. (5) The SHA-256 again right before running, from a handle that keeps the file from being changed until the installer has started. Any failure: nothing runs, the download is deleted, the Updates section shows a clear message in English and Spanish, and the detail goes to a small log file. There is no "install anyway" for a file that fails.
- **Keys.** The program carries a list of public keys from `keys/update-keys.pub`: the signing key used by the workflow and an offline recovery key. Any key on the list can sign. A key is introduced by a release that adds it, and retired by a release that removes it (design D5). Release builds refuse to compile without at least one key.
- **The secret.** The private signing key (minisign's own format, without a password) is one secret of a protected GitHub environment, `update-signing`, that only `main` and `v*` tags can use. Building and publishing are split: the build job no longer has write access or secrets; a small publish job, in that environment, checks and signs what the build made and publishes it (design D6).
- **Tooling.** `cargo xtask keygen` (writes the private key outside the repository, without a password for the signing key and with one for the recovery key, prints the public key line), `cargo xtask sign` (recomputes the installer's size and SHA-256, refuses if they don't match the details file, signs, and verifies the result with the keys in the repository), and `cargo xtask verify` (for people who download by hand and for the tests). `fake-release` signs with a throwaway key; debug builds can trust one extra test key.
- **The workflow.** A complete new `build.yml` is kept at `docs/release/build.yml` for the owner to paste into GitHub's web editor, because the owner's Git credential can't push changes under `.github/workflows/`. Bare numeric tags (`1.2.3`) stop publishing: only `v*` tags, which the environment allows.
- **Crates.** `minisign-verify` 0.3.2 in the program (no dependencies; about +84 KB in a release build, measured on a minimal program); `minisign` 0.11 in xtask only.
- **First signed version.** Botcito 0.1.1 and the current `alpha` can't verify: they ignore the `.sig` and install the first signed version after checking size and SHA-256, as today. That single step is not protected; every update after it is. Nothing is re-signed (design D8).

## Capabilities

### New Capabilities
- `update-signing`: the keys, what is signed and how, the protected environment, and the tools to create keys, sign and verify.
- `update-verification`: what Botcito checks before offering, downloading and running an update, in which order, and what it does and says when a check fails.

### Modified Capabilities
None. The `updates` change (with `update-check`, `update-install`, `update-publishing`, `update-options`) is not archived yet, so there are no main specs to modify; the two new capabilities add to it without changing its requirements, except that publishing gets a signature and tags must start with `v` (noted in the `update-signing` spec).

## Impact

- New `keys/update-keys.pub`, `src/updates/signature.rs`, `xtask/src/sign.rs`, `docs/release/build.yml`, `docs/release/signing.md` (the owner's procedures: key creation, backup, environment, rotation, lost key).
- Changed `src/updates/source.rs` (fetch and verify the signature before parsing), `src/updates/check.rs` (channel and tag match), `src/updates/download.rs` and `src/updates/mod.rs` (hash again from a locked handle, delete on failure), `src/updates/install.rs` (start from that handle), a new `updates.log`, `src/windows_ui/updates_tab.rs` and `locales/en.json`, `locales/es.json` (new messages), `build.rs` (embed and check the keys), `xtask/src/main.rs` and `xtask/src/publish.rs`, `README.md`.
- `Cargo.toml`: `minisign-verify` in the program; `minisign` in xtask.
- The owner, by hand: create the key, back it up, create the environment and its secrets, add a tag rule, paste the workflow. Nothing in this change pushes, tags, creates releases or touches GitHub settings.

## Non-goals

- **Windows code signing (Authenticode).** It would quiet SmartScreen for browser downloads but is a separate decision. SignPath Foundation is free for open-source projects but requires an OSI-approved license (the repository has none) and signs as "SignPath Foundation", so pinning that certificate would not identify Botcito; Certum's open-source certificate is paid. Even with Authenticode, the Ed25519 signature stays needed: it is the key Botcito trusts, independent of certificate authorities and of who can publish in the repository.
- Protection against someone who can change the workflow on main, a compromised owner PC, a compromised build (a dependency or the toolchain), or GitHub itself (design D7).
- Protection against "freeze" attacks (someone who hides newer versions so that Botcito says it is up to date).
- Signing the already published `v0.1.1` and `alpha`, or making the first update from them verifiable.
- Post-quantum signatures (minisign supports SLH-DSA; the owner chose Ed25519).
