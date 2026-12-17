# Botcito

A small desktop pet for Windows, written in Rust with [gpui](https://gpui.rs)
(Zed's UI framework). Botcito floats above your windows and loads pets in the
**codex-pet** format (the pets made for OpenAI Codex). It ships with **Otto** and **Gesia**.

![Otto waving](docs/screenshots/waving.png) ![Otto being dragged left](docs/screenshots/dragging-left.png) ![Otto sleeping](docs/screenshots/sleeping.png)

## Features

- Borderless, transparent, always-on-top window with no taskbar button. Only the
  pet is visible, and clicks on transparent pixels go through to the window below.
- Starts in the bottom-right corner, above the taskbar. Drag it anywhere; the
  position is remembered between runs.
- Blinks at random intervals around a configurable average (5 s by default).
- Falls asleep after a configurable time without interaction (2 minutes by
  default), with floating "z"s. Click it to wake it up; click it while awake and
  it waves.
- While you drag it, it runs facing the direction of the drag. The run cycle
  speeds up or slows down with the drag speed. It goes back to idle when you
  release it. You can cap the frame rate of that animation (12 fps by default), so
  pets that look odd when they run too fast stay smooth.
- **Slingshot mode**: hold **Ctrl** (configurable: any combination of Ctrl, Alt,
  Shift and Win) and press the pet. A slingshot appears where you clicked. Pull
  back and the rubber bands stretch, and a dotted line previews the trajectory
  (optional). Letting go of the keys before the mouse cancels the shot.
  Let go and the pet is launched; in the air it faces the direction it is
  flying and flails its arms and legs that way. The speed depends on how far you pulled and on
  the pet's estimated mass: bigger pets and bigger sizes are heavier. It leaves a
  smoke trail, falls with gravity and bounces off the screen edges, throwing
  sparks and a shock ring when it hits them hard. Once it stops on the floor it
  gets up and walks back to the point where you released it, or stays where it
  landed (configurable).
  A very short pull cancels the shot. You can catch it at any moment while it
  is in the air: press on it and it stops falling and follows the mouse like a
  normal drag.
- **Stalked mode**: click the pet 10 times in a row (configurable) and it gets
  annoyed: it waves at you, an exclamation mark pops up, and then it runs from the
  mouse. It tries to stay 10% of the screen width away from the cursor. The
  closer the cursor gets, the harder it thrusts away, with speed growing
  exponentially towards its centre. Screen edges repel it, so it curves along
  them instead of getting cornered. There is no gravity but there is inertia:
  it shoots off fast and brakes slowly and calmly once it is safe. Its
  propulsion shows as a rocket flame sized by the thrust, or as a stream of
  bubbles (configurable). The mode ends when it has calmly stopped, or when you
  manage to grab it.
- Idle mode: *Still*, or *Floating*, where it slowly bobs up and down as if
  hovering in the air while its shadow stays on the ground.
- Soft drop shadow (can be turned off).
- System tray icon with **Options**, **About...** and **Quit**.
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
  `rust-toolchain.toml`, with its components and the MSVC target.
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
cargo build --release
.\target\release\botcito.exe
```

`.\scripts\build.ps1` does it all in one go: `setup.ps1 -Check`, the release
build and the installer (`-NoInstaller` to skip it).

`rust-toolchain.toml` pins Rust **1.100.1**, and rustup installs it
automatically the first time. gpui 0.3.0 does not compile on 1.99. All direct
dependencies use exact versions, and `Cargo.lock` is committed, so builds are
reproducible.

The release binary is self-contained, with Otto and Gesia embedded. Release builds do not
open a console window; debug builds (`cargo run`) do, which is handy for logs.

Only one Botcito runs at a time; launching it again does nothing. Optional flags:
`--options` and `--about` open those windows at startup.

Run the tests with `cargo test`. They check the locale files and the codex-pet
layout of the bundled pets.

### Testing the chat (debug builds only)

`--chat` opens the chat window at startup. These environment variables only
work in debug builds; release builds ignore them:

| Variable | Effect |
|---|---|
| `BOTCITO_CHAT_STUB=1` | Use the offline stand-in instead of Claude Code (canned replies). |
| `BOTCITO_CLAUDE_PATH` | Use this program instead of the installed `claude`. A path that does not exist shows the "Claude Code is not installed" card. |
| `BOTCITO_FAKE_CLAUDE_VERSION` | Pretend `claude --version` printed this, e.g. `2.1.100` shows the "needs an update" card. |
| `BOTCITO_CHAT_SEND` | Send this message as soon as the chat opens (scripted UI tests and screenshots). |
| `BOTCITO_CHAT_DRAFT` | Start with this text in the input, e.g. `/con` to show the command list. |
| `BOTCITO_CHAT_ACTIONS` | Comma-separated actions run when the chat opens: `new`, `temporary`, `history` (open the list), `terminal` (Continue in terminal). |
| `BOTCITO_SLOWMO=8` | Stretch the chat window's open and close transitions. |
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
.\installer\build.ps1
```

This builds the release binary and `dist\botcito-setup-<version>.exe`, using
Inno Setup and `installer\botcito.iss`. The version comes from `Cargo.toml`.

- **Install**: per user, with no admin rights, into
  `%LOCALAPPDATA%\Programs\Botcito`. It adds a Start menu shortcut, an optional
  desktop shortcut and an entry in *Settings → Apps → Installed apps*. The last
  page offers to launch Botcito.
- **Upgrade**: run a newer installer over an existing install. It shows which
  version is installed and which one will replace it, and asks before it
  reinstalls the same version or downgrades. It closes the running app,
  replaces the files in the same folder and keeps your settings.
- **Uninstall**: from *Settings → Apps → Installed apps*. It closes the
  app and removes the program folder, the shortcuts and the *Start with Windows*
  entry. Then it asks whether to delete your settings (`%APPDATA%\botcito`).
  A silent uninstall (`/VERYSILENT`) keeps them.
- Silent install: `botcito-setup-<version>.exe /VERYSILENT`.

To release a new version, bump `version` in `Cargo.toml` and run
`installer\build.ps1` again. Never change the `AppId` in `botcito.iss`:
upgrades and uninstall rely on it.

## Using it

Right-click the tray icon (Otto's face) to open the menu:

- **Options**
  - **Pet**: *Choose folder...* loads any codex-pet folder; *Use Otto* and *Use Gesia* switch
    to one of the bundled pets.
  - **Size**: 30% to 200% of the native 192x208 frame.
  - **Fall asleep after**: 1 to 120 minutes.
  - **Blink every (average)**: 1 to 60 seconds. Each interval is random, between
    half and one and a half times this value.
  - **Max animation speed when dragging**: 4 to 30 fps, or unlimited. The run
    cycle follows the drag speed but never goes faster than this.
  - **Slingshot (hold while pressing)**: the keys to hold. If none is selected,
    slingshot mode is off.
  - **After a launch**: walk back to the launch point, or stay where it lands.
  - **Show trajectory while aiming**: on/off.
  - **Annoyed after (clicks in a row)**: 3 to 30 clicks, or Off.
  - **Escape speed**: 25% to 300%.
  - **Propulsion**: Fire or Bubbles.
  - **Idle mode**: Still or Floating.
  - **Always on top**, **Soft shadow**, **Start with Windows**: on/off switches.
    *Start with Windows* writes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Botcito`.
  - **Language**: Automatic, English or Español.
- **About...**: app name, version, and the current pet's name and description.
- **Quit**: saves the settings and exits.

All changes apply immediately, including the language: the tray menu and open
windows update live, with no restart needed.

Settings are stored in `%APPDATA%\botcito\config.json`.

## Loading another codex-pet

A codex-pet is a folder with:

```
my-pet/
├── pet.json          {"id", "displayName", "description", "spritesheetPath"}
└── spritesheet.webp  1536x1872 (8x9 cells of 192x208), or the 8x11 v2 layout
```

Pets installed for Codex live in `%USERPROFILE%\.codex\pets\<name>`. In
**Options → Choose folder...**, pick the folder that contains `pet.json`. If the
folder is not a valid pet, Options shows the reason and the current pet stays.
See [docs/codex-pet-format.md](docs/codex-pet-format.md) for the format and for
how each animation row is used.

## Adding a language

Copy `locales/en.json` to `locales/<code>.json` (for example `fr.json`),
translate the values (including `language.name`) and rebuild. That is all:
`build.rs` embeds every file in `locales/`, the language appears in Options, and
*Automatic* picks it when Windows uses that language. `cargo test` checks that
every locale has all the keys.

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
  window to `WS_POPUP` and adds `WS_EX_NOACTIVATE`, so clicking the pet never
  steals focus.
- **Click-through on transparent pixels**: `SetWindowRgn` with the outline of
  the current frame.
- **The slingshot overlay**: a transparent window over the monitor's work area,
  created only while a shot lasts. `WS_EX_LAYERED | WS_EX_TRANSPARENT` makes it
  ignore the mouse, so the desktop stays usable underneath. gpui draws
  everything in it: the fork and rubber bands (`canvas` + `PathBuilder`
  strokes), the trajectory dots, the smoke (blurred `BoxShadow`s), the sparks
  and the shock rings.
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
src/overlay.rs      shared full-screen overlay window (open, catch, hand back)
src/slingshot.rs    slingshot overlay: aiming, physics, smoke, sparks
src/stalked.rs      stalked mode overlay: escaping the mouse, fire/bubbles
src/windows_ui.rs   Options and About windows
src/platform.rs     Win32 helpers (no-op fallbacks on other OSes)
src/config.rs       settings file
src/i18n.rs         string tables from locales/*.json
assets/pets/         bundled pets (otto, gesia)
docs/               codex-pet format notes and screenshots
```

## Screenshots

| Options (Español)                       | Options (English)                       | About                                |
|-----------------------------------------|-----------------------------------------|--------------------------------------|
| ![](docs/screenshots/options-es.png)    | ![](docs/screenshots/options-en.png)    | ![](docs/screenshots/about-es.png)   |

| Slingshot: aiming                          | Slingshot: hitting the floor               |
|--------------------------------------------|--------------------------------------------|
| ![](docs/screenshots/slingshot-aim.png)    | ![](docs/screenshots/slingshot-sparks.png) |

| Stalked mode: fire                          | Stalked mode: bubbles                          |
|---------------------------------------------|------------------------------------------------|
| ![](docs/screenshots/stalked-fire.png)      | ![](docs/screenshots/stalked-bubbles.png)      |
