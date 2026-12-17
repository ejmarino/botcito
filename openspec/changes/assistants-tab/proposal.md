# Proposal

## Why

Choosing a pet, its personality and its memory are mixed with every other setting in one long Options page. Otto and Gesia have their own buttons and live inside the program, so they look special, and tuning animations means finding and copying a file by hand. The owner wants pets to be called "asistentes", to have their own tab, and to be all alike: the bundled ones just come with the app.

This is the first of two independent changes. `interaction-plugins` goes second because it adds its own tab to the tabs made here. I found no reason to reverse the order.

## How it works today

| Part | Today |
|------|-------|
| Options | One scrolling page, no tabs |
| Bundled pets | Otto and Gesia are compiled into `botcito.exe` from `assets/pets`, in a hand-written list in `src/pet.rs`. Each one has its "Use Otto" / "Use Gesia" button |
| Other pets | "Choose folder..." picks the folder of one pet. Botcito does not look in `%USERPROFILE%\.codex\pets` by itself, so there is no list |
| Settings | `bundled_pet` (an id) and `pet_dir` (the folder of one pet; when set, it wins) |
| A pet that fails to load at startup | Otto or the last bundled pet is shown, and the choice of the other pet is dropped and lost at the next save |
| User data | `%APPDATA%\botcito\pets\<id>\` holds `PERSONALITY.md`, `REMEMBER.md`, `MEMORY.md` with 5 backups, and an optional `animations.json` that the user has to create by hand. Botcito only reads that last one. Two pets with the same id share the folder |
| Animations | For each action, the first valid recipe wins: the user's file, the pet's own file, Botcito's built-in default. "Reload pet" applies changes |
| Personality and memory | A section of Options with its own buttons to pick the pet: the bundled ones plus the current one |
| Treated as special | The list in `src/pet.rs`, the two buttons, "(bundled)" instead of a folder, and the list of the personality section. The slingshot also uses Otto's size as the unit of mass, which is only a number and stays |

## What Changes

- **Tabs in Options**: "General" and "Asistentes" ("Assistants").
- **One list** with the assistants that come with the app and those in the user's folder, `%USERPROFILE%\.codex\pets` by default and changeable. The "Use Otto" and "Use Gesia" buttons go away.
- **Import zip...** replaces "Choose folder...". Botcito checks the whole package (`pet.json`, the spritesheet, codex-pet v1 or v2) before it installs it in the user's folder, in the list and selected. An assistant with the same id is only replaced after asking, and the old one is kept.
- **Bundled assistants are ordinary folders** in `pets`, next to `botcito.exe`, loaded by the same code as any other. Adding one means adding a folder to `assets/pets`.
- **Edit animations**: opens the user's `animations.json` with the program Windows has for `.json` files. If there is none yet, Botcito first makes a full copy of the assistant's own file, or of the defaults when it ships without one. The original is never written.
- **Only real edits override**: actions the user did not change keep following the original, so later improvements still arrive.
- **Restore original**: asks first, and keeps the user's edits as a backup.
- **An assistant can have its own settings**: size, sleep, blinking and the other shared settings can be set in the same `animations.json`, next to the actions. What the file does not set keeps the value in Options.
- **Changes apply on save**, with no button. Problems in the file are listed in the tab, in the user's language.
- **v1 assistants don't follow the mouse**: they have no look poses. The tab shows that setting as not available, says why, and does not change the saved value.
- **A missing assistant is not forgotten**: the choice is kept and comes back with the folder.
- **"Asistente" / "Assistant"** in every visible text.

## What moves and what stays

| Tab | Settings |
|-----|----------|
| Asistentes, for the chosen one | The list, importing a zip, the assistants folder, animations (edit, restore, problems), reload, personality, what to remember, memory |
| Asistentes, "For all assistants" | Size, fall asleep after, wake up on its own, follow the mouse with its eyes, blink every, idle mode, maximum animation speed when dragging, soft shadow |
| General | Claude, always on top, start with Windows, theme, language, and the slingshot and "Agarrame si podés" settings until `interaction-plugins` moves them |

The "for all" settings are the general value, for every assistant that does not say otherwise in its `animations.json`. A setting that comes from a file shows its real value and where it comes from, and can't be changed in the tab.

## Names

Only visible text changes: Options, About, the tray, messages, the README, and the base text that tells Claude what it is ("a small desktop assistant"). Code names, the settings keys, the `pets` folders, `pet.json` and the words "codex-pet" stay. They belong to Codex's format or to files users already have, and renaming them would gain nothing visible and could lose data.

## Existing users

`bundled_pet` and `pet_dir` keep their names and meaning, so the same assistant is selected after updating, and an older Botcito can still read the file. A pet chosen from some other folder stays in the list while it is selected. Personality and memory do not move. An `animations.json` the user made by hand keeps working exactly as today, and the settings can be added to it by hand.

## Capabilities

### New Capabilities
- `assistant-selection`: the tab, the list, where assistants come from, duplicates, broken and missing ones, and the visible name.
- `assistant-import`: importing a zip, what is checked, replacing, and keeping the old one.
- `assistant-own-settings`: the settings of `animations.json`, which source wins, and how the tab shows it.
- `assistant-animation-editing`: editing, what the user's file overrides, restoring, applying on save and showing problems.

### Modified Capabilities
<!-- None: openspec/specs/ is empty. This change replaces these requirements of the open change `pet-animation-recipes`: "Optional recipe file" (Botcito now creates the user's file when asked), "Layering" (actions left as in the copy follow the original) and "Reload pet" (saving is enough). -->

## Impact

- `src/pet.rs`, `src/recipes.rs`, `src/app.rs`, `src/config.rs` (one new field), `src/windows_ui.rs` and `src/windows_ui/pet_section.rs`, `src/pet_view.rs` and `src/chat/mod.rs` (new recipes without reloading the pictures), `src/platform.rs` (open a file and know if it failed).
- New `src/assistants.rs` (finding assistants), `src/assistant_import.rs` (the zip), `src/recipe_copy.rs` (the user's copy) and `src/prefs.rs` (the settings in use).
- `build.rs` puts the `pets` folder next to the built program. `installer/botcito.iss` installs it.
- `botcito.exe` alone no longer carries every assistant: it needs the `pets` folder beside it. It keeps one built-in copy of the default assistant so there is always something on the screen.
- Locale files, `README.md`, `PRODUCT.md`, `docs/pet-recipes.md`, `docs/codex-pet-format.md`.
- One new crate: `zip`, only with its deflate support (design D13).

## Non-goals

- Changing an assistant's own settings from the tab. They are edited in the file.
- Deleting or downloading assistants from Botcito, and packing them into a zip.
- A visual editor for animations.
- Watching folders all the time.
