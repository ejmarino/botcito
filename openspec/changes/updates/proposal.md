# Proposal

## Why

Botcito is now on GitHub (ejmarino/botcito) with a workflow that builds an installer, but nobody can tell from inside the app that a newer one exists, and updating means finding the release page, downloading the installer and running it by hand. The owner wants:

> si pusheamos main que buildee botcito-setup-latest.exe que adentro tenga la version. creo que podes darte cuenta por la fecha si cambio o no, no?
> luego en cada release (commit con tag de version semver) generas el botcito-setup-{version}.exe
> dentro, la aplicacion va a tener en la configuracion una seccion de actualizacion, en donde en el arranque chequea si hay una version nueva y en el menu tiene la info de la version actual y chequea por la ultima. y te muestra si podes actualizar y te permite descargar y actualizar.
> tambien te permite especificar si queres que chequee la rama main y detecte cambios de fechas en la version latest (si esto es posible)

## How it works today

- `.github/workflows/build.yml` runs on a push to main, on a version tag (`1.2.3`, `v1.2.3`, `1.2.3-rc.1`) and on pull requests. A push to main deletes the "alpha" prerelease and creates it again with `botcito-setup-<version>.exe`. A tag creates a release named after the tag with its installer, marked "Latest" unless the version has a `-`.
- The workflow has never run: main has not been pushed yet, and there are no releases or tags on GitHub.
- The version comes from the git tags, like MinVer (`xtask/src/version.rs`). Without tags it is `0.1.0-alpha.0.<commits>` (today `0.1.0-alpha.0.108`); after a tag `1.2.3` it is `1.2.4-alpha.0.<commits since the tag>`. `build.rs` puts it in the program as `BOTCITO_VERSION`, and `cargo xtask installer` passes it to Inno Setup, so the installer and the program both know it. About shows it.
- `installer/botcito.iss` installs per user, without admin. Over an existing install it asks first (upgrade, same version or older version), closes Botcito with `taskkill /F` and keeps `%APPDATA%\botcito`. In silent mode it asks nothing, and it does not start Botcito at the end.
- The tray menu has Options, About, a separator, "Bring the pet back" and Quit. Options has three sections in a column on the left: General, Assistants, Interactions.
- Botcito makes no network request of its own. It has no HTTP client and no SHA-256.

## What Changes

- **Workflow.** A push to main publishes `botcito-setup-latest.exe` (always that name, the version inside) and a small `botcito-update.json` with the version, commit, date, size and SHA-256, in the "alpha" prerelease. A version tag publishes `botcito-setup-<version>.exe` and its own `botcito-update.json` in a release. The alpha numbering stays as it is.
- **Answer to "¿por la fecha?".** Yes, the date of the file on GitHub could tell that main's build changed, but the version is better: it already grows with every commit on main, it says which build is newer and not only that one is different, and it does not change when the workflow is run again for the same commit. Botcito compares versions, and shows the commit and date only as information. Details in design D2.
- **Checking.** Botcito downloads `botcito-update.json` from fixed github.com URLs: no GitHub API, no token, no rate limit of 60 an hour. It checks in the background 20 seconds after it starts and then once a day while it runs. Offline or with GitHub failing it says so in Options only, never at startup.
- **Options, new "Actualizaciones" / "Updates" section.** The current version, when it last checked and what it found, "Buscar ahora" / "Check now", which builds to follow (releases only, or also main), the startup check on or off, and when there is a newer one: its version, date and a link to its page, and "Descargar y actualizar" / "Download and update" with a progress bar. A note says what leaves the computer.
- **Tray menu.** A first line with the version, not clickable, and "Buscar actualizaciones" / "Check for updates". When a newer one was found, that entry reads "Actualizar a 1.2.4…" / "Update to 1.2.4…" and opens the Updates section.
- **Updating.** Botcito downloads the installer to `%LOCALAPPDATA%\botcito\updates`, checks its size and SHA-256, asks first if a chat reply is being written, saves its settings, starts the installer in silent mode and quits. The installer replaces the files, keeps the settings and starts Botcito again, also if it failed.
- **Installer.** A `/RELAUNCH` parameter: when Botcito starts it, it starts Botcito again at the end, whatever happened.
- **Crates.** No HTTP crate: WinHTTP through the `windows` crate that is already used (one more feature). `sha2` for the SHA-256, which is already in `Cargo.lock`. Details in design D6.
- **Testing.** Debug builds only can take the files from a local folder or a local server (`BOTCITO_UPDATE_SOURCE`), and `cargo xtask fake-release` makes such a folder from `dist`.

## Defaults chosen

Approved by the owner on 2026-12-21, with 1, 2 and 4 confirmed as written (see design, "Decisions on the open questions").

1. Builds to follow: **releases** when the running version is a release (`1.2.3`), **main** when it is a main build (`…-alpha.…`). So the owner, who runs main builds, follows main, and someone who installed a release gets only releases. The user can change it.
2. Check at startup: **on**, and the daily check while it runs goes with it.
3. When the main build is followed, the newer of main's build and the latest release is offered.
4. Going back from main to releases with a main build newer than the latest release: nothing is offered, and the section says so, with a plain button to install the release anyway (an older version, which the installer accepts).
5. Nothing is downloaded or installed without the user pressing the button. Notification of a found update: the tray entry changes and the pet does nothing (no balloon, no bubble).
6. A version the user does not want can be skipped ("No avisar de esta versión" / "Don't tell me about this version"); the next newer one is offered again.

## Capabilities

### New Capabilities
- `update-publishing`: what the workflow publishes for main and for a version tag, and the details file.
- `update-check`: how and when Botcito asks GitHub, how versions compare and what is offered for each choice.
- `update-install`: downloading, checking the file, asking first, running the installer and starting again.
- `update-options`: the Updates section in Options, the tray entries and the texts.

### Modified Capabilities
None (there are no main specs yet).

## Impact

- `.github/workflows/build.yml`, `installer/botcito.iss`, `xtask/src/main.rs` (`update-info` and `fake-release`), `xtask/src/version.rs` (ordering of versions, shared with the app).
- New `src/updates/` (check, compare, download, install), `src/app.rs` (tray, startup), `src/windows_ui.rs` (new section), `src/config.rs` (three settings), `locales/en.json`, `locales/es.json`.
- `Cargo.toml`: the `Win32_Networking_WinHttp` feature of `windows`, and `sha2`.
- The first push to main and the first tag are the owner's: nothing here pushes, tags or creates releases.

## Relation to claude-cli-chat

Its future open question (a private, pinned Claude Code CLI) is not touched: this change updates only Botcito's own installer from ejmarino/botcito, never downloads Claude Code, and leaves the user's `claude` as it is. If that question is answered with "download it on first run", the download and SHA-256 code from here could be reused, but nothing here assumes it.

## Non-goals

- Signing the installer (no certificate now; see design D8 for what SmartScreen does).
- Release candidates (`1.2.3-rc.1`) offered in the app: they are published as prereleases, but Botcito does not look for them in this change.
- Delta updates, a background service, or updating without the user pressing a button.
- Release notes inside the app: it links to the release page.
