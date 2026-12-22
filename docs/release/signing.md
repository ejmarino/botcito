# Signed updates: what the owner does

Botcito installs an update only when `botcito-update.json` is signed by a key listed in `keys/update-keys.pub` (see `openspec/changes/signed-updates/design.md`). This page is the owner's checklist: making the keys, keeping them, setting up GitHub, pasting the workflow, and what to do when a key is rotated, leaked or lost.

Two keys:

- **Signing key.** Used by the workflow for every build. Its private part has **no password** and is the GitHub secret `UPDATE_SIGNING_KEY`, plus an offline backup.
- **Recovery key.** Only offline, protected with a password, never on GitHub. It signs a release by hand when the signing key is lost or leaked, so existing installs keep updating.

A private key must never be inside the repository. `cargo xtask keygen` and `cargo xtask sign` refuse paths inside it, and a test fails if a file in the repository looks like one.

## 1. Make the keys (once)

On your PC, in the repository, with a folder **outside** it (for example a USB drive `E:\botcito-keys`):

```powershell
cargo xtask keygen --role signing  --out E:\botcito-keys\botcito-signing.key
cargo xtask keygen --role recovery --out E:\botcito-keys\botcito-recovery.key
```

The second one asks for a password twice. Each prints a line like:

```
RWQ...base64... signing since 2027-01-05
```

Paste both lines into `keys/update-keys.pub` (below the comments), commit on the branch, and push the branch. That commit has only public keys.

Check: `cargo xtask test` passes, and a release build now works without `BOTCITO_ALLOW_NO_KEYS`.

## 2. Back them up (offline)

- **Signing key** (`botcito-signing.key`, no password: the file alone can sign). Keep two copies on protected storage away from the PC: a password manager that stores files (Bitwarden, 1Password, KeePassXC) and an encrypted USB drive (BitLocker To Go or a VeraCrypt volume). Then delete it from the PC after step 3.
- **Recovery key** (`botcito-recovery.key`, with a password). Two copies in places different from the signing key's (for example a second USB drive at another address, and a password manager). Its password goes in the password manager, never next to the file.
- Write down where each copy is. Without the recovery key and its password, losing the signing key means every user must reinstall by hand.

## 3. Set up GitHub (Settings of ejmarino/botcito)

1. **Environment.** Settings, Environments, New environment, name `update-signing`.
   - Deployment branches and tags: "Selected branches and tags". Add rule `main` (type Branch) and rule `v*` (type Tag).
   - Required reviewers: none (the owner's decision; it can be turned on later without code changes).
   - Environment secrets: Add secret `UPDATE_SIGNING_KEY`, value the whole text of `botcito-signing.key` (both lines, as it is: open it in Notepad, select all, copy).
2. **Tag ruleset.** Settings, Rules, Rulesets, New ruleset, New tag ruleset: name `release tags`, enforcement Active, target tags by pattern `v*`, rules "Restrict creations", "Restrict updates" and "Restrict deletions". Bypass list: Repository admin (you). Without it anyone with write access could push a `v*` tag pointing to a commit with a changed workflow and reach the secret.
3. Delete `botcito-signing.key` from the PC's disk once it is in the secret and in its two backups.

## 4. Merge and paste the workflow

1. Merge the branch into main as usual and push main. That push still runs the **old** workflow: it publishes an `alpha` built with signature checking but not signed yet. Harmless: it can't verify anything yet and installs nothing.
2. Open `docs/release/build.yml` in the repository on github.com, select all and copy. Then open `.github/workflows/build.yml` on github.com, press the pencil (Edit), select all, paste, and "Commit changes…" directly to main with a message like "Signed updates: workflow".
3. That commit runs the new workflow. In Actions, the run has two jobs, `build` and `publish`; `publish` shows the environment `update-signing`. When it ends, the `alpha` prerelease has `botcito-setup-latest.exe`, `botcito-update.json` and `botcito-update.json.sig`.
4. Check it on your PC: download the two JSON files of `alpha` into a folder and run

   ```powershell
   cargo xtask verify <folder>\botcito-update.json
   ```

   It prints "Good signature by key …" with the id of the signing key.

## 5. The first signed release

Tag `v0.2.0` on main and push the tag (`git tag v0.2.0` and `git push origin v0.2.0`). The release `v0.2.0` gets its installer, `botcito-update.json` and `botcito-update.json.sig`, and becomes "Latest".

What to expect:

- **Botcito 0.1.1 and the old `alpha` builds** can't check signatures. They offer 0.2.0 and install it after the size and SHA-256 check, as before. That one step is not protected; every update after it is.
- **Builds with signature checking** that follow releases say "The published version isn't signed" until `v0.2.0` exists, because the latest release is still the unsigned `v0.1.1`. Following main, they use the signed `alpha` and only note that the latest release isn't signed.
- Only `v1.2.3` tags publish. A tag `1.2.3` without the `v` builds nothing.

## Signing by hand with the recovery key

Only when the signing key is lost or leaked. Download the release's `botcito-update.json` and installer into a folder outside the repository, then:

```powershell
cargo xtask sign <folder>\botcito-update.json --installer <folder>\botcito-setup-<version>.exe --key <usb>\botcito-recovery.key
gh release upload <tag> <folder>\botcito-update.json.sig --clobber
```

It asks for the recovery key's password, adds its signature to an existing `.sig` if there is one (at most 4), and checks the result with `keys/update-keys.pub` before writing. Check with `cargo xtask verify`.

## Rotating the signing key (planned)

1. `cargo xtask keygen --role signing --out <usb>\botcito-signing-2.key`; add its line to `keys/update-keys.pub` and publish a release N with both keys in it.
2. While installs move to N, sign with both: add a second secret `UPDATE_SIGNING_KEY_2` and a second sign step in the workflow (`cargo xtask sign` with that key appends a second signature to the same `.sig`). Every install, before or after N, accepts the releases of this period.
3. After at least two releases and three months, remove the old key from `keys/update-keys.pub` in a release, stop signing with it, and delete its secret. Installs that never updated during the whole period can't verify the next release and must reinstall by hand; say it in the release notes.

## If the signing key leaks

1. Delete the secret `UPDATE_SIGNING_KEY` at once.
2. Make a new signing key, add it to `keys/update-keys.pub` and remove the leaked one; put the new key in the secret.
3. Publish a release right away. Sign it with the new key (the workflow), then by hand with the recovery key, and, by hand, with the leaked key too so installs that trust only it can move. From then on, only the new key.
4. Until an install updates, whoever has the leaked key and can also serve files to it (a release asset, or the network) can make it install something. Nothing can remove a key from an install that doesn't update.

## If the signing key is lost

With the recovery key: make a new signing key, add it to `keys/update-keys.pub` in a release, sign that release by hand with the recovery key (above), and put the new key in the secret. Installs move on without noticing.

Without the recovery key (or if both are lost): no existing install can verify anything new. Every user must download and run the new installer by hand from GitHub (with the SmartScreen warning of a browser download). Say it in the README and the release notes.

## What this protects against, and what it doesn't

Protects against: a leaked GitHub token or anyone who can upload release assets but not run the workflow; a compromised step of the build job (it has no secret and no write access); someone who intercepts the traffic, even with their own root certificate; old signed installers served again (Botcito only installs newer versions, except "Install anyway" for a main build, which also needs a valid signature).

Does not protect against: anyone who can change the workflow on main or push a `v*` tag (your account and session, a collaborator, a token with the `workflow` scope); a compromised PC of the owner (the backups, the password manager, the browser session); a compromised build (a dependency or the toolchain that changes the installer: it gets signed); GitHub itself; someone who hides newer versions so that Botcito says it is up to date.

## Local trials (developers)

Debug builds trust one extra key from `BOTCITO_UPDATE_TEST_KEY`. `cargo xtask fake-release <folder> --tag <tag> --sign-test-key <temp dir>` signs a fake release with a throwaway key in that folder and prints the value to set. `--key <file>` signs with another key (a wrong key, or a test recovery key), `--bad-signature` changes the details after signing, and without either the release is unsigned.
