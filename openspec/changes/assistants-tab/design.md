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
| The chosen folder is itself one assistant | Refused with a line that asks for the folder that contains it |
| Chosen earlier with "Choose folder...", outside both folders | Listed as "another folder" while it is selected |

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
`recipe_copy::ensure(data_dir, original) -> PathBuf`. The original is the assistant's own `animations.json` byte for byte, or, if it has none, a file written from the built-in defaults for that spritesheet with one action per line like the bundled ones. If its own file is broken, the copy comes from the defaults and the tab says so. The base is written first, then the file, both through `pet_data::replace_file` with the assistant's lock. Nothing is ever written outside `%APPDATA%\botcito\pets\<id>`.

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

## Risks / Trade-offs

- [`botcito.exe` copied alone loses Gesia] → README says so. The built-in default still shows.
- [A bundled assistant can be edited by hand in the program folder] → the next update replaces it. The README points to the user's folder and to "Edit animations".
- [An editor saves in two steps and Botcito reads half a file] → two equal looks, and a broken read only lasts until the next save.
- [Two assistants with the same id and different pictures share one animation file] → frames that don't exist are rejected with a warning, as today. The tab says that they share it.
- [The text for Claude changes from "pet" to "assistant"] → one sentence. Personality and memory are not affected.

## Migration Plan

Nothing to convert. Going back to the previous version works: it ignores `assistants_dir` and `animations.base.json`, and treats the whole copy as the user's.

## Open Questions

1. **"Choose folder..." for a single assistant goes away.** The owner described one list with two folders. An assistant kept somewhere else has to be moved to the folder, or the folder setting pointed there. Recommendation: remove it. The alternative is to keep it as "Add another folder...".
2. **Shared settings stay shared.** Size, sleep, blink and the others move to the tab but have one value for all assistants. Recommendation: leave it so now. One value per assistant can come later without undoing anything.
