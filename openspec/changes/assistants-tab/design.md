# Design

## Context

See `proposal.md` for how it works today and what changes. Facts from the code that shape this design:

- `Pet::load_dir` already loads any folder, and the bundled files have the same shape as a folder. Only their storage is different.
- `AppState.pet` is an `Rc<Pet>` that holds the pictures and the recipes together. The pet window, the open chat and a running overlay each keep their own reference. An open chat keeps the pet it was opened with.
- `cx.open_with_system` (gpui) calls `ShellExecuteW` and only logs an error. The user would see nothing when no program opens `.json`.
- Recipe warnings and pet loading errors are English texts written in the code, not in the locale files.
- `pet_data.rs` already has safe writes through a temporary file, backups in rotation and one lock per pet.

## Goals / Non-Goals

**Goals:**
- One way to find and load an assistant, wherever it comes from.
- The user edits a complete file without losing later improvements to the original.
- No change of selection, personality, memory or existing recipe files on update.

**Non-Goals:** see `proposal.md`.

## Decisions

### D1. Bundled assistants in a real folder
`app_dir()\pets`, next to `botcito.exe`. The owner asked for an internal folder, and it makes bundled assistants really the same as the others. `build.rs` copies `assets/pets` to `target\<profile>\pets`, so `cargo run` and `cargo build --release` keep working without extra steps. The installer copies the folder, deleting the old one first so that an assistant dropped from a later version does not linger.

*Alternative*: keep them compiled in and have `build.rs` write the list. It keeps the program in one file, but leaves two loading paths, and `interaction-plugins` needs a folder next to the program anyway.

If nothing can be loaded, the program uses its built-in copy of the default assistant. It is not in the list. It exists only because Botcito without an assistant has nothing to show or click.

### D2. Finding assistants: `src/assistants.rs`
```
Entry { source: Bundled | UserFolder | Elsewhere, dir, id, name, problem: Option<Problem> }
scan(bundled_dir, user_dir, selected) -> Vec<Entry>
```
`scan` looks at the direct subfolders that have a `pet.json`, reads only that file and checks that the spritesheet exists. It does not decode pictures. It runs in the background, because the folder can be on a slow or missing network drive. Order: bundled first with the default one at the top, then the user's, by name.

It runs when Options opens, each time the list is opened, when the folder setting changes, and with "Reload". There is no constant watching.

| Case | Result |
|------|--------|
| User folder missing or empty | Only bundled assistants, and a line that says which folder was looked at |
| Same id in both places, or twice in the user folder | Both are listed, with where they come from and the folder name. Choosing is by folder, so there is no doubt about which one runs. A line says that they share personality, memory and animation edits, which is how ids work today |
| `pet.json` not valid, or no spritesheet | Listed dimmed with the reason, and can't be chosen |
| Fails only when its pictures are read | The current assistant stays, and the reason is shown |
| The folder chosen as assistants folder is itself one assistant | Refused with a line that asks for the folder that contains it |
| Chosen earlier with the old "Choose folder...", outside both folders | Listed as "another folder" while it is selected |

### D3. Settings
`assistants_dir: Option<PathBuf>`, where `None` is `%USERPROFILE%\.codex\pets`, resolved each time. `bundled_pet` and `pet_dir` stay as they are: `pet_dir` empty means the bundled one with that id, and otherwise it is the folder of the selected assistant. So there is nothing to migrate.

### D4. The selected assistant is missing
Deleting the folder of the running assistant changes nothing at that moment, because its pictures are in memory. At startup, or with "Reload", the default assistant takes its place, the tab says which one is missing, and **the settings are not touched**. Today they are. The next scan or start that finds it again goes back to it. Choosing another one in the list ends the wait. While the default assistant stands in, it uses its own personality and memory.

### D5. The tab is about the selected assistant
The personality section loses its own picker: the list at the top decides. To edit Gesia's texts the user selects Gesia. Personality texts that were typed but not saved are kept per assistant until Options closes, so switching does not lose them. Today they are lost.

### D6. What the user's file overrides
The owner wants a complete copy to edit. With today's rule, every action in that copy would win forever, also the ones nobody touched.

| Option | The user sees every action | Later improvements arrive | Cost |
|--------|------|------|------|
| Full copy, today's rule | Yes | No, never again for that assistant | None |
| File with only the differences | No, it starts empty | Yes | The user has to copy actions by hand |
| **Full copy, plus a note of what the original was** | Yes | Yes, for actions left alone | One more small file |

Recommended: the third one. When Botcito makes the copy it also writes `animations.base.json`, the original as it was then. An action counts as the user's only if its value in `animations.json` is different from the one in the base (compared as JSON, so spacing does not matter). Every other action uses the original of today.

- No base file (a file made by hand, before this change): every action in it is the user's, as today.
- The user's file is identical to the base and the original has changed: both are replaced by the new original when the user presses Edit, so they start from the current values.
- The user changed something and the original changed too: the file is not touched. The tab says that actions left as they were follow the new original, whatever the old copy shows.
- A value can't be pinned by leaving it equal to the copy. It has to be changed.

`chat_attentive` follows `chat_typing` when nobody defined it. Actions that do not count as the user's do not count as defined by the user there either.

### D7. Creating the copy
`recipe_copy::ensure(data_dir, original) -> PathBuf`. The original is the assistant's own `animations.json`. Botcito writes the copy in the style of the bundled files, one action per line, with the same values. It adds the actions the assistant does not define, with the recipe in use today, and the settings of D14, so the user sees everything that can be changed. If the assistant ships without a file, or with a broken one, the copy comes from the defaults for its spritesheet, and in the second case the tab says so.

*Alternative*: a byte-for-byte copy. It would not show the settings, nor the actions that the assistant leaves out. The base is written first, then the file, both through `pet_data::replace_file` with the assistant's lock. Nothing is ever written outside `%APPDATA%\botcito\pets\<id>`.

### D8. Opening the file
`platform::open_file(path) -> Result` uses `ShellExecuteExW`. If no program is associated, it shows Windows' own "Open with" dialog. If that fails too, the tab shows the error. The path is always shown, with an "Open folder" button, which also helps when `.json` belongs to a program that can only view. The memory's "Open file" button uses the same function.

### D9. Applying on save
While an assistant is active, Botcito looks once a second, in the background, at the date and size of its user file. When they changed and two looks agree, it reads the file again. Only the recipes are replaced: the pictures are kept, the pet does not wave, and the position and the conversation are not touched. For this, `Pet` keeps its pictures behind an `Rc`, so a new `Pet` with other recipes is cheap. The open chat takes it if it has the same assistant. A running slingshot or escape keeps the old ones until it ends.

*Alternative*: only the reload button. It works today, but the user has to go back and forth for every small timing change. "Reload" stays, for changes to the assistant's folder.

### D10. Problems in the file
The rules do not change: a broken file is skipped whole, and a wrong action is skipped alone, so the original is used until the user fixes it. Warnings become typed values (file, action, problem, details) that are turned into text with the locale files, and so do the loading errors of a pet. Broken JSON shows the line and the column. The list goes under the animation buttons and updates with each save.

### D11. Restore original
Only enabled when there is a user file. The button turns into "Restore the original animations? Your changes are kept in a backup" with confirm and cancel, like "Clear memory". Then the file is moved to `animations.json.bak1` (5 are kept), the base is deleted and the original applies at once.

### D12. Tabs
`OptionsView` gets a `tab` field and a row of tabs under the title. Each tab keeps its own scroll. Options opens on General and remembers the tab while Botcito runs. The list is a small drop-down for Options, with scroll and keyboard. The window keeps its size.

### D13. Importing a zip: `src/assistant_import.rs`
```
prepare(zip, user_dir) -> Result<Prepared, ImportError>               reads and checks, writes nothing
install(prepared, user_dir, replace) -> Result<PathBuf, ImportError>
```
Both run in the background. The zip is read into memory once, so what was checked is what gets written.

**Finding the files.** Names are read with `\` as `/`. There must be exactly one `pet.json`, at any depth (macOS' `__MACOSX` folder does not count). None, or more than one, is refused: with two assistants in a zip there is no good guess, and the message says so. The spritesheet is looked up next to it, with the `spritesheetPath` of `pet.json` or else `spritesheet.webp`. An `animations.json` next to it is optional. Nothing else is taken, not even a `personality.md`: that text goes to Claude, and it should not arrive unseen inside a zip.

**What is checked.**

| Check | Rule |
|-------|------|
| Zip file | Up to 32 MB and 2000 entries. With a password, or with a compression other than deflate: refused |
| `pet.json` | Up to 64 KB, valid, with an `id`. A `spriteVersionNumber` other than 1 or 2: refused |
| `spritesheetPath` | Relative, no `..`, no drive, only names that Windows accepts, ending in `.webp` or `.png` |
| Spritesheet | Up to 20 MB expanded. Its size is read before decoding it, and must be exactly 1536 x 1872 (v1) or 1536 x 2288 (v2). Each of the 9 standard rows has at least one frame. In v2, the 16 look poses are drawn |
| `animations.json` | Up to 256 KB. A mistake in its contents never stops an assistant, so it is not checked here. The tab lists it |

Sizes are counted while reading, not taken from what the zip says. As today, the picture decides the version: a `pet.json` that says 2 with a v1 picture is a v1 assistant.

**Where it goes.** The folder name is the id reduced to `a-z`, `0-9` and `-`, as the data folder already does, up to 64 characters. Names that Windows reserves (`con`, `nul`, `com1`...) get `-pet` added. The only name from the zip that is used is the checked `spritesheetPath`.

The files go to `.botcito-import-<random>` inside the assistants folder, and that folder is renamed at the end. It is the same disk, so there is never half an assistant in the list, and any failure deletes it.

**Replacing.** The question appears if the user's folder has an assistant with that id, in any subfolder, or a folder with that name. It names the folder. With yes, the old folder is moved to `.botcito-backups\<folder>-<date>` inside the assistants folder, and the new one takes its place. If the second move fails, the first is undone. Botcito never deletes those backups: they may hold the user's own drawings. The list ignores folders that start with a dot. If several folders have that id, only one is replaced: the one with the final name, or else the first. The rest stay as duplicates (D2).

An id that only a bundled assistant has does not ask: nothing is replaced, and both are listed as any duplicate.

**Crate.** `zip` 9.9.0, only with deflate through `flate2` and `zlib-rs`. Both are already in the build because of PNG and SVG. *Alternative*: reading the format by hand over `flate2`. It is about 150 lines, but they would be new code that reads files from strangers.

### D14. Settings of one assistant
They go in `animations.json`, next to `actions`, as the owner proposed: one file to edit, one copy, one button to restore, and an assistant can ship with its own values.

```json
"settings": {
  "_help": ["null: the value in Options is used...", "size: 30 to 200 (%)", "..."],
  "size": null,
  "sleep_after_minutes": null,
  "auto_wake_minutes": null,
  "follow_mouse": null,
  "blink_every_seconds": null,
  "idle_mode": null,
  "drag_max_fps": null,
  "shadow": null
}
```

| Setting | Values |
|---------|--------|
| `size` | 30 to 200, in % |
| `sleep_after_minutes` | 1 to 120 |
| `auto_wake_minutes` | 0 (off), 5, 10, 15, 20, 30, 45 or 60 |
| `follow_mouse` | `true` or `false` |
| `blink_every_seconds` | 1 to 60 |
| `idle_mode` | `"still"` or `"floating"` |
| `drag_max_fps` | 4, 6, 8, 10, 12, 15, 20, 24, 30, or 0 (no limit) |
| `shadow` | `true` or `false` |

They are the values that Options allows, in the units it shows, and the limits are the same constants.

**Which one wins.** For each setting alone: the user's file, the assistant's file, Options. Missing, `null` or wrong goes on to the next.

**Nothing pinned by accident.** In the copy each setting is `null`, or the assistant's own value if it ships one. Today's values in Options are never written there. The assistant's own value follows the rule of D6: if it is equal to the base it was not edited, and a later version of the assistant can change it.

**Help in the file.** JSON has no comments. `_help` is a list of lines, one for each setting with its values, in the language of the UI when the copy is made. Botcito ignores names that start with `_` inside `settings`.

**`actions` becomes optional**, so that a file can have only settings.

**In the program.** `Prefs` holds the eight values. `AppState::prefs()` takes the ones in Options and puts those of the file on top, and it is the only thing that the pet window, the chat and the overlays read.

**In the tab.** A setting that comes from a file shows the value in use, dimmed, with a line that says whose file it is. Its control does nothing. The general value stays saved for the other assistants.

**Changing size on the screen.** The pet window already keeps the feet in place and stays visible when the size changes in Options, and the file uses the same path. With the chat open, the chat fits itself again around the new size, as it does on a monitor with another scale. While the assistant is dragged, thrown, escaping or walking home, the change waits until it ends.

### D15. v1 assistants and the mouse
This is already how it works for every v1 assistant: the gaze only runs with the 16 look poses, and the picture decides. Only the tab changes: the setting appears off and dimmed, with the reason. The saved value is not touched, so it works again with the next v2 assistant.

## Risks / Trade-offs

- [`botcito.exe` copied alone loses Gesia] → README says so. The built-in default still shows.
- [A bundled assistant can be edited by hand in the program folder] → the next update replaces it. The README points to the user's folder and to "Edit animations".
- [An editor saves in two steps and Botcito reads half a file] → two equal looks, and a broken read only lasts until the next save.
- [Two assistants with the same id and different pictures share one animation file] → frames that don't exist are rejected with a warning, as today. The tab says that they share it.
- [Every replaced assistant is kept and takes space] → about 2 MB each, only after a yes, and the tab says where it is.
- [A zip made to hurt] → limits while reading, one place to write, names that don't come from the zip, and a picture that must decode.
- [Someone sets a size in the file and forgets] → the tab says where the value comes from.
- [The text for Claude changes from "pet" to "assistant"] → one sentence. Personality and memory are not affected.

## Migration Plan

Nothing to convert. Going back to the previous version works: it ignores `assistants_dir`, `animations.base.json` and the settings in the file (with a warning), and treats the whole copy as the user's.

## Answered by the owner

1. "Choose folder..." becomes importing a zip (D13).
2. The shared settings can also be set for each assistant, in its `animations.json` (D14). Options keeps the general value.
