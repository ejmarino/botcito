# Design

## Context

- The workflow (`.github/workflows/build.yml`) builds on `windows-latest` with the full history, runs `cargo xtask version`, `cargo xtask test` and, on a push, `cargo xtask installer`, which leaves `dist\botcito-setup-<version>.exe`. A push to main deletes the "alpha" prerelease (and its tag) and creates it again; a version tag creates a release. It has never run.
- Versions (`xtask/src/version.rs`, also compiled into `build.rs`): on a tag its version; after `1.2.3` it is `1.2.4-alpha.0.<height>`; with no tag `0.1.0-alpha.0.<commits>`. The program gets it as `env!("BOTCITO_VERSION")`. The `Version` type has no ordering yet.
- The installer is per user (`%LOCALAPPDATA%\Programs\Botcito`), never asks for admin, keeps `%APPDATA%\botcito`, closes Botcito with `taskkill /F /IM botcito.exe`, and in silent mode asks nothing and does not start Botcito at the end (`skipifsilent`).
- The app is gpui 0.3: background work on `cx.background_executor()`, results back with `cx.update`. `AppState` holds the config, the tray (`tray_icon` 0.28) and the windows. `quit_app` saves the config and quits. `AppState::chat_window` says whether the chat exists; the chat view knows whether a reply is streaming.
- Options (`src/windows_ui.rs`) has `Tab::{General, Assistants, Interactions}` in a column on the left; debug builds can open a tab with `BOTCITO_OPTIONS`.
- Dependencies: `windows` 0.62 is already used for Win32 calls; `serde_json` for JSON. No HTTP client and no SHA-256 in the app. `sha2` 0.11.3 is already in `Cargo.lock` (through gpui's Linux platform).

## Goals / Non-Goals

**Goals:** a main build and every release that Botcito can find and verify; a check that never slows down or breaks startup; updating with one button, keeping the settings and starting again; nothing leaves the computer except requests to github.com for ejmarino/botcito; testable without GitHub.

**Non-Goals:** signing; release candidates in the app; silent automatic updates; delta updates; release notes inside the app.

## Decisions

### D1. What GitHub has

| | Push to main | Version tag `1.2.3` / `v1.2.3` | Tag with `-` (`1.2.3-rc.1`) |
|---|---|---|---|
| Release (tag) | `alpha`, recreated on each push | the tag | the tag |
| Title | `Botcito <version> (main)` | `Botcito <version>` | `Botcito <version>` |
| Kind | prerelease (never "Latest") | "Latest" | prerelease |
| Installer | `botcito-setup-latest.exe` | `botcito-setup-<version>.exe` | `botcito-setup-<version>.exe` |
| Details | `botcito-update.json` | `botcito-update.json` | `botcito-update.json` |

- The main build is always `botcito-setup-latest.exe`, so a link to it never changes: `https://github.com/ejmarino/botcito/releases/download/alpha/botcito-setup-latest.exe`. Its version is inside: the installer's title, "Installed apps", the file's properties and Botcito's About and Updates section.
- The alpha numbering stays: it already grows with every commit, sorts below the next release, and changing it would change `version.rs`, the installer and the tests for no gain. The tag stays `alpha` (a tag named `latest` would be confused with GitHub's "Latest" release, which is the newest non-prerelease).
- The workflow artifact keeps the versioned name `botcito-setup-<version>.exe`, so builds can still be told apart in the Actions tab.
- The main release is deleted and created again as today. For about a minute per push there is no main build; Botcito takes a 404 as "nothing published now" (D3). Uploading over the existing release instead would leave the same short gap per file, and it is more steps.
- `botcito-update.json`, written by a new `cargo xtask update-info` (so it can be tested locally and used by `fake-release`, D10):

```json
{
  "schema": 1,
  "version": "1.2.4-alpha.0.5",
  "channel": "main",
  "tag": "alpha",
  "commit": "0123456789abcdef0123456789abcdef01234567",
  "date": "2026-12-18T14:03:11Z",
  "installer": {
    "name": "botcito-setup-latest.exe",
    "size": 9123456,
    "sha256": "<64 hex digits>"
  }
}
```

`date` is the commit's date (the same if the workflow runs again). It has no URLs on purpose: Botcito builds every URL itself (D7). The SHA-256 is also written in the release notes for people who download by hand; GitHub also shows a digest for each asset.

### D2. Telling that main's build changed: date, version, commit or a details file

| Way | Says that it changed | Says which is newer | Same build built again | Needs |
|---|---|---|---|---|
| Date of the file on GitHub | yes | only by time, wrong after a rerun or a revert | looks new | the GitHub API (60 requests an hour without a token) |
| Version | yes | yes, and also against releases | same | knowing the version of the build |
| Commit | yes | no | same | the same, plus the history to order it |
| Details file next to the installer | carries all three | yes (by its version) | same | one more small file per release |

The owner's guess is right: the date would show that the build changed. But it cannot say whether the build is newer than the installed one or than a release, and a rerun of the workflow would look like an update. The version already grows with each commit on main (the commit count, or the height since the last tag), and it orders main builds and releases on one scale. **Decision:** the details file of D1, compared by version. The commit and date are shown as information ("main, 18 dic 2026, 0123456").

Limit: if main's history were rewritten (a force push that removes commits), the count could go down and that build would not be offered. That is acceptable; it is said in the docs.

### D3. Asking GitHub

- **No API.** Botcito downloads the details file from github.com download links:
  - latest release: `https://github.com/ejmarino/botcito/releases/latest/download/botcito-update.json` (GitHub sends the newest release that is not a prerelease or a draft);
  - main: `https://github.com/ejmarino/botcito/releases/download/alpha/botcito-update.json`.
- These are not the REST API, so the 60-requests-an-hour limit without a token does not apply, and no token is needed. Botcito makes at most two small requests per check.
- GitHub answers with a redirect to its file host. Botcito follows up to 5 redirects by itself, only to `https` and only to `github.com` or a host ending in `.githubusercontent.com` (D7).
- Header `User-Agent: Botcito/<version>`; nothing else about the user or the computer.
- Limits: 10 s to connect, 15 s without data, 16 KB for the details file.
- **When:** 20 seconds after start, in the background, if "check at startup" is on, and then every 24 hours while Botcito runs. Not again at startup if the last check was less than an hour ago (so restarting many times does not ask many times). "Check now" always asks. One check at a time.
- **Never slows startup:** the check is a task on the background executor started after the pet window and the tray exist; nothing waits for it. It never shows a dialog or a bubble.
- **Offline or failing:** a failed check is kept only as "No se pudo buscar (sin conexión)" / "Couldn't check (no connection)", or "GitHub no respondió" / "GitHub didn't answer", with the time, in the Updates section. A 404 means "nothing published there now" and is not an error for the main build (it is being replaced) or for releases (there may be none yet: "Todavía no hay versiones publicadas" / "No versions published yet"). No retry until the next check.
- Results stay in memory. `%LOCALAPPDATA%\botcito\updates\state.json` keeps only the time of the last check and a pending install (D5). The settings stay in `%APPDATA%\botcito\config.json`.

### D4. Comparing versions

`Version` in `xtask/src/version.rs` gets `Ord` with the semver rules: major, minor and patch as numbers; a version with a `-` part comes before the same one without it; the parts after `-` one by one, numbers as numbers and below words, words alphabetically, fewer parts first; anything after `+` ignored. The app includes the same file (as `build.rs` does) so there is one implementation, with its tests in xtask.

What is offered ("follow" is the setting of D9; "newest" means the highest version found):

| Installed | Follow | Found | Offered |
|---|---|---|---|
| 1.2.3 | releases | release 1.2.4 | 1.2.4 |
| 1.2.3 | releases | main 1.2.4-alpha.0.5 | nothing (main is not asked) |
| 1.2.3 | main | release 1.2.3, main 1.2.4-alpha.0.5 | 1.2.4-alpha.0.5 |
| 1.2.4-alpha.0.5 | main | release 1.2.4, main 1.2.4 or 1.2.5-alpha.0.1 | the newest |
| 1.2.4-alpha.0.5 | releases | release 1.2.4 | 1.2.4 (it is newer) |
| 1.2.4-alpha.0.5 | releases | release 1.2.3 | nothing; the section says "Tenés una versión de main más nueva que la última versión publicada (1.2.3)" and has "Instalar 1.2.3 igual" / "Install 1.2.3 anyway" |
| 0.1.0-alpha.0.108 | main | release 0.1.0 | 0.1.0 |
| same as found | any | — | nothing ("Estás al día" / "You're up to date") |
| skipped 1.2.4 | any | 1.2.4 | nothing in the tray; the section shows it with "Skipped" and still allows installing it |

- `alpha.0.9` < `alpha.0.10` (numbers as numbers).
- Equal versions are never offered, so the main build of a tagged commit and its release do not offer each other.
- "Install anyway" for an older release is a plain button, never offered at startup. The installer accepts an older version in silent mode (its question about it is only shown when not silent).
- Debug builds never check unless `BOTCITO_UPDATE_SOURCE` is set (D10), so a `cargo xtask run` does not offer the developer's own builds back.

### D5. Downloading and updating

1. "Descargar y actualizar" starts the download on the background executor into `%LOCALAPPDATA%\botcito\updates\<name>.part` (not `%APPDATA%`, which roams and holds the settings). The URL is built as in D7.
2. The section shows a progress bar with "4,1 de 9,1 MB" and "Cancelar". The SHA-256 is computed while the file arrives. More bytes than the size in the details file stop it.
3. At the end: size and SHA-256 must equal the details file. If not, the file is deleted and it says "El archivo descargado no coincide con el publicado. Probá de nuevo." / "The downloaded file doesn't match the published one. Try again." It is then renamed `botcito-setup-<version>.exe` (with the version also for the main build).
4. **Ask first** if the chat exists. With a reply being written or a question card waiting: "Hay una respuesta en curso en el chat. Si actualizás ahora, se corta." [Actualizar igual] [Esperar]. With the chat open and idle: "Botcito se va a cerrar para actualizarse. Las conversaciones quedan guardadas." [Actualizar] [Ahora no]. "Wait" keeps the downloaded file and the button becomes "Instalar 1.2.4" / "Install 1.2.4".
5. Botcito writes the pending version to `state.json`, starts the installer with `/SILENT /SUPPRESSMSGBOXES /NOCANCEL /NORESTART /RELAUNCH /LOG="%LOCALAPPDATA%\botcito\updates\install.log"`, then quits through `quit_app` (which saves the settings). `/SILENT` shows only the installer's progress window, no questions. If the installer can't be started, Botcito says so and keeps running.
6. The installer closes any Botcito still running (as today), replaces the files, keeps `%APPDATA%\botcito`, and with `/RELAUNCH` starts `{app}\botcito.exe` from `DeinitializeSetup`: after a good install and also after a failure or rollback, so the user is never left without Botcito. Started by hand, without `/RELAUNCH`, it behaves as today.
7. On the next start: if the running version is at least the pending one, the pending entry and the downloaded files are removed. If it is lower, the section says "La actualización a 1.2.4 no terminó." / "The update to 1.2.4 didn't finish." with "Ver el registro" / "Show the log" (opens `install.log` in Notepad) and the button to try again.
- Cancel while downloading deletes the `.part`. Leftover `.part` files are deleted at start.
- No admin prompt: the install is per user.

### D6. New crates

- **HTTP: none.** WinHTTP through the `windows` crate already in use, adding the `Win32_Networking_WinHttp` feature. It uses Windows' own TLS and certificate store, the system proxy settings (automatic proxy, Windows 8.1 and later), and adds no code to download or build. A small blocking wrapper (`src/updates/http.rs`, about 200 lines) does GET with headers, redirects off (D7 follows them), timeouts, the status and reading in chunks; it runs on the background executor. Considered: `ureq` 3 with `native-tls` (about ten more crates, same Windows TLS underneath) and `ureq`/`reqwest` with `rustls` (`ring` or `aws-lc`, larger, and their own root certificates). gpui 0.3 only has the `gpui_http_client` trait, with no Windows implementation.
- **SHA-256: `sha2` =0.11.3**, already in `Cargo.lock`, pure Rust, a few small crates (`digest`, `cpufeatures`, …). Also added to `xtask` to write the details file. Considered: BCrypt through `windows` (no crate, but more unsafe code and not usable in a portable unit test the same way).
- **JSON:** `serde_json`, already used.

### D7. Safety

- The repository is a constant, `ejmarino/botcito`. URLs are built only from fixed `https://github.com/ejmarino/botcito/releases/` prefixes plus the `tag` and `installer.name` of the details file, which must match `^[A-Za-z0-9._-]{1,64}$` and, for the name, `^botcito-setup-[A-Za-z0-9._-]+\.exe$`. A details file that does not match is "not valid" and ignored. No URL from a file, a response or anywhere else is ever fetched or opened. The release page link ("Ver en GitHub" / "View on GitHub") is built the same way.
- HTTPS only. Certificate errors are failures; no flag ignores them. Redirects only to `https` on `github.com` or `*.githubusercontent.com`, at most 5.
- Sizes: details file at most 16 KB; installer at most 200 MB and exactly its published size.
- What the SHA-256 protects: a download that is cut, corrupted or mixed with a different build. It does not protect against someone who can publish in the repository, because the file and its hash come from the same place; only signing would (D8).
- The workflow keeps using only `github.token` with `contents: write`. No secrets are added.
- `BOTCITO_UPDATE_SOURCE` exists only in debug builds (`cfg(debug_assertions)`); release builds always use github.com.

### D8. SmartScreen without a certificate

- **Downloaded in a browser** (the first install): the file carries the "downloaded from the internet" mark. Windows SmartScreen shows "Windows protected your PC", "Unknown publisher", and the user must press "More info" and then "Run anyway". Unsigned files earn reputation per file, and every build is a new file (`botcito-setup-latest.exe` changes on every push), so this does not go away with time. The README and the release notes will say it and show the two clicks.
- **Downloaded by Botcito:** WinHTTP does not add that mark, so SmartScreen does not normally ask when Botcito starts the installer. Botcito does not add or remove the mark; it relies on the SHA-256 and HTTPS from github.com. Microsoft Defender still scans the file. If Smart App Control is on (Windows 11), it may block an unsigned installer whatever Botcito does; Botcito then shows the error with "Abrir la carpeta" / "Open the folder" so the user can see the file.
- **Without buying a certificate:** nothing reliable removes the browser warning. Options for later, not in this change: SignPath Foundation (free signing for open-source projects, by application), Azure Artifact Signing (formerly Trusted Signing, a monthly fee, identity checks, limited by country), or a regular code-signing certificate. Their current conditions should be checked when it is decided.

### D9. Settings, Options and the tray

`config.json` gets an `updates` object (missing fields take their defaults, as every setting does):

```json
"updates": { "follow": "auto", "check_at_startup": true, "skipped": null }
```

- `follow`: `auto` (main if the running version has a `-` part, releases if not), `releases` or `main`. Options shows two choices, "Solo versiones publicadas" / "Released versions only" and "También la rama main (de prueba)" / "Also the main branch (testing)", with the one `auto` means selected until the user picks.
- **New section "Actualizaciones" / "Updates"** (`Tab::Updates`, last in the column, icon `icons/update.svg`):
  - Box "Esta versión" / "This version": "Botcito 0.1.0-alpha.0.108", where it came from ("main" or "versión publicada"), "Última búsqueda: hoy 14:03" and the result or error of D3, and "Buscar ahora" / "Check now" (disabled while checking, with "Buscando…" / "Checking…").
  - Box shown when there is something newer: "Hay una versión nueva: 1.2.4 (18 dic 2026)", "Ver en GitHub", "Descargar y actualizar", "No avisar de esta versión". While downloading: the bar and "Cancelar". The questions of D5 step 4 appear here as rows with buttons (no modal dialogs).
  - Box "Qué buscar" / "What to look for": the two choices of `follow` and the toggle "Buscar al iniciar (y una vez por día)" / "Check at startup (and once a day)".
  - Note: "Para buscar, Botcito solo pide a GitHub (github.com/ejmarino/botcito) un archivo pequeño con la última versión. No envía nada sobre vos ni sobre tu equipo; GitHub ve tu dirección IP como en cualquier visita." / "To check, Botcito only asks GitHub (github.com/ejmarino/botcito) for a small file with the latest version. It sends nothing about you or your computer; GitHub sees your IP address as with any visit."
- **Tray:** a first item "Botcito 0.1.0-alpha.0.108", not clickable, then "Buscar actualizaciones" / "Check for updates" (opens Options on Updates and starts a check). When an update was found and not skipped, that item reads "Actualizar a 1.2.4…" / "Update to 1.2.4…" and opens the same section. Then the existing items. I read "en el menu" as the tray menu; About keeps showing the version as today.
- `BOTCITO_OPTIONS=updates` opens the section in debug builds, for screenshots.

### D10. Testing without GitHub

- **Debug builds only:** `BOTCITO_UPDATE_SOURCE` replaces `https://github.com/ejmarino/botcito/releases/` with either a folder or `http://127.0.0.1:<port>/` (plain http allowed only for 127.0.0.1, only in debug). In a folder, `latest/download/X` is `<folder>\latest\X` and `download/<tag>/X` is `<folder>\<tag>\X`.
- `cargo xtask fake-release <folder> --tag <tag> [--latest] [--version <v>]` copies the installer from `dist` and writes its details file there; `--version` lets a fake build claim any version, to test every row of D4 with one installer.
- **Unit tests:** the ordering table of D4; details file parsing and every rule of D7 (bad names, a URL in a field, too big, wrong schema); the redirect rules; downloads against a small test server on `127.0.0.1` built with `std::net::TcpListener` (good file, 404, redirect to another host refused, wrong size, wrong hash, slow server timing out, cancel); the state file; the decision of what to offer, with a fake clock for the hour and 24 hours.
- **The installer's `/RELAUNCH`:** tested in Windows Sandbox or another Windows user, never over the owner's install in `%LOCALAPPDATA%\Programs\Botcito` (same AppId). The owner does the final manual check.
- **The workflow:** `actionlint` locally if available; the real run happens only when the owner pushes.

## Risks / Trade-offs

- [The main build is missing for about a minute while it is replaced] Botcito takes a 404 as "nothing now" and checks again later; a download that started may fail and says "try again".
- [GitHub changes its file host or the `latest/download` redirect] The host rule accepts any `*.githubusercontent.com`; if the redirect changes more, checks fail with an error in the section and nothing else breaks.
- [WinHTTP is unsafe FFI code] Kept small and in one file, with the local-server tests; it is the same API that many Windows programs use.
- [Unsigned installers] First install shows SmartScreen; Smart App Control can block updates. Documented; signing is a separate decision.
- [`taskkill /F /IM botcito.exe` in the installer also closes a Botcito run from a development folder] As today; Botcito started from the update has already quit cleanly.
- [Rewritten history on main] Lower version, not offered. Documented.

## Migration Plan

Nothing to migrate: the new settings have defaults, the state file is new. The first build with this change can only find updates after the owner pushes main (or a tag) with the new workflow.

## Notes from the implementation

- Dates are shown as `2026-12-21` and the last check as "hace 5 min" / "5 min ago": Rust's standard library has no local time zone, and a relative time needs none.
- "Did the update finish?" compares the running version with the one that started the update (`pending_from` in `state.json`), not only with the target, so a failed "install anyway" of an older release is also noticed.
- The tray's "Check for updates" opens Updates and starts a check; when an update is already offered it only opens the section.
- Debug-only helpers besides `BOTCITO_UPDATE_SOURCE` (which also takes `github` for the real address): `BOTCITO_UPDATE_SLOW_MS` (see the progress bar), `BOTCITO_UPDATE_PRETEND_CHAT=open|busy` (see the questions), `BOTCITO_OPTIONS` steps `updates`, `check` and `download`, and the `fake-installer` program of xtask, which records its arguments instead of installing.
- The release `botcito.exe` grows from 23,801,856 to 24,155,136 bytes (+353,280, about 1.5%).

## Decisions on the open questions

On 2026-12-21 the owner approved this change and answered the open questions:

1. Default of `follow`: automatic (D9). A main build follows main; a release follows releases only.
2. A daily check while Botcito runs, besides the startup one, under the same toggle (D3).
3. Leaving main with a build newer than the latest release: offer to install that release anyway, with a separate button, never automatically (D4).
4. Signing stays out of this change; installers stay unsigned (D8).
