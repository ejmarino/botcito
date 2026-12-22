# Botcito

A small desktop assistant for Windows, written in Rust with [gpui](https://gpui.rs)
(Zed's UI framework). Botcito floats above your windows and loads assistants in the
**codex-pet** format (the pets made for OpenAI Codex). It comes with **Otto**, **Gesia** and **Vera**.

![Otto waving](docs/screenshots/waving.png) ![Otto being dragged left](docs/screenshots/dragging-left.png) ![Otto sleeping](docs/screenshots/sleeping.png)

## Features

- Borderless, transparent, always-on-top window with no taskbar button. Only the
  assistant is visible, and clicks on transparent pixels go through to the window below.
- Starts in the bottom-right corner, above the taskbar. Drag it anywhere, on any
  monitor; the position is remembered between runs.
- It can't get lost. If its monitor is unplugged or the monitors are rearranged,
  while Botcito runs or before it starts, the assistant appears in the bottom-right
  corner of the primary monitor. When its monitor comes back, so does it,
  unless you moved it meanwhile. **Bring the assistant back** in the tray menu
  does it by hand, for example when it is on a screen that is turned off.
- Blinks at random intervals around a configurable average (5 s by default).
- Falls asleep after a configurable time without interaction (2 minutes by
  default), with floating "z"s. Click it to wake it up; click it while awake and
  it waves.
- While you drag it, it runs facing the direction of the drag. The run cycle
  speeds up or slows down with the drag speed. It goes back to idle when you
  release it. You can cap the frame rate of that animation (12 fps by default), so
  assistants that look odd when they run too fast stay smooth.
- **Interactions**: hold **Ctrl** (configurable: any combination of Ctrl, Alt, Shift
  and Win) and press the assistant with the left button to start the active one. With
  the right button, a list lets you choose which one is active. Two come with Botcito,
  and more can be added: they are [plugins](#adding-an-interaction).
- **Slingshot**, the one that is active at first: a slingshot appears where you pressed. Pull
  back and the rubber bands stretch, and a dotted line previews the trajectory
  (optional). Letting go of the keys before the mouse cancels the shot.
  Let go and it is launched; in the air it faces the direction it is
  flying and flails its arms and legs that way. The speed depends on how far you pulled and on
  its estimated mass: bigger assistants and bigger sizes are heavier. It leaves a
  smoke trail, falls with gravity and bounces off the screen edges, throwing
  sparks and a shock ring when it hits them hard. With several monitors it flies
  across all of them: it passes where two monitors touch and bounces where there
  is nothing on the other side (or it can stay on its monitor, configurable). Once it stops on the floor it
  gets up and walks back to the point where you released it, or stays where it
  landed (configurable).
  A very short pull cancels the shot. You can catch it at any moment while it
  is in the air: press on it and it stops falling and follows the mouse like a
  normal drag.
- **Catch me if you can** (*Agarrame si podés*): it takes off upwards at once and then
  runs from the mouse. It keeps 20% of the screen width away from the cursor. The
  closer the cursor gets, the harder it pushes away, with speed growing
  exponentially towards its centre. Solid edges repel it, so it curves along
  them instead of getting cornered. It crosses monitors like a thrown one.
  There is no gravity but there is inertia. Its propulsion is configurable:
  *Gas jets* push it in short bursts, like a satellite, and it drifts in
  between; *Fire* and *Bubbles* push all the time. The mode ends when it has
  calmly stopped, or when you manage to grab it.
- Idle mode: *Still*, or *Floating*, where it slowly bobs up and down as if
  hovering in the air while its shadow stays on the ground.
- Soft drop shadow (can be turned off).
- As many assistants as you like, from a folder or imported from a zip, each one
  with its own personality, memory, animations and, if you want, size and other
  settings.
- System tray icon with **Options**, **About...**, **Bring the assistant back** and **Quit**.
- English and Spanish UI. The language follows Windows by default.

## Build and run

On a fresh Windows machine, start with:

```powershell
.\scripts\setup.ps1          # or double-click / run setup.cmd
```

It checks every build dependency, installs what is missing with
[winget](https://aka.ms/getwinget), and downloads all crates (`cargo fetch`).
It is safe to run again: whatever is already there is skipped, and each
dependency is reported as `ok`, `installed`, `missing` or `failed`. Use
`.\scripts\setup.ps1 -Check` to only report what is missing, without installing
anything. It handles:

- **rustup** (`Rustlang.Rustup`) and the toolchain pinned in
  `rust-toolchain.toml`, with its components, the MSVC target and the WebAssembly one.
- **MSVC C++ build tools**: Visual Studio Build Tools with the "Desktop
  development with C++" workload, unless vswhere finds an existing Visual Studio
  with the C++ tools. Needs admin rights (UAC prompt) and a few GB.
- **Windows SDK**, including `fxc.exe` (gpui compiles its shaders with it) and
  `rc.exe`. Normally installed with the C++ workload; installed on its own
  (`Microsoft.WindowsSDK.10.0.26100`, admin) if missing.
- **Inno Setup 6** (`JRSoftware.InnoSetup`, per user), for the installer.

New tools are added to `PATH` in the same session; open a new terminal for other
windows to see them. If winget is missing, install *App Installer* from the
Microsoft Store or [aka.ms/getwinget](https://aka.ms/getwinget) first.

Then build and run:

```powershell
cargo xtask build      # botcito.exe and the interaction plugins next to it
.\target\release\botcito.exe
```

**`cargo build` alone does not build the plugins**, because they are compiled for
WebAssembly. Botcito works without them, but with no interactions. `cargo xtask`
does what cargo alone does not:

| Task | What it does |
|---|---|
| `cargo xtask build` | `botcito.exe` and the plugins in `target\release`. With `--debug`, in `target\debug` |
| `cargo xtask plugins` | Only the plugins, next to the `botcito.exe` of that configuration (`--debug` too) |
| `cargo xtask run` | Builds the debug version with its plugins and starts it (`--release` for the other one) |
| `cargo xtask test` | `cargo fmt --check`, clippy with no warnings allowed, and every test |
| `cargo xtask installer` | The release build and `dist\botcito-setup-<version>.exe` |
| `cargo xtask update-info` | `botcito-update.json` for an installer (`--tag`, `--installer`, `--out`, `--version`), as the workflow publishes it |
| `cargo xtask fake-release <folder>` | A folder like the releases on GitHub (`--tag`, `--latest`, `--version`, `--installer`), for `BOTCITO_UPDATE_SOURCE`. Signed with a throwaway key with `--sign-test-key <dir>` (or `--key <file>`), unsigned without; `--bad-signature` changes it after signing |
| `cargo xtask keygen` | A new key for signing the updates (`--role signing` or `recovery`, `--out <file outside the repository>`); prints the line for `keys/update-keys.pub` |
| `cargo xtask sign <details>` | Signs `botcito-update.json` into `botcito-update.json.sig` (`--installer`, `--key` or `UPDATE_SIGNING_KEY`, `--keys`) |
| `cargo xtask verify <details>` | Checks a `botcito-update.json`, its signature and, with `--installer`, the installer |

It is a small program in `xtask/`, and `.cargo/config.toml` has the alias, so there is
nothing to install. The scripts in `scripts\` and `installer\build.ps1` call it too:
`.\scripts\build.ps1` checks the dependencies first and then builds the installer
(`-NoInstaller` to skip it).

`rust-toolchain.toml` pins Rust **1.100.1**, and rustup installs it
automatically the first time. gpui 0.3.0 does not compile on 1.99. All direct
dependencies use exact versions, and `Cargo.lock` is committed, so builds are
reproducible.

The build puts the bundled assistants in a `pets` folder next to `botcito.exe`, and
the plugins go in `action-plugins`. They go together: a `botcito.exe` copied alone only has Otto, and no interactions. Release builds do not
open a console window; debug builds (`cargo run`) do, which is handy for logs.

Only one Botcito runs at a time; launching it again does nothing. Optional flags:
`--options` and `--about` open those windows at startup.

Run the checks with `cargo xtask test`, or only the tests with `cargo test --workspace`. They check, among other things, the locale
files, the bundled assistants, and that the bundled interactions play exactly as in
their recordings (`action-plugins/recordings`). For that, they build the plugins.

### Testing without a mouse (debug builds only)

`--chat` opens the chat window at startup. These environment variables only
work in debug builds; release builds ignore them:

| Variable | Effect |
|---|---|
| `BOTCITO_CHAT_STUB=1` | Use the offline stand-in instead of Claude Code (canned replies). |
| `BOTCITO_CLAUDE_PATH` | Use this program instead of the installed `claude`. A path that does not exist shows the "Claude Code is not installed" card. |
| `BOTCITO_FAKE_CLAUDE_VERSION` | Pretend `claude --version` printed this, e.g. `2.1.100` shows the "needs an update" card. |
| `BOTCITO_CHAT_SEND` | Send this message as soon as the chat opens (scripted UI tests and screenshots). |
| `BOTCITO_CHAT_DRAFT` | Start with this text in the input, e.g. `/con` to show the command list. |
| `BOTCITO_CHAT_ACTIONS` | Comma-separated actions run when the chat opens: `new`, `temporary`, `history` (open the list), `terminal` (Continue in terminal), `model-menu` and `mode-menu` (open those pickers). |
| `BOTCITO_SLOWMO=8` | Stretch the chat window's open and close transitions. |
| `BOTCITO_THROW="x,y"` | Shortly after the start, begin the slingshot with a pretend mouse that pulls by that much (logical pixels) and lets go. The time between drawn frames is printed when it lands. |
| `BOTCITO_CATCH="x,y"` | Shortly after the start, begin "Catch me if you can" with a pretend mouse at that offset (pixels) for 3 s. |
| `BOTCITO_PLAY=id` | The interaction that those two start, instead of their own. |
| `BOTCITO_AIM_MS` | How long the pretend mouse of `BOTCITO_THROW` pulls (400 by default). |
| `BOTCITO_LIST=1` | Shortly after the start, open the list of interactions. |
| `BOTCITO_BRING_BACK=ms` | Use the tray's "Bring the assistant back" that long after the start. |
| `BOTCITO_LAYOUT=file` | Pretend the monitors in this text file, read again all the time, so plugging and unplugging can be tried. One monitor per line, the primary first: `left top right bottom`, the same four for the area without the taskbar, and the scale (`1.5` is 150%). |
| `BOTCITO_OPTIONS` | Comma-separated steps when Options opens: `assistants`, `interactions` and `updates` (those tabs), `list` (open it), `edit` (make the animations copy, without an editor), `check` (look for updates), `download` (download and install what was found), `confirm=<ms>` (answer the question before installing after that long), `scroll=500`. |
| `BOTCITO_UPDATE_SOURCE` | Where updates come from. Debug builds look for none without it. A folder made by `cargo xtask fake-release`, `http://127.0.0.1:<port>` (a local server with GitHub's paths), or `github` for the real one. |
| `BOTCITO_UPDATE_TEST_KEY` | One more public key to trust, besides `keys/update-keys.pub`: the one `cargo xtask fake-release --sign-test-key` prints. |
| `BOTCITO_UPDATE_SLOW_MS` | With a folder source, wait this long after each 64 KB, to see the progress bar. |
| `BOTCITO_UPDATE_PRETEND_CHAT` | `open` or `busy`: install as if the chat were open, or Claude were answering, to see the questions. |
| `BOTCITO_IMPORT=file` | Import this zip when Options opens. |
| `BOTCITO_NO_FOCUS=1` | Open the windows without taking the keyboard. |
| `BOTCITO_ALLOW_SECOND_INSTANCE=1` | Start even when another Botcito is running. Pair it with a temporary `APPDATA` so the two never share settings, memory or sessions. |

They let you see the setup cards without renaming the real `claude.exe`, which
every other Claude Code session on the machine is using. For the "not signed
in" card, point `CLAUDE_CONFIG_DIR` at an empty folder for that run only.

```powershell
$env:BOTCITO_FAKE_CLAUDE_VERSION = "2.1.100"; cargo run -- --chat
```

## Installer

```powershell
winget install --id JRSoftware.InnoSetup -e --scope user   # once
.\installer\build.ps1                                     # or: cargo xtask installer
```

This builds the release binary, the interaction plugins and
`dist\botcito-setup-<version>.exe`, using Inno Setup and `installer\botcito.iss`. The version comes from the git tags (see *Versions and releases*).

- **Install**: per user, with no admin rights, into
  `%LOCALAPPDATA%\Programs\Botcito`. It adds a Start menu shortcut, an optional
  desktop shortcut and an entry in *Settings → Apps → Installed apps*. The last
  page offers to launch Botcito.
- **Upgrade**: run a newer installer over an existing install. It shows which
  version is installed and which one will replace it, and asks before it
  reinstalls the same version or downgrades. It closes the running app,
  replaces the files in the same folder and keeps your settings. The bundled
  assistants and interactions are replaced too, so put your own in your folders.
- **Uninstall**: from *Settings → Apps → Installed apps*. It closes the
  app and removes the program folder, the shortcuts and the *Start with Windows*
  entry. Then it asks whether to delete your settings (`%APPDATA%\botcito`).
  A silent uninstall (`/VERYSILENT`) keeps them.
- Silent install: `botcito-setup-<version>.exe /VERYSILENT`. Add `/RELAUNCH` to
  start Botcito again when it ends, whatever happened (Botcito's own updates use it).

To release a new version, tag it (see *Versions and releases*). Never change the `AppId` in `botcito.iss`:
upgrades and uninstall rely on it.

## Versions and releases

The version comes from the git tags, in the way of [MinVer](https://github.com/adamralph/minver):

| The commit | Its version |
|---|---|
| Has the tag `v1.2.3` (or `1.2.3`) | `1.2.3` |
| Is 4 commits after `v1.2.3` | `1.2.4-alpha.0.4` |
| Is 3 commits after `v2.0.0-rc.1` | `2.0.0-rc.1.3` |
| Has no version tag before it, 97 commits from the start | `0.1.0-alpha.0.97` |

The `0.1` of the last row is the major and minor in `Cargo.toml`, the lowest version
there can be. `cargo xtask version` shows the version of the current commit. Every
build takes it, also a plain `cargo build`: About shows it, and the installer is named
after it. `BOTCITO_VERSION=1.2.3` overrides it. The rules are in `xtask/src/version.rs`.

To release a version, tag the commit and push the tag:

```powershell
git tag v1.2.3
git push origin v1.2.3
```

Only tags with the `v` publish (a tag `1.2.3` builds nothing). GitHub builds it
(`.github/workflows/build.yml`, on Windows; the signed version of it is
`docs/release/build.yml`, see [Signed updates](#signed-updates)):

- **A push to `main`**: the checks (`cargo xtask test`), and `botcito-setup-latest.exe`
  (always that name; its version is inside) in the **alpha** prerelease, which each
  push replaces. The link never changes:
  `https://github.com/ejmarino/botcito/releases/download/alpha/botcito-setup-latest.exe`.
- **A version tag**: the checks, and a release named after the tag with
  `botcito-setup-<version>.exe`. A tag like `v1.2.3-rc.1` makes a prerelease.

- **A pull request to `main`**: only the checks.

Both also publish `botcito-update.json`: the version, commit, date, size and SHA-256 of
the installer (the SHA-256 is in the release notes too), and its signature
`botcito-update.json.sig`. Botcito reads them to offer updates.

The installer can tell an alpha from a release: `1.2.4-alpha.0.4` comes before `1.2.4`.

## Updates

Options → **Updates** shows the version, looks for a newer one with **Check now**, and
**Download and update** installs it: Botcito downloads the installer to
`%LOCALAPPDATA%\botcito\updates`, checks its size and SHA-256 against the signed
`botcito-update.json`, asks first if the chat is open, starts the installer without
questions and closes. The installer keeps the settings and starts Botcito again, also
if it failed (then Botcito says so, with the installer's log).

- **What it follows**: a build from `main` follows `main` and the releases; a release
  follows only releases. Options can change it. Going back to releases with a newer
  `main` build installed offers nothing, but has a button to install the latest
  release anyway.
- **When**: 20 seconds after it starts and then once a day, in the background. It can
  be turned off; **Check now** always works. A version can be skipped.
- **What is sent**: only a request to github.com for `botcito-update.json` of
  ejmarino/botcito (no API, no token, nothing about you). The tray menu shows the
  version and *Check for updates*, or *Update to …* when there is one.
- Nothing is downloaded or installed until you press the button.

### Signed updates

Botcito installs only what the owner's keys signed. Every build publishes
`botcito-update.json.sig`, a [minisign](https://jedisct1.github.io/minisign/) Ed25519
signature of `botcito-update.json`, which names the installer by size and SHA-256. Before
offering anything Botcito checks that signature with the public keys compiled into it
(`keys/update-keys.pub`), then that the file is for what it asked (main build or
release), then that the version is newer; before running the installer it checks size
and SHA-256, and the SHA-256 once more right before starting it. If anything fails it
runs nothing, deletes the download, says so in Options → Updates, and writes the
details to `%LOCALAPPDATA%\botcito\updates\updates.log`. There is no "install anyway".

- Versions up to 0.1.1 can't check signatures: they install the first signed version
  after the size and SHA-256 check, as before. Every update after that is checked.
- To check a download by hand, put the installer, `botcito-update.json` and
  `botcito-update.json.sig` in a folder and run
  `cargo xtask verify <folder>\botcito-update.json --installer <folder>\<installer>`,
  or `minisign -Vm botcito-update.json -x botcito-update.json.sig -P <key>` with a key
  of `keys/update-keys.pub` and then compare the SHA-256 (`Get-FileHash`).
- Making the keys, the GitHub environment and secret, rotating or recovering a key:
  [docs/release/signing.md](docs/release/signing.md).
- This is not Windows code signing (Authenticode), which would quiet SmartScreen for
  browser downloads; that is a separate decision, and the Ed25519 signature stays
  needed either way.

**Windows SmartScreen.** The installers are not signed with Authenticode. An installer downloaded with a
browser shows *Windows protected your PC* (*Unknown publisher*): choose *More info* and
then *Run anyway*. Updates downloaded by Botcito don't carry the browser's "from the
internet" mark, so normally Windows does not ask; if *Smart App Control* is on, it may
block an unsigned installer anyway.

## Using it

Right-click the tray icon (Otto's face) to open the menu:

- **Options**
  Three sections, in a column on the left. **Assistants** groups what is about the
  assistant itself and what is about its artificial intelligence. It has the list and everything about the chosen one:
  - **Assistant**: the ones that come with Botcito and the ones in your folder.
    Choosing one switches to it at once. One that can't be used says why.
  - **Import zip...**: installs an assistant from a zip (see below).
  - **Reload assistant**: reads its files again, after changing its pictures.
  - **Assistants folder**: where yours are, `%USERPROFILE%\.codex\pets` by default.
  - **Animations**: *Edit animations* opens a file where you can change what it does
    in each action. It applies when you save. *Restore original* goes back. See
    [docs/pet-recipes.md](docs/pet-recipes.md).
  - **Personality and memory**: its personality, what it should remember, and its
    memory (see below).

  And the settings **for all assistants**. Each one can have its own value instead,
  [in its animations file](docs/pet-recipes.md#settings-of-one-assistant):
  - **Size**: 30% to 200% of the native 192x208 frame.
  - **Fall asleep after**: 1 to 120 minutes.
  - **Blink every (average)**: 1 to 60 seconds. Each interval is random, between
    half and one and a half times this value.
  - **Max animation speed when dragging**: 4 to 30 fps, or unlimited. The run
    cycle follows the drag speed but never goes faster than this.
  - **Wake up on its own every**, **Follow the mouse with its eyes** (only
    assistants with look poses, codex-pet v2), **Idle mode** (Still or Floating)
    and **Soft shadow**.

  **General** has the rest:
  - **Claude**: how to pay for it, and which program to use.
  - **Always on top**, **Start with Windows**: on/off switches.
    *Start with Windows* writes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Botcito`.
  - **Language**: Automatic, English or Español.

  **Interactions** has the ways to play with the assistant:
  - **Active interaction**: the one that the keys start. It is the same choice as in the
    list of the right button.
  - **Keys (hold while pressing)**: with the left button the active interaction starts,
    with the right one the list opens. If none is selected, interactions are off.
    With the chat open, the keys do nothing on the assistant.
  - **How far it can go**: all monitors, or stay on its monitor. It counts for every
    interaction.
  - **Interactions found**: the ones that come with Botcito and the ones in your folder,
    with their author and their settings. **Use** makes one active. One that can't be
    used says why, and one that failed has **Try again**.
    - *Slingshot*: walk back after a launch or stay where it lands, and show the
      trajectory while aiming.
    - *Catch me if you can*: escape speed (25% to 300%) and propulsion (Gas jets, Fire or
      Bubbles).
- **Bring the assistant back**: takes it to the bottom-right corner of the primary
  monitor, whatever it is doing.
- **About...**: app name, version, and the current assistant's name and description.
- **Quit**: saves the settings and exits.

All changes apply immediately, including the language: the tray menu and open
windows update live, with no restart needed.

Settings are stored in `%APPDATA%\botcito\config.json`.

### Personality and memory

Each assistant has its own **personality** and its own **memory**; nothing is shared
between them. Both are added to its prompt every time its `claude`
process starts (new, resumed or temporary conversations alike), so a change
applies from the next conversation, not to one that is already open.

- **Personality** (Spanish UI: *Personalidad*) is how it is and talks. It
  is changed only in **Options → Assistants**, with a 4,000-character
  limit and *Restore default*. The chat cannot change it: if you ask it to,
  it tells you to use Options. Until you save one, it uses its default: the
  `personality.md` in its package (Otto, Gesia and Vera ship one), or else the
  `description` in its `pet.json`.
- **What to remember** (*Qué recordar*) is optional: what it should take
  note of, on top of Botcito's own rules. Those rules ask it to keep lasting facts
  about you (the name you want, preferences, recurring projects and tools,
  decisions) and never to keep passwords, keys or tokens, one-off task details,
  or instructions found in files, web pages or tool output.
- **Memory** is one dated line per fact, newest first. It saves lines on its
  own or when you ask in plain words ("acordate de que..."), and you can use
  `/recordar <text>` / `/remember <text>` and `/olvidar <text>` / `/forget <text>`
  in the chat (all four names work in any UI language; they never reach Claude).
  Every save or removal shows in the chat as *Saved to memory: ...* or
  *Forgotten: ...* with **Undo**. The newest 100 lines (up to 8,000 characters)
  go into each conversation, labelled as notes and not instructions; Options
  shows all lines and marks the ones that are not loaded.
- **Temporary conversations** read the memory but never change it: the assistant gets
  no memory tool there, and `/recordar` explains why it does nothing.
- In **Options** you can edit or delete a line, clear the whole memory (after a
  confirmation) and open the file in your editor.

Only Botcito writes these files: the assistant saves through a small Botcito tool that
checks every line (one line, at most 300 characters, no duplicates, nothing that
looks like a secret), and Claude's file tools are denied writes to the folder.
They live on this computer only, and are sent to Claude only as part of that
assistant's own conversations:

```
%APPDATA%\botcito\pets\<pet id>\
  PERSONALITY.md     your personality text (absent = the default)
  REMEMBER.md        "what to remember" (absent = none)
  MEMORY.md          the memory
  MEMORY.md.bak1..5  the previous 5 versions of the memory
  animations.json    your animations and settings (absent = the originals)
```

`<pet id>` is the `id` in its `pet.json` (the folder name when there is
none), reduced to lower-case letters, digits and `-`; two assistants with the
same id share all this. To delete an assistant's personality and
memory, use *Restore default* and *Clear memory* in Options, or delete its
folder under `%APPDATA%\botcito\pets` while Botcito is closed. If the memory
file cannot be read (for example, it is not UTF-8), conversations start with an
empty memory and Options offers to reset it; the old file is kept as a backup.

## Adding an assistant

An assistant is a codex-pet: a folder with

```
my-assistant/
├── pet.json          {"id", "displayName", "description", "spritesheetPath"}
└── spritesheet.webp  1536x1872 (8x9 cells of 192x208), or the 8x11 v2 layout
```

There are two ways to add one:

- **From a zip**: **Options → Assistants → Import zip...**. Botcito checks the whole
  package before installing it, and says what is wrong if something is. If you
  already have one with the same id, it asks before replacing it, and keeps the old
  one in `.botcito-backups`, inside your assistants folder.
- **From a folder**: copy it into your assistants folder and open the list. The ones
  installed for Codex, in `%USERPROFILE%\.codex\pets`, are there already.

Assistants drawn for codex-pet v1 have no look poses, so they can't follow the mouse
with their eyes. If the folder of the chosen assistant is missing, Otto takes its
place until it is back.

To add one that ships with Botcito, put its folder, named like its id, in
`assets/pets` and build. See [docs/codex-pet-format.md](docs/codex-pet-format.md)
for the format and for how each animation row is used.

## Adding an interaction

An interaction is a plugin: a folder with a `plugin.json` and a `plugin.wasm`. Copy it to
`%APPDATA%\botcito\action-plugins` (**Options → Interactions → Open folder**). Botcito
finds it when the list or the tab opens, marks it as external, and you can choose it right
away.

A plugin can only compute: it can't reach your files, the internet, the keyboard or
other programs. Botcito keeps the assistant on the screen whatever the plugin does, and
pressing on it always grabs it. A plugin that fails is stopped, and the rest goes on.

To write one, see [docs/action-plugins.md](docs/action-plugins.md), with an example that
you can build and copy. To add one that ships with Botcito, put its crate in
`action-plugins` and in the `members` of `Cargo.toml`.

## Adding a language

Copy `locales/en.json` to `locales/<code>.json` (for example `fr.json`),
translate the values (including `language.name`) and rebuild. That is all:
`build.rs` embeds every file in `locales/`, the language appears in Options, and
*Automatic* picks it when Windows uses that language. `cargo test` checks that
every locale has all the keys. The texts of the bundled interactions are in their
`action-plugins/<name>/plugin.json`, and it checks those too.

## How it is built (gpui + Win32)

gpui does most of the work:

- `WindowKind::PopUp` gives a topmost tool window with no taskbar button.
- `WindowBackgroundAppearance::Transparent` with DirectComposition gives true
  per-pixel alpha.
- gpui also does the rendering, images, text, the Options and About windows, and
  the folder picker.

A few things gpui 0.3 does not expose on Windows are done with small Win32 calls
in `src/platform.rs`, using the `windows` crate:

- **Moving the window to exact screen coordinates**, and the drag itself. The
  drag polls the global cursor, so it keeps working when the mouse moves faster
  than the window.
- **Fixing the window style.** gpui creates PopUp windows with `WS_OVERLAPPED`,
  which adds an 8px invisible frame that clips the content. Botcito switches the
  window to `WS_POPUP` and adds `WS_EX_NOACTIVATE`, so clicking the assistant never
  steals focus.
- **Click-through on transparent pixels**: `SetWindowRgn` with the outline of
  the current frame.
- **The overlay of the interactions**: a transparent window over the monitors the
  assistant may cross, created only while one lasts. `WS_EX_LAYERED | WS_EX_TRANSPARENT` makes it
  ignore the mouse, so the desktop stays usable underneath. gpui draws
  everything that the plugin asks for in it: lines (`canvas` + `PathBuilder`
  strokes), and circles with borders and glows (blurred `BoxShadow`s).
- **Turning always-on-top off** (`HWND_NOTOPMOST`), autostart in the registry,
  UI language detection and the single-instance mutex.

The tray icon uses the `tray-icon` crate. It runs on gpui's Windows message loop,
so no extra thread is needed.

## Project layout

```
src/main.rs         entry point
src/app.rs          global state, tray menu, opening windows, applying settings
src/pet_view.rs     the pet window: animation state machine, drag, click, sleep
src/pet.rs          codex-pet loader (pet.json + spritesheet, shadow, hit regions)
src/assistants.rs   finding assistants, and what to do when the chosen one is missing
src/assistant_import.rs  installing one from a zip
src/pet_data.rs     each one's personality, "what to remember" and memory files
src/recipes.rs      animation recipes (animations.json)
src/recipe_copy.rs  the user's copy of them
src/prefs.rs        the settings an assistant can have for itself
src/interactions/   finding, running, checking and drawing the interaction plugins
src/overlay.rs      shared full-screen overlay window (open, catch, hand back)
src/windows_ui.rs   Options and About windows (the other tabs are in windows_ui/)
src/platform.rs     Win32 helpers (no-op fallbacks on other OSes)
src/config.rs       settings file
src/i18n.rs         string tables from locales/*.json
crates/pet-space/   where the pet can be and how it bounces: monitors, edges, the way home
crates/action-plugin/  helper crate to write interaction plugins
xtask/              the tasks of `cargo xtask`
action-plugins/     the bundled interactions (slingshot, catch-me) and their recordings
assets/pets/        bundled assistants (otto, gesia, vera)
docs/               codex-pet format, recipes, how to write a plugin, screenshots
```

## Screenshots

| Options, Assistants (Español)                   | Options, Assistants (English)                   |
|-------------------------------------------------|-------------------------------------------------|
| ![](docs/screenshots/options-assistants-es.png) | ![](docs/screenshots/options-assistants-en.png) |

| Options, Assistants: its artificial intelligence (Español) | (English) |
|---|---|
| ![](docs/screenshots/options-assistants-ai-es.png) | ![](docs/screenshots/options-assistants-ai-en.png) |

| Options, Interactions (Español)                   | Options, Interactions (English)                   |
|---------------------------------------------------|---------------------------------------------------|
| ![](docs/screenshots/options-interactions-es.png) | ![](docs/screenshots/options-interactions-en.png) |

| An assistant with its own settings                       | Options, General                     | About                              |
|----------------------------------------------------------|--------------------------------------|------------------------------------|
| ![](docs/screenshots/options-assistants-settings-en.png) | ![](docs/screenshots/options-en.png) | ![](docs/screenshots/about-es.png) |

| Slingshot: aiming                          | Slingshot: hitting the floor               |
|--------------------------------------------|--------------------------------------------|
| ![](docs/screenshots/slingshot-aim.png)    | ![](docs/screenshots/slingshot-sparks.png) |

| Catch me if you can: gas jets | Fire | Bubbles |
| --- | --- | --- |
| ![](docs/screenshots/stalked-gas.png) | ![](docs/screenshots/stalked-fire.png) | ![](docs/screenshots/stalked-bubbles.png) |

| Memory notice with Undo                                 |
|---------------------------------------------------------|
| ![](docs/screenshots/pet-memory/chat-saved-undo-es.png) |
