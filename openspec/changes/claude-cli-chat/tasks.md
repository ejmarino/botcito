# Tasks

Slices: 1-4 give a usable streaming chat with a fixed safe tool set (slice 1). Group 5 adds the cards (slice 2), group 6 history and the terminal (slice 3), group 7 API key mode (slice 4), and group 8 is release work.

## 1. Spike and protocol fixtures

- [x] 1.1 Run `claude -p` with stream-json input and output by hand (a throwaway script outside `src/`). Record NDJSON fixtures for: a plain reply, a reply with thinking, a Read tool use, a Bash permission request answered allow and deny, `AskUserQuestion` single and multi, `ExitPlanMode` approve and reject, interrupt mid-turn, `--resume`, `--no-session-persistence`, an error result. Save them in `src/claude/fixtures/`. Write the confirmed flag for host permission prompts, the control field names, and whether an env `ANTHROPIC_API_KEY` beats a plan sign-in in `src/claude/fixtures/README.md`. Verify: each listed fixture file exists and the README answers the three questions
- [x] 1.2 Update design.md Decisions 1, 3 and 6 if the spike contradicts them, and verify `openspec validate claude-cli-chat --strict` still passes

## 2. Protocol and process layer (`src/claude/`)

- [x] 2.1 Add `protocol.rs` serde types for outgoing and incoming lines with `Unknown` catch-alls, and verify with unit tests that every fixture line parses and that an unknown `type` parses as `Unknown`
- [x] 2.2 Add `process.rs`: spawn with `CREATE_NO_WINDOW`, Job Object kill-on-close, a stdout line reader to an mpsc channel, a stdin writer, a stderr ring buffer, and an env builder (`CLAUDE_CODE_ENTRYPOINT=botcito`, plan mode strips `ANTHROPIC_API_KEY`/`ANTHROPIC_AUTH_TOKEN`). Verify: unit test of the env builder; manual check in Task Manager that killing Botcito kills `claude.exe`
- [x] 2.3 Add `session.rs`, the state machine from protocol lines to `AgentEvent`s (text deltas, thinking, tool started/finished, permission/question/plan requests, cancel, turn done/failed/stopped, exit). Verify with fixture replay unit tests for each fixture from 1.1
- [x] 2.4 Add a safe default for unhandled control requests (deny or cancel) and verify with a unit test that an unknown control subtype produces a response line

## 3. Setup checks and settings

- [x] 3.1 Add the `claude` section to `Config` (mode, path, default_model, default_permission_mode, last_folder) and verify that an old config.json without it loads with defaults (unit test)
- [x] 3.2 Add `setup.rs`: binary resolution, `--version` parse and compare with `MIN_CLI_VERSION`, `claude auth status --json` reading only the needed fields, all with a timeout and a per-run cache. Verify with unit tests for version parsing/comparison and auth JSON parsing on sample strings
- [x] 3.4 Add the debug-only overrides `BOTCITO_CLAUDE_PATH` and `BOTCITO_FAKE_CLAUDE_VERSION` (design Decision 14), ignored in release builds, and document them in the README developer section. Verify with screenshots of the "not installed" and "too old" cards produced with the overrides and a unit test that release-mode resolution ignores them
- [ ] 3.3 Add setup cards in the chat for NotInstalled, TooOld, NotSignedIn and FolderMissing, with "Check again", the install link, and "Open terminal to sign in" (`wt.exe claude auth login`, fallback `cmd /k`). Add en/es strings. Verify manually by renaming `claude.exe` temporarily (card shows; "Check again" clears it after restoring), and verify the i18n key test passes
  - Built and shown with screenshots (`docs/screenshots/claude-chat/setup-*.png`): NotInstalled (custom path that does not exist), TooOld (fake `claude.cmd` printing 2.1.100) and NotSignedIn (empty `CLAUDE_CONFIG_DIR`); the i18n key test passes. Not verified yet: pressing "Check again" and the sign-in/update terminal buttons, because the background GUI driver cannot click inside the gpui window. Needs one manual pass.

## 4. Slice 1: streaming chat with the real backend

- [x] 4.1 Replace the `ChatBackend` trait with the session API (`open`, `SessionHandle::send/answer/interrupt/set_model/set_permission_mode`, `AgentEvent`) and port `StubBackend` to it. Verify `cargo build` and that the stub chat still works in a debug build with `BOTCITO_CHAT_STUB=1`
- [x] 4.2 Implement `ClaudeBackend` on `process.rs` + `session.rs`. The first slice runs with `--permission-mode default` and `--allowedTools` limited to read-only tools (Read, Glob, Grep, WebSearch, WebFetch), and anything else is denied automatically with a message. Verify manually: ask the pet to summarize a file in the working folder, and the reply streams
- [x] 4.3 Change the chat `Message` model to blocks (text, tool card, options) and render tool cards (name, one-line summary, status, collapsed output truncated to 200 lines). Verify manually with a Read and a Grep tool use
- [x] 4.4 Add the working folder control (folder picker; a change starts a new session; folder name in the top bar) and persist `last_folder`. Verify manually and by restarting Botcito
  - Built: folder chip in the top bar, gpui folder picker, new session on change, `last_folder` saved and used at the next start (verified by restart: the chat opened in `demo`). Not verified yet: picking a folder with the dialog (needs a real click). Verified by the owner by hand on 2026-12-16.
- [x] 4.5 Add the stop button (replaces send while a turn runs, sends `interrupt`, turn marked stopped, session reusable). Verify manually during a long reply
- [x] 4.6 Add the pet persona via `--append-system-prompt` from locale text, and verify the pet answers with its name in Spanish when the UI is Spanish
- [x] 4.7 Add `Anim::Waiting` (row 6) and the state-to-animation mapping from design.md Decision 10. Verify manually that thinking plays running and done plays review
- [x] 4.8 Handle process exit: turn failed with stderr summary, the next message resumes with `--resume`, and quitting Botcito ends the process. Verify by killing `claude.exe` mid-turn in Task Manager
- [ ] 4.9 Slice 1 check: full flow on a clean config (setup card, sign in in terminal, chat, tools, stop), en and es, `cargo test` and `cargo clippy` clean
  - Done: `cargo test` (35 tests) and `cargo clippy --all-targets` clean; chat, tools, stop, crash resume, close/quit ending `claude`, and es/en checked with screenshots. Not done: the full flow from a clean config including signing in through the terminal button, which needs a person at the keyboard.
- [x] 4.10 Esc interrupts a running reply like the stop button and never closes the chat (design Decision 12). Verify manually: Esc during a long reply stops it; Esc when idle leaves the window open
- [ ] 4.11 Selectable message text with Ctrl+C copy, a copy button per finished message and per code block (design Decision 12). Verify manually by selecting part of a reply and pasting it, and by copying a code block
  - Built: selection across runs and messages (drag, Shift+click), Ctrl+C, copy button per message and per code block; unit tests for the selection logic. Not verified by hand yet: dragging needs real mouse input, which the background test driver cannot send. Needs one manual check (select a few words in the middle of a reply, Ctrl+C, paste).

## 5. Slice 2: permission, question and plan cards; pickers

- [x] 5.1 Remove the slice-1 tool restriction and send permission requests to the UI. Render permission cards (Allow once, Allow for this session, Deny with optional feedback), and remove cards on cancel. Verify with fixture replay tests for the reply JSON, and manually by asking the pet to create a file
  - Verified live: the card shows for Write (screenshot `card-permission-es.png`), "Allow once" was clicked live and the file was written; allow-for-session and deny-with-feedback replies are checked against the recordings in unit tests.
- [x] 5.2 Render `AskUserQuestion` cards (single, multi, Other text, Submit) and send the `answers` reply. Verify with a fixture replay test of the reply JSON and manually by asking the pet to ask a multiple-choice question
  - Verified live: single and multi-select cards with descriptions and "Other" (screenshot `card-question-es.png`); the answers reply is checked against the recordings in unit tests.
- [x] 5.3 Render `ExitPlanMode` plan cards (Markdown plan, Approve, Keep planning with feedback), and restore the previous permission mode on approve. Verify manually in plan mode
  - Verified live: plan card (screenshot `card-plan-es.png`), Approve clicked live, then Claude ran in "ask before edits" again (`plan-approved-then-allowed-es.png`). The plan-file Write is allowed without a card and hidden, as the CLI itself does.
- [ ] 5.4 Add the model picker and permission mode picker (`set_model`, `set_permission_mode`, persisted defaults, confirmation for "allow everything"). Verify manually that the next turn reports the new model in `system/init` or the result
  - Built: model and permission mode chips under the input, popovers, models from `initialize`, "allow everything" confirmation, defaults saved (plan is never saved as a default). The chips show the live model and mode in the screenshots; opening the menus needs a real click, so the menus themselves still need one manual check.
- [ ] 5.5 Map open cards to the waiting animation, and verify that the pet waits while a card is open and returns to running after the answer
  - Built: an open card switches the pet to the waiting row, an answer switches back to running when no card is left. Needs one manual look at the pet while a card is open.
- [x] 5.6 Add en/es strings for all cards and pickers, and verify the i18n key test passes and the Spanish UI shows no English labels
- [x] 5.7 Slash command output: take assistant text when no deltas arrived (synthetic messages), add the localized "terminal only" note for "isn't available in this environment", record scrubbed fixtures for `/context`, `/help` and `initialize`. Verify with fixture replay tests and manually with `/context` and `/help`
  - Verified live: `/model` output (`slash-model-output-es.png`) and `/help` with the terminal-only note (`slash-help-terminal-only-es.png`); fixtures `slash-context`, `slash-help`, `initialize` (scrubbed: no account, MCP or personal data) with replay tests.
- [x] 5.8 Start `claude` when the chat opens, send `initialize`, keep the command and model lists (never the `account` field), update on `commands_changed`, and show the filterable slash list with descriptions (arrows, Enter/Tab/click to pick, Esc to close). Verify with a unit test of the filter and a screenshot of the list after typing "/con"
  - Verified live: list after "/con" with descriptions and argument hints (`slash-list-es.png`); filter unit test. `claude` now starts when the chat opens.

## 6. Slice 3: session history, temporary sessions, Continue in terminal

- [x] 6.1 Add `sessions.json` storage (add on first message, update last_active, rename, remove) and verify with unit tests on a temp directory
  - Unit tests on a temp folder: add, bump, rename, remove, reload.
- [ ] 6.2 Add a session list view in the chat window (newest first, open, rename, remove, "New session", "New temporary session"). Verify manually with three sessions
  - Built: clock button in the top bar opens the list over the conversation (newest first, folder and "x min ago", the open one marked), with New, New temporary, rename (pencil, Enter saves, Esc cancels) and remove. Screenshot `history-list-es.png` with two conversations. Not verified yet: clicking a row, renaming and removing need real clicks; one manual check.
- [x] 6.3 Resume from the list with `--resume`, loading past messages best-effort from the transcript file, with the fallback note on failure. Verify manually, and with a unit test on a sample transcript and on a corrupt one
  - Verified live: the latest conversation reopened with its past messages and tool rows read from the transcript, and Claude remembered it (`history-resumed-es.png`); transcripts are found by session id under `<config>\projects\*\`. Unit tests on a sample transcript and a corrupt one. A missing transcript shows a card offering a new conversation in the same folder.
- [ ] 6.4 Temporary sessions: `--no-session-persistence`, never written to the list, a "temporary" badge, end on window close, survive minimize, and no "Continue in terminal". Verify manually
  - Verified live: "Temporal" badge, not added to `sessions.json`, no Continue in terminal (`temporary-session-es.png`); runs with `--no-session-persistence`; closing the chat ends it. Not verified yet: minimizing to the taskbar and restoring keeps it (needs the taskbar).
- [x] 6.5 Default session on opening: continue the latest saved session if active in the last 8 hours, otherwise start new. Verify with a unit test of the rule
  - Unit test of the 8-hour rule; verified live that reopening the chat continued the latest conversation.
- [x] 6.6 "Continue in terminal": stop Botcito's process, then open `wt.exe -d <folder> claude --resume <id>` (fallback cmd), mark the session, and resume from the chat later. Verify manually in both directions
  - Verified live: the terminal button (shown only for saved conversations with messages, never during a reply) ended Botcito's `claude`, opened Windows Terminal in the conversation folder running `claude --resume <id>` (`continue-in-terminal-wt.png`), and left a note in the chat (`continue-in-terminal-chat-es.png`). Claude Code shows its folder-trust question in the terminal for a folder it has not seen interactively. Coming back: the next message in the chat resumes the same id (same path as 6.3).

## 7. Slice 4: API key mode and Options

- [x] 7.1 Credential Manager helpers (write, read, delete generic credential `Botcito/AnthropicApiKey`) and verify with a manual round-trip and by checking that `config.json` has no key
  - Unit round trip (write, replace, read, delete) on a throwaway target, never the real entry. Live: a fake key stored with `cmdkey` under `Botcito/AnthropicApiKey` was read and shown masked; `config.json`, `sessions.json` and the app logs never contained it.
- [ ] 7.2 Add a Claude section in Options: mode (Claude plan / API key), masked key field with replace and remove, CLI path override, the plan-mode terms notice with a link to Anthropic's terms, and en/es strings. Verify manually
  - Built and shown (`options-plan-notice-es.png`, `options-api-key-none-es.png`, `options-api-key-masked-es.png`): the Claude section sits right under the pet, with the payment mode, the plan-mode notice and terms link, the key shown masked (`sk-ant-api03-…0000`), "Paste key from clipboard" / "Replace" / "Remove", and the Claude Code program path. The key is never typed into a visible field: it is taken from the clipboard. Still to check by hand (needs clicks): paste, replace and remove, choosing a `claude.exe`, the terms link.
- [ ] 7.3 Pass the key to the child process env in API key mode, and show the NoApiKey setup card when it is missing. Verify manually that a turn succeeds with a key and that Claude Code shows API billing (`/status` in a terminal session, or the result's cost field)
  - Verified with a fake key: API key mode with no key shows the NoApiKey card (`setup-no-api-key-es.png`); with the fake key, Anthropic's 401 ends in the "API key was rejected" card with Open Options (`setup-invalid-api-key-es.png`); back in plan mode with the fake key still stored, the reply works (`plan-mode-after-key-es.png`), so plan mode does not pass it (an environment key wins over the plan sign-in, see the spike). A mode change in Options starts a new `claude` before the next message (resuming the conversation). Left to the owner: a real key, checking the reply and the API billing, and switching modes inside one open chat.

## 8. Release readiness

- [ ] 8.1 Update README.md and PRODUCT.md (modes, requirements, terms notice, minimum CLI version) and verify the docs mention both modes
- [ ] 8.2 Confirm with the owner the answer from Anthropic (proposal open question 5) and whether plan mode ships in the public build. Record the decision in proposal.md
- [ ] 8.3 End-to-end check on a second Windows account with a fresh Claude Code install: plan mode, API key mode, a missing CLI, and an old CLI. Verify each path ends in a working chat or the right setup card
