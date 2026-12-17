# Botcito

A small desktop assistant for Windows, written in Rust with [gpui](https://gpui.rs)
(Zed's UI framework). Botcito floats above your windows and loads assistants in the
**codex-pet** format (the pets made for OpenAI Codex). It comes with **Otto** and **Gesia**.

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
- **Slingshot mode**: hold **Ctrl** (configurable: any combination of Ctrl, Alt,
  Shift and Win) and press the assistant. A slingshot appears where you clicked. Pull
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
- **Catch me if you can** (*Agarrame si podés*): hold **Alt** (configurable, like
  the slingshot's keys) and press the assistant. It takes off upwards at once and then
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

The build puts the bundled assistants in a `pets` folder next to `botcito.exe`, and
they go together: a `botcito.exe` copied alone only has Otto. Release builds do not
open a console window; debug builds (`cargo run`) do, which is handy for logs.

Only one Botcito runs at a time; launching it again does nothing. Optional flags:
`--options` and `--about` open those windows at startup.

Run the tests with `cargo test`. They check, among other things, the locale files and
the bundled assistants.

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
| `BOTCITO_THROW="x,y"` | Shortly after the start, pull the slingshot by that much (logical pixels) and let go. The time between drawn frames is printed when it lands. |
| `BOTCITO_CATCH="x,y"` | Shortly after the start, begin "Catch me if you can" with a pretend mouse at that offset (pixels) for 3 s. |
| `BOTCITO_BRING_BACK=ms` | Use the tray's "Bring the assistant back" that long after the start. |
| `BOTCITO_LAYOUT=file` | Pretend the monitors in this text file, read again all the time, so plugging and unplugging can be tried. One monitor per line, the primary first: `left top right bottom`, the same four for the area without the taskbar, and the scale (`1.5` is 150%). |
| `BOTCITO_OPTIONS` | Comma-separated steps when Options opens: `assistants` (that tab), `list` (open it), `edit` (make the animations copy, without an editor), `scroll=500`. |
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
  replaces the files in the same folder and keeps your settings. The bundled
  assistants are replaced too, so put your own in your assistants folder.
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
  Two tabs. **Assistants** has the list and everything about the chosen one:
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
  - **Slingshot (hold while pressing)**: the keys to hold. If none is selected,
    slingshot mode is off.
  - **After a launch**: walk back to the launch point, or stay where it lands.
  - **Reach of throws and escapes**: all monitors, or stay on its monitor.
  - **Show trajectory while aiming**: on/off.
  - **Catch me if you can (hold while pressing)**: the keys to hold. If none is
    selected, the mode is off. The slingshot and this mode can't share the same
    keys: a key that would repeat the other one's combination is dimmed.
  - **Escape speed**: 25% to 300%.
  - **Escape propulsion**: Gas jets, Fire or Bubbles.
  - **Always on top**, **Start with Windows**: on/off switches.
    *Start with Windows* writes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Botcito`.
  - **Language**: Automatic, English or Español.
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
  `personality.md` in its package (Otto and Gesia ship one), or else the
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
  window to `WS_POPUP` and adds `WS_EX_NOACTIVATE`, so clicking the assistant never
  steals focus.
- **Click-through on transparent pixels**: `SetWindowRgn` with the outline of
  the current frame.
- **The slingshot overlay**: a transparent window over the monitors it may cross,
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
src/assistants.rs   finding assistants, and what to do when the chosen one is missing
src/assistant_import.rs  installing one from a zip
src/pet_data.rs     each one's personality, "what to remember" and memory files
src/recipes.rs      animation recipes (animations.json)
src/recipe_copy.rs  the user's copy of them
src/prefs.rs        the settings an assistant can have for itself
src/monitors.rs     where the pet can be: valid positions, edges, the way home
src/flight.rs       moving and bouncing in an overlay, size per monitor
src/overlay.rs      shared full-screen overlay window (open, catch, hand back)
src/slingshot.rs    slingshot overlay: aiming, physics, smoke, sparks
src/stalked.rs      "Catch me if you can" overlay: escaping the mouse, gas/fire/bubbles
src/windows_ui.rs   Options and About windows (the Assistants tab is in windows_ui/)
src/platform.rs     Win32 helpers (no-op fallbacks on other OSes)
src/config.rs       settings file
src/i18n.rs         string tables from locales/*.json
assets/pets/         bundled assistants (otto, gesia)
docs/               codex-pet format notes and screenshots
```

## Screenshots

| Options, Assistants (Español)                   | Options, Assistants (English)                   |
|-------------------------------------------------|-------------------------------------------------|
| ![](docs/screenshots/options-assistants-es.png) | ![](docs/screenshots/options-assistants-en.png) |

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
