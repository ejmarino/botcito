# Proposal

## Why

Today every pet talks with the same one-line persona (`chat.persona` in the locale files) and forgets everything when a session ends. Otto and Gesia look different but feel the same, and the user has to repeat the same context in every conversation. The exploration in `docs/explore/orca-bots.md` looked at how Orca gives its bots a "soul" and a memory, and the owner has decided which parts Botcito adopts.

## What Changes

- Each pet gets its own **personality** (Spanish UI: "personalidad"): a text the user edits only in Options. It is added to the pet's prompt at every `claude` start. The chat cannot change it and the pet gets no tool that writes it. The default text is seeded from the pet's `pet.json` `description`.
- Each pet gets its own **memory**: one dated line per fact, kept by Botcito in `%APPDATA%\botcito\pets\<id>\`. The first lines are added to the prompt at every `claude` start, labeled as notes and not instructions.
- The pet **saves memories on its own**, following criteria for what is worth remembering. Botcito ships default criteria in its base prompt, and each pet has an optional "what to remember" text, edited in Options next to the personality.
- The pet also saves when the user asks: with a local `/recordar <text>` command (English UI: `/remember`; `/olvidar` and `/forget` remove a line) or in plain words ("acordate de que...").
- Claude writes and removes memories through a small Botcito tool (`remember`, `forget`) exposed as an MCP server over the existing control channel. Botcito validates each call and writes the file itself; Claude never edits the memory file.
- Every memory the pet saves or forgets on its own shows in the chat ("Guardado en la memoria: ...") with **Undo**.
- **Temporary sessions** read memory but never write it: the tool is not offered there and `/recordar` explains why it is off.
- **Options** gets a per-pet section: personality, what to remember, and memory (view, edit, delete a line, clear all). Per-pet model and permission defaults are left for a later change; the app-wide defaults and the chat pickers stay as they are.
- No shared "about me" file: memory is per pet only.
- `pet.json` and the pet folder are never written; the codex-pet format stays as it is. A pet package may optionally ship a `personality.md` used only as a seed.

## Capabilities

### New Capabilities
- `pet-personality`: per-pet personality and "what to remember" texts, how they are stored, seeded, edited in Options and sent to Claude.
- `pet-memory`: per-pet memory file, loading into the prompt, the remember/forget tool, saving on its own and on request, chat notices with Undo, temporary-session rules, and viewing, editing and clearing memory in Options.

### Modified Capabilities
<!-- None: openspec/specs/ is empty. The chat behaviour this builds on is still in the unarchived change claude-cli-chat. -->

## Impact

- `src/claude/runner.rs` (`launch_args`): build the appended prompt from base persona + personality + criteria + memory and pass it as a file; add `--mcp-config` and `--allowedTools` for non-temporary sessions, and deny file-tool writes to the pet data folder.
- `src/claude/session.rs` / `src/claude/protocol.rs`: answer `mcp_message` control requests for the Botcito server (today they get an error reply) and auto-allow its two tools.
- `src/chat/` (mod, cards, backend): memory notice piece with Undo; local `/recordar` and `/olvidar` commands; pet id in `SessionConfig`.
- New module for the pet data folder (`src/pet_data.rs` or similar): read, write, back up, cap.
- `src/windows_ui.rs`: per-pet section in Options.
- `locales/en.json`, `locales/es.json`: all new text, including the default criteria and base prompt text.
- New data on disk: `%APPDATA%\botcito\pets\<id>\PERSONALITY.md`, `REMEMBER.md`, `MEMORY.md`, `MEMORY.md.bak*`.
- No new crates expected. No change to credentials handling: Botcito never sees, stores or forwards Claude credentials.
- Depends on the `claude-cli-chat` change (backend, pickers, slash commands, Options Claude section).
