# Tasks

## 1. Spike and fixtures

- [x] 1.1 With CLI 2.1.337, start `claude -p` stream-json with `--mcp-config '{"mcpServers":{"botcito":{"type":"sdk","name":"botcito"}}}'` and `--allowedTools mcp__botcito__remember`; answer the `mcp_message` control requests (`initialize`, `tools/list`, `tools/call`) by hand and record the lines in `src/claude/fixtures/mcp-remember.ndjson`. Verify: a prompt asking to remember a fact produces a `tools/call` and the model sees the result. If `sdk` is refused, record the stdio fallback instead and note it in design.md.
- [x] 1.2 Check `--append-system-prompt-file` in `-p` mode with a 20,000-character file and a `.cmd` launch, and check a `--disallowedTools` rule that denies `Edit`/`Write` under `%APPDATA%\botcito\pets\`. Verify: the text is applied (ask the model to quote a marker sentence) and an Edit there is denied without a `can_use_tool` request; write the results in design.md notes.

## 2. Pet data store

- [x] 2.1 Add the `pet_data` module: pet id normalisation, folder paths, read/write of PERSONALITY.md, REMEMBER.md, MEMORY.md with temp-file replace, 5 rotated backups and a per-pet lock. Verify with unit tests for id normalisation, atomic replace and backup rotation.
- [x] 2.2 Memory line model: parse `- YYYY-MM-DD fact` lines, insert newest first, match by text ignoring date/case/spaces, duplicate check, 300-char and single-line rules, secret-pattern refusal, close-match suggestions, unreadable-file state. Verify with unit tests for each rule and for the "Unreadable file" scenario.
- [x] 2.3 Personality seed: `personality.md` in the pet package, else text from `description`; add `personality.md` for bundled Otto and Gesia embedded in `src/pet.rs`. Verify with tests that a package without the file loads as before and seeds from description.

## 3. Prompt assembly

- [x] 3.1 Add locale texts A (base pet text, including "personality is changed in Options"), C (default memory criteria) and the temporary read-only text, in `en.json` and `es.json`. Verify: the locale key check/test passes for both languages.
- [x] 3.2 Build the appended prompt (A, personality, name line, C or read-only text, REMEMBER.md, capped memory with "N more not loaded") and write it to `run\<session-id>.prompt.md`; pass the file in `launch_args`; delete on exit and clean stale files at startup. Verify with `launch_args` tests and a test for the 100-line/8,000-character cap.
- [x] 3.3 Add the pet id to `SessionConfig` and `sessions.json` (`pet`, optional). Verify: old `sessions.json` still loads (test) and resumed sessions use the current files.

## 4. Memory tool

- [x] 4.1 Add `--mcp-config` and `--allowedTools` for the Botcito server only in non-temporary sessions, and the `--disallowedTools` deny rules (or the permission-handler fallback from 1.2) in all sessions. Verify with `launch_args` tests for temporary and normal sessions.
- [x] 4.2 Handle `mcp_message` for server `botcito` in `session.rs`: `initialize`, `tools/list` (remember, forget with schemas), `tools/call` through `pet_data`, error replies for anything else; emit a memory-change event. Verify by replaying the 1.1 fixture in a session test.
- [x] 4.3 Render `mcp__botcito__*` tool uses as memory notices instead of tool cards. Verify: fixture replay shows a notice event, not a tool card.

## 5. Chat

- [x] 5.1 Memory notice piece ("Guardado en la memoria: …" / "Olvidado: …") with Undo and an "undone" state; undo records kept per chat. Verify with tests for undo of a save, undo of a forget, and undo after a later change.
- [ ] 5.2 Local `/recordar`, `/olvidar`, `/remember`, `/forget` in the slash list (localized descriptions) and handling without a Claude turn; temporary-conversation note. Verify by running the app: each scenario of "Saving when the user asks", "Forgetting" and "Temporary conversations never write memory".

## 6. Options

- [ ] 6.1 Per-pet section in Options: pet picker, Personalidad and Qué recordar fields with character counter, 4,000 limit and Restore default. Verify by running the app: edit Otto, start a new conversation, the pet uses the new text; Restore default brings the seed back.
- [ ] 6.2 Memory list in Options: lines with dates, edit, delete, Clear memory with confirmation, Open file, "not loaded" marker past the cap, privacy line, unreadable-file reset. Verify by running the app through the "Memory in Options" and "Unreadable file" scenarios.

## 7. Release check

- [ ] 7.1 End-to-end run with Otto and Gesia: each keeps its own personality and memory; the pet saves a preference on its own and the notice shows; asking in chat to change personality is refused and points to Options; a temporary conversation reads memory and saves nothing. Verify: all scenarios in both spec files pass by hand, and `cargo test` and `cargo clippy` are clean.
- [ ] 7.2 Update README (user section: personality and memory, where files live, how to delete them) and `docs/codex-pet-format.md` (optional `personality.md`). Verify: both files describe the shipped behaviour.
