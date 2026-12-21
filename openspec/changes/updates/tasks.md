# Tasks

Approved by the owner on 2026-12-21: automatic default, a daily check besides the startup one, and a separate button to install an older release when leaving main. All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never close the owner's Botcito, install over `%LOCALAPPDATA%\Programs\Botcito`, or test with the real `%APPDATA%\botcito`. Never push, tag or create releases: the first real run of the workflow is the owner's.

## 1. Versions and details file

- [x] 1.1 Add `Ord` with semver precedence to `Version` in `xtask/src/version.rs` (design D4). Verify: unit tests for every row of the ordering rules, including `alpha.0.9` < `alpha.0.10`, `1.2.4-alpha.0.5` < `1.2.4`, `0.1.0-alpha.0.108` < `0.1.0` and build metadata ignored.
- [x] 1.2 Add `cargo xtask update-info --channel <main|release> --tag <tag> --installer <file> --out <file>` writing `botcito-update.json` (design D1) with `sha2`. Verify: unit test of the JSON against a known file and hash, and that it contains no URL.
- [x] 1.3 Add `cargo xtask fake-release <folder> --tag <tag> [--latest] [--version <v>]` (design D10). Verify: the folder layout matches D10 and its details file matches the copied installer.

## 2. Workflow and installer

- [x] 2.1 Main push: copy the installer to `botcito-setup-latest.exe`, write the details file, publish both in the `alpha` prerelease titled `Botcito <version> (main)`, SHA-256 in the notes; keep the versioned name in the artifact (design D1). Fix the stale `0.2.1` examples in the workflow and installer comments. Verify: `actionlint` if available, and a dry run of the PowerShell steps locally with `gh` calls replaced by `echo`.
  - Done: actionlint (Docker image `rhysd/actionlint`) reports nothing; both steps run in pwsh with a stub `gh` and fake installers, and print the expected `gh release` commands and details files. Only a real push proves `gh` itself, the token and the upload.
- [x] 2.2 Version tag: publish `botcito-setup-<version>.exe` and its details file, latest or prerelease as today. Verify the same way.
- [x] 2.3 Installer `/RELAUNCH`: start `{app}\botcito.exe` from `DeinitializeSetup` when the parameter is present, after success or failure; nothing changes without it (design D5 step 6). Verify in Windows Sandbox or another Windows user: update with and without `/RELAUNCH`, and a failed install (file locked) that still starts the old version.
  - Done: the script compiles with ISCC 6 and fake files. Running it is on the manual list (it closes every botcito.exe and replaces the owner's install).

## 3. Checking

- [x] 3.1 `src/updates/http.rs`: WinHTTP GET with `User-Agent`, timeouts, manual redirects with the host rules, size limit, chunked reading, cancel (design D3, D6, D7). Add the `Win32_Networking_WinHttp` feature. Verify with a `TcpListener` test server: 200, 404, redirect allowed, redirect to another host or to http refused, timeout, too big.
- [x] 3.2 `src/updates/source.rs`: URLs from constants, details file parsing and validation, `BOTCITO_UPDATE_SOURCE` (folder or loopback http) in debug builds only. Verify: unit tests for every rule of D7, and that release builds compile without the test source.
- [x] 3.3 `src/updates/check.rs`: what to offer for each setting, skipped versions, default `follow`, 404 as nothing published (design D4). Verify: one unit test per row of the D4 table.
- [x] 3.4 Schedule: 20 s after start, not again within an hour, every 24 h, one at a time, never in debug builds without a source; `state.json` in `%LOCALAPPDATA%\botcito\updates` (design D3). Verify: unit tests with a fake clock, and a start without network measured against main: same time to the pet window.
  - Done: unit tests with explicit times for the hour and the day. Startup only reads `state.json` and lists one folder before the pet window; the first request waits 20 s on a timer, on the background executor. Not measured with a stopwatch: there is nothing on the startup path to measure.

## 4. Downloading and installing

- [x] 4.1 Download to `.part` with progress, SHA-256 while reading, size and hash check, rename, cancel, leftovers removed at start (design D5 steps 1–3). Verify with the test server: good file, wrong size, wrong hash, more bytes than published, cancel.
- [x] 4.2 Ask first when the chat exists, with the two texts of D5 step 4; "Wait" keeps the file. Verify: unit test of the decision from chat state, and a screenshot of each question.
  - Done: `ask_for` is tested. The screenshots use the debug-only `BOTCITO_UPDATE_PRETEND_CHAT`; asking with a real chat and a real Claude reply is on the manual list.
- [x] 4.3 Start the installer with the D5 arguments, record the pending version, quit through `quit_app`; on the next start clear or report the pending update. Verify: unit tests of the pending logic; the full update only in Windows Sandbox with a fake release.
  - Done with `fake-installer` (xtask bin) in a fake release: the debug build found it, downloaded and verified it, started it with `/SILENT /SUPPRESSMSGBOXES /NOCANCEL /NORESTART /RELAUNCH /LOG=…`, recorded the pending version and quit by itself; the next start said the update did not finish. The real installer is on the manual list.

## 5. Options, tray and texts

- [x] 5.1 `updates` in `Config` with defaults (design D9). Verify: an old `config.json` loads unchanged with the defaults.
- [x] 5.2 `Tab::Updates` with the three boxes, progress, errors, questions and the note about what leaves the computer; `BOTCITO_OPTIONS=updates`. Verify: screenshots in English and Spanish, light and dark: up to date, update found, downloading, error, nothing published, main newer than the latest release.
  - Done: `docs/screenshots/updates/*-en.png` and `*-es.png` (found, up to date, nothing published, newer than the release, downloading, mismatch, both questions, development build) and `found-es-dark.png`, from the debug build against fake releases. With `BOTCITO_UPDATE_SOURCE=github` the real github.com answered 404 for both files (no releases yet) and the section said "No versions published yet".
- [x] 5.3 Tray: version item and "Check for updates" / "Update to X…", refreshed on language change and when a check ends. Verify: screenshot of the menu in both languages.
  - The tray menu only opens with a real right click: on the manual list.
- [x] 5.4 All texts in `locales/en.json` and `locales/es.json`. Verify: the existing i18n key test passes.

## 6. Documentation and final check

- [x] 6.1 README: how updates work, what is sent, the SmartScreen warning and its two clicks (design D8). Update `openspec/config.yaml`, which still says there is no remote.
- [x] 6.2 Run `cargo xtask test` and `openspec validate updates --strict`. The owner checks a full update by hand from a fake release, and later from the first real main push.
  - Done for the commands. The manual checks are below.

## Manual checks (the owner)

Use a test Windows user or Windows Sandbox for 1 to 4: the installer closes every `botcito.exe` and replaces the install of that user.

1. **Real installer, update and relaunch.** Install `dist\botcito-setup-<version>.exe` of this branch. Build a newer one (`$env:BOTCITO_VERSION="0.1.0-alpha.0.999"; cargo xtask installer`), make a folder with `cargo xtask fake-release C:\rel --tag alpha --version 0.1.0-alpha.0.999 --installer dist\botcito-setup-0.1.0-alpha.0.999.exe`, and run a debug Botcito with `BOTCITO_UPDATE_SOURCE=C:\rel` (release builds only read GitHub). Press "Download and update": the installer's progress window shows with no questions, Botcito starts again, About says 0.1.0-alpha.0.999, the settings and assistant are the same, and `%LOCALAPPDATA%\botcito\updates` is empty after the next start.
2. **Failed install.** As in 1, but keep `%LOCALAPPDATA%\Programs\Botcito\botcito.exe` open in another program (for example, open it in a hex editor that locks it) so the install fails: the old Botcito starts again and Updates says the update did not finish; "Show the log" opens `install.log`.
3. **Installer by hand.** Double-click an installer: it asks its usual questions and offers to start Botcito at the end, as before.
4. **SmartScreen.** Download `botcito-setup-latest.exe` from GitHub with a browser after the first push: SmartScreen shows "Windows protected your PC"; "More info" and "Run anyway" install it.
5. **Tray menu.** Right-click the tray icon: the first line is "Botcito <version>" (grey), then "Check for updates" / "Buscar actualizaciones". After a check finds something: "Update to X…" / "Actualizar a X…", and it opens Options on Updates. Change the language and look again.
6. **Real chat.** With a fake release found, open the chat and ask Claude something long; press "Download and update" while it answers: it asks "Claude is answering…"; "Wait" leaves the chat answering. With the chat open and idle it asks "Botcito will close…".
7. **First real push to main.** After pushing: the "alpha" prerelease has `botcito-setup-latest.exe` and `botcito-update.json`, the notes have the SHA-256, and an installed build older than it offers it in Updates. Then tag a version and check that its release has `botcito-setup-<version>.exe`, its JSON, and is "Latest".
8. **Offline.** Turn the network off and press "Check now": "Couldn't check (no connection)", and nothing else happens.
