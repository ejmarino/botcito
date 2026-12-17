# Tasks

Not approved yet. Do not start before the owner approves the proposal and answers the open questions in `design.md`. All builds and tests use `CARGO_TARGET_DIR=target-worker`. Never close the owner's Botcito, touch `E:\Development\botcito\target`, or test with the real `%APPDATA%\botcito`. Do not merge into main without approval.

## 1. Bundled assistants as folders

- [ ] 1.1 `build.rs` copies `assets/pets` to the `pets` folder next to the built program (design D1). Verify: after a debug and a release build the folder is there with every assistant, and a second build does not copy again if nothing changed.
- [ ] 1.2 Load bundled assistants from that folder with `Pet::load_dir`, remove the list in `src/pet.rs`, and keep the built-in copy of the default one as the last resort. Verify: the existing bundled-pet tests pass over every folder in `assets/pets`, each folder name equals its id, and with the folder renamed Botcito still shows the default assistant.
- [ ] 1.3 Installer: install the `pets` folder and delete the old one first. Verify: build the installer, install it over the previous version in a test user folder, and see both assistants.

## 2. Finding and choosing

- [ ] 2.1 Add `src/assistants.rs` with `scan` (design D2). Verify with unit tests over temporary folders: missing folder, empty, two valid, same id in both origins, same id twice in one, bad JSON, no spritesheet, a file instead of a folder, and a selected one elsewhere.
- [ ] 2.2 Add `assistants_dir` to the settings (design D3). Verify with tests: an old file selects the same assistant with and without `pet_dir`, and the new field round-trips.
- [ ] 2.3 Keep the choice when the selected assistant is missing, and go back to it (design D4). Verify with unit tests of the rule, and by running it with a separate `APPDATA`: folder missing at startup, back at the next start, and another one chosen meanwhile.

## 3. The tabs

- [ ] 3.1 Add the tabs to Options and move the settings as in the proposal's table. Verify: every setting of today is in exactly one tab and still works, with a screenshot of each tab in each language and theme.
- [ ] 3.2 Add the drop-down list and the folder row, and remove the old buttons. Verify: keyboard use, a list longer than the window, dimmed entries with their reason, and every line of the D2 table on screen.
- [ ] 3.3 Make personality, "what to remember" and memory follow the list, keeping unsaved texts per assistant (design D5). Verify: a unit test for the kept texts, and the existing personality and memory tests pass.

## 4. Animations

- [ ] 4.1 Add `src/recipe_copy.rs`: create the copy and its base, and write the defaults as a file (design D7). Verify with unit tests: byte-for-byte copy, the default file loads with no warnings and equals the defaults for v1 and v2 sheets, a broken original, and nothing written outside the user's folder.
- [ ] 4.2 Override only what changed (design D6). Verify with unit tests: each row of the cases in D6, reformatted JSON, a changed `gaze`, and `chat_attentive` following `chat_typing`.
- [ ] 4.3 Turn recipe warnings and pet errors into typed values with locale texts (design D10). Verify: a test that each kind has a text in every locale, and that a missing comma reports the right line and column.
- [ ] 4.4 Open the file and the folder, with the "Open with" dialog as a fallback (design D8). Verify by running it with a `.json` file, and with an extension that no program has, to see the dialog.
- [ ] 4.5 Put the pictures behind an `Rc` and apply the file on save (design D9). Verify: unit tests of the "two equal looks" rule, and by running it asleep, with the chat open, and during an escape.
- [ ] 4.6 Restore the original (design D11). Verify with unit tests: backup, base removed, 5 backups kept, and personality and memory untouched.

## 5. Names and documents

- [ ] 5.1 Change the visible texts in `locales/en.json` and `locales/es.json`. Verify: a test that no value contains "pet" or "mascota" as a word, except "codex-pet".
- [ ] 5.2 Update `README.md`, `PRODUCT.md`, `docs/pet-recipes.md` and the screenshots. Verify: the steps in the README match what the app shows.

## 6. Final check

- [ ] 6.1 Run `cargo fmt --check`, `cargo clippy --all-targets`, `cargo test` and `openspec validate assistants-tab --strict`. Verify: all pass with no warnings.
- [ ] 6.2 Write the list of manual checks for the owner: the owner's own assistant from `.codex\pets`, editing with their editor, restoring, and an update over the installed version.
