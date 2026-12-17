# Tasks

Approved by the owner, with "Choose folder..." replaced by importing a zip, and the shared settings also per assistant. All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never close the owner's Botcito, touch `E:\Development\botcito\target`, or test with the real `%APPDATA%\botcito` or `%USERPROFILE%\.codex`. Do not merge into main without approval.

## 1. Bundled assistants as folders

- [x] 1.1 `build.rs` copies `assets/pets` to the `pets` folder next to the built program (design D1). Verify: after a debug and a release build the folder is there with every assistant, and a second build does not copy again if nothing changed.
- [x] 1.2 Load bundled assistants from that folder with `Pet::load_dir`, remove the list in `src/pet.rs`, and keep the built-in copy of the default one as the last resort. Verify: the existing bundled-pet tests pass over every folder in `assets/pets`, each folder name equals its id, and with the folder renamed Botcito still shows the default assistant.
- [x] 1.3 Installer: install the `pets` folder and delete the old one first. Verify: build the installer and see both folders in it. It can't be run here: it closes every `botcito.exe` and shares its registry entries with the owner's installation. Installing it is on the manual list.

## 2. Finding and choosing

- [x] 2.1 Add `src/assistants.rs` with `scan` (design D2). Verify with unit tests over temporary folders: missing folder, empty, two valid, same id in both origins, same id twice in one, bad JSON, no spritesheet, a file instead of a folder, and a selected one elsewhere.
- [x] 2.2 Add `assistants_dir` to the settings (design D3). Verify with tests: an old file selects the same assistant with and without `pet_dir`, and the new field round-trips.
- [x] 2.3 Keep the choice when the selected assistant is missing, and go back to it (design D4). Verify with unit tests of the rule, and by running it with a separate `APPDATA`: folder missing at startup, back at the next start, and another one chosen meanwhile.

## 3. The tabs

- [x] 3.1 Add the tabs to Options and move the settings as in the proposal's table. Verify: every setting of today is in exactly one tab and still works, with a screenshot of each tab in each language and theme.
- [x] 3.2 Add the drop-down list and the folder row, and remove the old buttons. Verify: keyboard use, a list longer than the window, dimmed entries with their reason, and every line of the D2 table on screen.
- [x] 3.3 Make personality, "what to remember" and memory follow the list, keeping unsaved texts per assistant (design D5). Verify: a unit test for the kept texts, and the existing personality and memory tests pass.

## 4. Animations

- [x] 4.1 Add `src/recipe_copy.rs`: create the copy and its base, and write the defaults as a file (design D7). Verify with unit tests: same values as the original, every action listed, the default file loads with no warnings and equals the defaults for v1 and v2 sheets, a broken original, and nothing written outside the user's folder.
- [x] 4.2 Override only what changed (design D6). Verify with unit tests: each row of the cases in D6, reformatted JSON, a changed `gaze`, and `chat_attentive` following `chat_typing`.
- [x] 4.3 Turn recipe warnings and pet errors into typed values with locale texts (design D10). Verify: a test that each kind has a text in every locale, and that a missing comma reports the right line and column.
- [x] 4.4 Open the file and the folder, with the "Open with" dialog as a fallback (design D8). Verify: it opens a real editor, so both cases (with and without a program for `.json`) are on the manual list.
- [x] 4.5 Put the pictures behind an `Rc` and apply the file on save (design D9). Verify: unit tests of the "two equal looks" rule, and by running it asleep, with the chat open, and during an escape.
- [x] 4.6 Restore the original (design D11). Verify with unit tests: backup, base removed, 5 backups kept, and personality and memory untouched.

## 5. Importing a zip

- [x] 5.1 Add the `zip` crate and `src/assistant_import.rs`: read and check the package (design D13). Verify with unit tests over zips made by the tests: root, inner folder, `\` in names, v1, v2, no or two `pet.json`, bad JSON, no id, missing spritesheet, wrong size, empty row, incomplete look poses, unsafe `spritesheetPath`, too many entries, and a file that expands over the limit.
- [x] 5.2 Install through a temporary folder, with a backup when it replaces (design D13). Verify with unit tests: ids that try to leave the folder or are reserved names, only the three files written, folder created, replacing with and without permission, two replacements in one day, and a failure that leaves nothing behind and puts the old one back.
- [x] 5.3 The button, the question and the errors in the tab, and selecting the imported one. Verify: a text for each error in every locale, and a real import of the owner's two packages (read only) with a separate `APPDATA` and assistants folder.
- [x] 5.4 Show "follow the mouse" as not available for v1 assistants, without changing the saved value (design D15). Verify: a unit test that a v1 assistant never follows the mouse, and a screenshot.

## 6. Names and documents

- [x] 6.1 Change the visible texts in `locales/en.json` and `locales/es.json`. Verify: a test that no value contains "pet" or "mascota" as a word, except "codex-pet".
- [x] 6.2 Update `README.md`, `PRODUCT.md`, `docs/pet-recipes.md` and the screenshots. Verify: the steps in the README match what the app shows.

## 7. Settings of one assistant

Its own commit, because the owner may still adjust it.

- [x] 7.1 Read `settings` with the limits of Options, in the order of design D14, with typed problems. Verify with unit tests: each setting at and past its limits, `null`, missing, unknown, names with `_`, a file with only settings, the three sources, and an unedited value that follows the original.
- [x] 7.2 `Prefs`: everything that uses the eight settings reads them from there. Verify: no other place but Options reads them from the saved settings, and a unit test that the saved ones don't change.
- [x] 7.3 The settings and their help in the file that Botcito creates. Verify with unit tests: all `null`, no problems, an assistant's own values kept, and help for each setting in every locale.
- [x] 7.4 Show in the tab where a value comes from, with its control not available. Verify with a screenshot.
- [x] 7.5 Apply on save, also the size of the assistant on the screen and with the chat open. Verify: unit tests of the place after a size change in a corner, and by running it at rest and with the chat open.
- [x] 7.6 Document it in `docs/pet-recipes.md`. Verify: a test loads the example of the document without problems.

## 8. Final check

- [x] 8.1 Run `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` and `openspec validate assistants-tab --strict`. Verify: all pass with no warnings.
- [x] 8.2 Screenshots of the new tabs, in es and en, in `docs/screenshots/`.
- [x] 8.3 Write the list of manual checks for the owner: importing with the real dialog, the owner's own assistant from `.codex\pets`, editing with their editor, restoring, a size in the file, and an update over the installed version.

## 9. Manual checks for the owner

Use `E:\Orca-WorkTrees\botcito\modular-assistants\target-worker\release\botcito.exe` with your Botcito closed, because only one runs at a time. It uses your real settings and data. To try it apart from them, set `APPDATA` and `USERPROFILE` to empty folders in a terminal and start it there.

- [ ] 9.1 Start it and open Options, **Asistentes**. Expected: the same assistant as before is on the screen and in the list, and your own from `%USERPROFILE%\.codex\pets` is there too. Choose it. Expected: it appears at once, and its personality and memory are the ones you had.
- [ ] 9.2 Close the list, press Tab until it has the focus, or click the **Asistentes** tab. Press Enter, the arrows and Enter again, with the keyboard only. Expected: it opens, moves past the dimmed ones, and chooses. Escape closes it.
- [ ] 9.3 Make a zip of an assistant's folder with the Explorer (right button, compress). Press **Importar zip...** and choose it. Expected: it is installed, selected and on the screen. Import it again. Expected: it asks. Cancel, and nothing changes. Do it again and press **Reemplazar**. Expected: the old folder is in `.botcito-backups`, inside the assistants folder.
- [ ] 9.4 Press **Editar animaciones**. Expected: your editor opens a file with every setting in `null` and one action per line. Change the 1000 of `rest` to 3000 and save. Expected: no error, and the assistant does not wave or move. Delete a comma and save. Expected: within 3 seconds the tab says the line and the column. Put it back. Expected: the problem goes away.
- [ ] 9.5 If no program opens `.json` files (or in a Windows Sandbox), press **Editar animaciones**. Expected: Windows asks which program to use.
- [ ] 9.6 In that file, write `"size": 130` and save, with the assistant in a corner of the screen. Expected: it grows, with all of it visible. In **Asistentes**, size says 130% and that it comes from your file, and its buttons do nothing. Choose another assistant. Expected: the general size.
- [ ] 9.7 Open the chat, write a draft, change `size` again and save. Expected: the assistant changes size inside the chat, and the draft stays. Close the chat. Expected: it stays in that place.
- [ ] 9.8 Press **Restablecer** and confirm. Expected: the original animations and the general size are back, and your file is `animations.json.bak1`, in the folder that **Abrir carpeta** opens.
- [ ] 9.9 Type something in Otto's personality without saving, choose Gesia and go back. Expected: the text is there, marked "sin guardar".
- [ ] 9.10 With Botcito closed, rename the folder of your own assistant while it is the chosen one. Start Botcito. Expected: Otto, and the tab says which folder is missing. Close it, put the name back and start again. Expected: your assistant.
- [ ] 9.11 Run `installer\build.ps1` and install over your current version. Expected: Otto and Gesia are in `%LOCALAPPDATA%\Programs\Botcito\pets`, and Botcito opens with the same assistant as before. This one closes your Botcito.
