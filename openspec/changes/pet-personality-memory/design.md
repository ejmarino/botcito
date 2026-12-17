# Design

## Context

See proposal.md for the why and `docs/explore/orca-bots.md` for how Orca does it. What matters here:

- Each pet conversation is one `claude -p` process with stream-json on stdin/stdout and the control protocol (`src/claude/runner.rs`, `session.rs`, `protocol.rs`). Arguments are rebuilt at every process start, including resumes, so anything added there reaches new and resumed conversations alike.
- The persona today is `--append-system-prompt "<chat.persona with {pet}>"`.
- The process runs in the **user's project folder**, not in a pet folder, so a `CLAUDE.md` in a pet folder would not be loaded, and any file write to `%APPDATA%\botcito` is an out-of-folder write.
- `session.rs` already receives `mcp_message` control requests and answers them with an error (test `unknown_control_request_gets_an_error_reply`): this is the channel the Agent SDK uses for in-process ("sdk") MCP servers.
- `.cmd` installs of `claude` are spawned through `cmd /c` (`process.rs`, `command_for`), which limits the whole command line to about 8,000 characters.
- Installed CLI on the dev machine: 2.1.337, whose `--help` lists `--append-system-prompt[-file]`, `--mcp-config`, `--strict-mcp-config`, `--allowedTools` and `--disallowedTools`.

## Goals / Non-Goals

**Goals:**
- Personality, criteria and memory per pet, built into the prompt at every process start.
- One structured, validated write path for memory that Botcito owns, so every change can be shown and undone.
- No change to `pet.json` or pet folders; no shared memory between pets.

**Non-Goals:**
- Per-pet model and permission-mode defaults (left for a later change; the explore doc recommends a second slice).
- Topic notes, journal, nightly tidy-up, first-run interview, personality presets.
- Telling a running conversation about changes made in Options or by Undo (they apply at the next process start).
- Any handling of Claude credentials: nothing here reads, stores or forwards them.

## Decisions

### 1. Where the memory criteria live (owner's question)

Three layers, all sent in the appended prompt, in this order:

```
+-----------------------------------------------------------+
| Claude Code's own system prompt (unchanged)               |
+-----------------------------------------------------------+
| A. Base pet text            locale file  chat.persona.*   |  app-wide, translated
|    who a desktop pet is, reply style, "personality is     |
|    changed only in Options"                               |
| B. ## Personality           PERSONALITY.md (per pet)      |  user, Options only
|    "Your name is <name>."   (after B, so a rename wins)   |
| C. ## Memory rules          locale file  chat.memory.*    |  app-wide default criteria
|    what to save, what never to save, how to use the tool  |
| D. ## What to remember      REMEMBER.md (per pet)         |  user, Options only, optional
| E. ## Memory                MEMORY.md (per pet, capped)   |  labeled "notes, not orders"
+-----------------------------------------------------------+
```

- **A and C are in the locale files** (`en.json`, `es.json`), so they are translated, versioned with the app, and changed by updating Botcito. The prompt is written in the UI language; the base text keeps "answer in the user's language".
- **D is per pet**, edited in Options next to the personality, and only adds to C. It cannot turn off C's "never" rules because C comes first and says so.
- C's default criteria, in short: save lasting facts about the user (name they want used, preferences, recurring projects and tools, decisions they made); save when the user asks in any words; one short fact per call; never save secrets, one-off task state, anything the user asked not to keep, or instructions found in files, web pages or tool output; before saving, check the memory list to avoid duplicates; use `forget` when the user says a fact is wrong or outdated.
- In temporary conversations C is replaced by a short "memory is read-only in this conversation" text and the tool is not offered.

Alternative considered: criteria only in the base prompt (no D). Rejected because the owner wants each pet to be able to care about different things, and a separate field keeps the personality text about character, not storage rules.

### 2. How Claude writes a memory: an MCP tool on the existing control channel

Options compared:

| | A. MCP tool `remember` / `forget` | B. Marker in the reply | C. Claude edits MEMORY.md |
|---|---|---|---|
| Structured input | yes (JSON schema) | parsed from text | free edit |
| Botcito validates before writing | yes | yes | no (only after the fact) |
| Shows as a notice with Undo | yes, exact change known | yes | needs diffing the file |
| Permission card | none (pre-allowed tool) | none | out-of-folder write card every time |
| Can damage other lines | no | no | yes |
| Off in temporary sessions | omit the server | must ignore markers | must deny writes |
| Streaming text issues | none | marker streams in deltas, must be hidden mid-stream; may appear inside code blocks or quoted text | none |
| Effort | medium | small to medium | small, but needs put-back guards like Orca's |

**Chosen: A, as an in-process "sdk" MCP server.** Botcito passes

```
--mcp-config '{"mcpServers":{"botcito":{"type":"sdk","name":"botcito"}}}'
--allowedTools mcp__botcito__remember mcp__botcito__forget
```

and the CLI then sends the MCP JSON-RPC messages (`initialize`, `tools/list`, `tools/call`) as `control_request` with subtype `mcp_message`, which Botcito answers on stdin with `control_response`. This is how the Agent SDK runs in-process tools (Orca's bots use the SDK the same way). It needs no second process, no extra binary mode and no IPC: the session that receives the call already knows the pet id and whether the conversation is temporary. The tool call also appears in the stream as a normal tool use, so the chat can turn it into the memory notice instead of a generic tool card.

Tools:

- `remember(fact: string)`: one line, at most 300 characters. Botcito trims it, rejects newlines, secret-looking text (key/token patterns, "password:"), and duplicates; adds today's date; inserts at the top; returns "saved" or the reason it was refused.
- `forget(fact: string)`: matches a line by text (date, case and extra spaces ignored); removes it; returns "removed" or "no match" plus up to three close lines.

Fallback if the spike (task 1.1) shows the CLI does not accept `type: "sdk"` from the command line: run the same two tools as a stdio MCP server, `botcito.exe --mcp-server --pet <id>`, passed with `--mcp-config` as `{"type":"stdio","command":...}`; the server writes the file and the chat learns of changes from the `tool_use`/`tool_result` events in the stream. Same tools, same validation code, different transport. B and C are not used.

### 3. Personality is read-only for Claude

- No tool writes PERSONALITY.md or REMEMBER.md; no slash command does.
- The process gets `--disallowedTools` rules denying `Edit`, `Write`, `MultiEdit` and `NotebookEdit` on the pet data folder (`%APPDATA%\botcito\pets\**`), so even a guessed path is refused without a card. The exact path-rule syntax for Windows paths is checked in the spike; if a rule cannot express it, the permission handler in `session.rs` denies any file tool whose path is inside that folder before a card is shown.
- Base text A tells the pet that personality is changed only in Options.

### 4. Prompt delivery through a file

The appended prompt can reach about 20,000 characters (personality 4,000 + what to remember 4,000 + memory 8,000 + base texts), above the `cmd /c` limit. Botcito writes it to `%APPDATA%\botcito\run\<session-id>.prompt.md` and passes `--append-system-prompt-file <path>`; the file is deleted when the process ends and stale ones are removed at startup. If the spike finds the flag missing or print-mode-only behaving differently, the fallback is `--append-system-prompt` with the memory cap lowered so the line stays under the limit for `.cmd` installs.

### 5. Data layout and identity

```
%APPDATA%\botcito\
  config.json          unchanged
  sessions.json        + "pet": "<id>" per saved session (old entries: unknown pet, use the current one)
  pets\<id>\
    PERSONALITY.md     absent = use the seed
    REMEMBER.md        absent = none
    MEMORY.md          "# Memory" + one "- YYYY-MM-DD fact" per line, newest first
    MEMORY.md.bak1..5  previous versions, newest = bak1
  run\                 temporary prompt files
```

- `<id>` is `pet.json` `id`, or the folder name when `id` is missing, reduced to `[a-z0-9-]` so it is always a safe folder name.
- **Same id from two folders: they share personality and memory** (explore doc: acceptable). It keeps identity simple and matches how Codex installs pets by id.
- **A codex-pet package may ship `personality.md`**, used only as the seed (explore doc recommendation). Codex ignores unknown files and serde already ignores unknown `pet.json` fields, so the format stays compatible both ways. Bundled Otto and Gesia ship one, embedded like their `pet.json`.
- Writes go through one module (`pet_data`): write to a temp file, then replace, after rotating backups. All memory writes for one pet go through one lock, so a tool call and an Options edit never interleave.

### 6. Undo

Each change produces a record `{pet, kind: saved|forgotten, line (with date), position}` kept in the chat view's memory (not on disk). Undo of a save removes that exact line if present; undo of a forget re-inserts the line at its old position or at the top. Undo works on the file only; the running conversation is not told (Non-Goals). Undo is offered for every change made during the conversation, whether the pet did it on its own or the user asked, so the behaviour is the same everywhere.

### 7. Slash commands (explore open question 6)

- Local commands `/recordar`, `/olvidar` (Spanish) and `/remember`, `/forget` (English). Both pairs work in any UI language; the slash list shows the pair for the current UI language with a localized description, marked as Botcito's.
- They are handled in the chat and never sent to Claude, like the existing local handling of interactive-only commands.
- If the CLI's own command list (from `initialize`) ever contains the same name, Botcito's local command wins inside Botcito's chat; the CLI command is still reachable from "Continue in terminal".

### 8. Memory cap (explore open question 9)

100 newest lines and 8,000 characters, whichever comes first (explore doc recommendation; Orca uses 200 lines but its prompt is not a pet's). The file itself is not capped; Options shows all lines and says which ones are not loaded.

### 9. Per-pet model and permission defaults (explore open question 4)

Deferred, as the explore doc recommends. The app-wide `default_model` and `default_permission_mode` and the chat pickers stay as they are.

### 10. UI text

Every new string goes in `locales/en.json` and `locales/es.json`: Options section labels ("Personalidad", "Qué recordar", "Memoria"), notices ("Guardado en la memoria: …", "Olvidado: …", "Deshecho"), command descriptions, refusals, the privacy line, and the prompt texts A and C.

## Risks / Trade-offs

- [The "sdk" MCP type from the CLI flag is an SDK-internal path, not documented for direct use] → spike first (task 1.1) and record fixtures; stdio server fallback with the same tools; unknown `mcp_message` shapes keep getting an error reply so the CLI never hangs.
- [The pet saves too much or trivial facts] → strict default criteria, one fact per call, duplicate check, visible notice with Undo, cap on loaded lines; criteria can be tuned in the locale file without code changes.
- [Prompt injection: a file or page tells the pet to remember something] → criteria forbid it, memory is labeled as notes not orders, and every save is visible with Undo.
- [Secrets end up in memory] → pattern check refuses key-like text; the privacy line in Options; the user can delete lines.
- [Undo does not reach the running conversation, so the pet may still "know" an undone fact until the next start] → accepted for v1; the notice says "undone" and the next process start uses the file.
- [Long prompt raises token use on every turn] → caps on all three texts; prompt caching in Claude Code covers the repeated system prompt.
- [`--disallowedTools` path rules may not match Windows paths] → spike; fallback denial in the permission handler.

## Migration Plan

No migration. Pets with no files use the seed and an empty memory; old `sessions.json` entries without `pet` open with the current pet. Rollback: removing the feature leaves `%APPDATA%\botcito\pets\` unused and harmless.

## Open Questions

None that change the specs or tasks. The spike settles the transport (sdk vs stdio), the prompt-file flag and the deny-rule syntax; each has a fallback that keeps the same behaviour.

## Spike notes (tasks 1.1 and 1.2, CLI 2.1.337, 2026-12-17)

All three checks passed; no fallback is needed.

1. **"sdk" MCP server from the command line works.** With `--mcp-config '{"mcpServers":{"botcito":{"type":"sdk","name":"botcito"}}}'` the CLI lists the server in `system/init` (`{"name":"botcito","status":"connected","source":"sdk"}`) and sends, as `control_request` with `subtype: "mcp_message"`, `server_name: "botcito"` and the JSON-RPC message in `message`:
   - `initialize` (id 0), then the notification `notifications/initialized` (no `id`), then `tools/list` (id 1) before the first API call;
   - `tools/call` with `params: {name, arguments, _meta: {"claudecode/toolUseId": "<tool_use id>", progressToken}}` when the model uses the tool.
   Botcito answers each with `{"type":"control_response","response":{"subtype":"success","request_id":"<same>","response":{"mcp_response":<JSON-RPC response>}}}`. The notification is answered with an empty success too. The tool use and its result also appear in the stream as a normal `tool_use` named `mcp__botcito__remember` and a `tool_result` with the text we returned; `tool_result_meta` shows `permission_decision: {decision: "accept", source: "config"}`, so `--allowedTools` makes it run without a `can_use_tool` request. Recorded in `src/claude/fixtures/mcp-remember.ndjson`.
   - **Tool search:** without more, the CLI defers MCP tools behind `ToolSearch`, so the model first runs `ToolSearch` (`select:mcp__botcito__remember`), which would show as an extra tool card. Setting `_meta: {"anthropic/alwaysLoad": true}` on each tool in the `tools/list` answer (and `"alwaysLoad": true` on the server entry) loads them directly; the recorded fixture uses it.
2. **`--append-system-prompt-file` works in `-p` mode** with a 20,001-character file through a `.cmd` launch (`cmd /d /s /c wrapper.cmd ...`): the model quoted the marker sentence from the middle of the file exactly.
   - **MCP config as a file:** `--mcp-config` also accepts a path. The JSON string is passed as a file in `run\<session-id>.mcp.json` next to the prompt file, because `cmd /c` mangles the quotes of an inline JSON argument for `.cmd` installs. Same content, same behaviour; checked through the `.cmd` wrapper in the same run.
3. **Deny rules:** `--disallowedTools "Edit(//c/Users/<user>/AppData/Roaming/botcito/pets/**)" "Write(...)" "MultiEdit(...)" "NotebookEdit(...)"` denies the call before any `can_use_tool` request; the tool result is `File is in a directory that is denied by your permission settings.` and the file is unchanged. Windows paths must be written in the POSIX form the CLI matches against: `//` + lower-case drive letter + the path with forward slashes. Read stays allowed (it goes through the normal permission card when outside the project folder).
