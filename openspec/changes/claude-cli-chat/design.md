# Design

## Context

- The chat window (`src/chat/mod.rs`) talks only to `ChatBackend` (`src/chat/backend.rs`). Today that trait is stateless: `reply(pet_name, history) -> UnboundedReceiver<ReplyEvent>`, with events `Delta`, `Options`, `Done` and `Error`, and only `StubBackend` implements it. Messages have `Role::User | Pet` and the statuses `Streaming | Done | Failed`. Markdown rendering, option buttons, retry, copy, pet animations (`Anim::Working | Review | Failed`) and auto-scroll already exist.
- gpui 0.3. Async work runs on `cx.background_executor()`, and the UI is updated through `cx.spawn_in` + `this.update`. `futures` and `serde_json` are already dependencies.
- The codex-pet atlas has a "waiting" row (`pet::row::WAITING = 6`) that Botcito does not use yet.
- Settings are in `%APPDATA%/botcito/config.json` (`src/config.rs`, serde with `#[serde(default)]`). i18n uses `t`/`tf`, and a test checks that all locales have the same keys.
- Claude Code CLI 2.1.337 on the dev machine. The relevant flags it lists: `-p`, `--input-format stream-json`, `--output-format stream-json`, `--verbose`, `--include-partial-messages`, `--replay-user-messages`, `--session-id <uuid>`, `--resume <id>`, `--model`, `--effort`, `--permission-mode`, `--permission-prompts host|none`, `--append-system-prompt`, `--allowedTools`, `--no-session-persistence`, `--bare`, `claude auth status --json`.
- The control protocol for permission prompts on stdio is what the official Agent SDK and Orca use. The CLI help shows only the flags, not the message shapes, so the shapes below come from the SDK's behavior as seen in Orca. Slice 1 starts with a spike that records real traffic as test fixtures.
- See proposal.md for why, the terms risk and the payment modes.

## Goals / Non-Goals

**Goals:**
- One Rust module that speaks Claude Code's stream-json protocol and exposes a typed, session-based API to the chat UI.
- No runtime dependency besides the user's Claude Code (no Node, Python or SDK).
- Every interactive request from the CLI either gets a card or a safe automatic answer (deny or cancel). A request is never left hanging.
- A first slice that is usable on its own, with later slices adding to it without rewriting it.

**Non-Goals:**
- An embedded terminal. "Continue in terminal" opens an external terminal.
- MCP elicitation forms, sub-agent views, background tasks UI, rewind/fork, file diffs with accept/reject per hunk. Elicitations are declined; other dialogs are cancelled. They can come later.
- macOS/Linux. The process and credential code is Windows-only, like the rest of Botcito.
- Sharing sessions with Claude Code's own `/resume` list beyond what the CLI does by itself.

## Decisions

### 1. Spawn `claude` directly, not through the Agent SDK
Botcito runs one long-lived `claude` process per open session:

```
claude -p --input-format stream-json --output-format stream-json --verbose
       --include-partial-messages
       --permission-prompt-tool stdio       (confirmed by the spike; --permission-prompts host alone does not route prompts)
       (--session-id <new uuid> | --resume <id>) [--no-session-persistence]
       --model <m> --permission-mode <mode>
       --append-system-prompt <pet persona>
cwd = working folder
env: CLAUDE_CODE_ENTRYPOINT=botcito, plus or minus ANTHROPIC_API_KEY (see 6)
```

Alternatives:
- **SDK sidecar.** Rejected. It needs Node or Python, and Anthropic's SDK page names the SDK explicitly in its restriction on plan logins.
- **One process per turn** (`claude -p "<text>" --resume <id>`). Rejected as the main path: every turn pays the startup cost, and a permission request must be answered inside the same process. Kept as a fallback if streaming input turns out unstable.

The process is started with `CREATE_NO_WINDOW` and put in a Windows Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, so that it and its children die with Botcito even after a crash. This needs the `Win32_System_JobObjects` feature of the `windows` crate. `claude.exe` is a native exe on the dev machine; if `where claude` resolves to a `.cmd` shim, it is run through `cmd /c` with careful quoting, as Orca does.

### 2. Protocol layer: `src/claude/` (new module)
- `protocol.rs`: serde types for the NDJSON lines. The enums are tagged on `type`/`subtype`, and every enum keeps an `Unknown(serde_json::Value)` catch-all, so a new CLI event type never breaks parsing.
  - Out: `system` (`init` with `session_id`, `model`, `permissionMode`, `tools`), `stream_event` (`message_start`, `content_block_start`, `content_block_delta` with `text_delta` / `thinking_delta` / `input_json_delta`, `content_block_stop`, `message_stop`), `assistant` (full message with `tool_use` blocks), `user` (with `tool_result` blocks, plus replayed user messages), `result` (`subtype`, `is_error`, `result`, `usage`, `total_cost_usd`), `control_request`, `control_response`, `control_cancel_request`.
  - In: `user` messages (`{"type":"user","message":{"role":"user","content":[...]}}`), `control_request` (`initialize`, `interrupt`, `set_model`, `set_permission_mode`), and `control_response` to the CLI's requests.
- `process.rs`: spawning, the Job Object, a stdout reader thread that parses lines and sends them to a `futures::channel::mpsc`, a stdin writer, and a stderr ring buffer (last 64 KB) used in error messages.
- `session.rs`: `ClaudeSession` is the state machine of one process. It keeps the pending control requests by `request_id` (ours waiting for a reply, and the CLI's waiting for the user), the open tool uses by `tool_use_id`, and the current turn. It turns protocol lines into `AgentEvent`s for the UI.
- Fixtures recorded in the spike live in `src/claude/fixtures/*.ndjson`. Unit tests replay them through `session.rs` and check the `AgentEvent`s produced.

### 3. Control requests from the CLI become cards
A `control_request` with `subtype: "can_use_tool"` carries `tool_name`, `input`, `tool_use_id`, `permission_suggestions`, and optionally `title`, `description`, `decision_reason` and `blocked_path`. Mapping:

| tool_name | Card | Reply |
|---|---|---|
| `AskUserQuestion` | Question card | `{behavior:"allow", updatedInput:{...input, answers:{<question id or text>: value or [values]}}}` |
| `ExitPlanMode` | Plan card. The spike showed `input` is `{}` in 2.1.337: the plan text is the content of the plan file Claude wrote just before (a Write to `<claude config dir>\plans\*.md`, which itself needs permission), so the card takes the text from that Write | Approve: `allow` + `updatedInput: input`, then `set_permission_mode` back to the mode chosen before planning. Keep planning: `{behavior:"deny", message:"The user asked you to keep planning..." + feedback}` |
| any other | Permission card | Allow once: `allow` + `updatedInput: input`. Allow for session: plus `updatedPermissions` = the suggestions with `destination:"session"`. Deny: `{behavior:"deny", message}` |

The reply is sent as `control_response` `{subtype:"success", request_id, response:{...}}` and echoes `toolUseID`. A `control_cancel_request` removes the card without a reply. A request that cannot be decoded is answered with deny ("Botcito could not show this request"). Other control subtypes (MCP elicitation, dialogs) are answered with decline or cancel. The spike confirmed the shapes (see `src/claude/fixtures/README.md`): `answers` is keyed by question text, multiSelect answers are labels joined with ", ", and `updatedPermissions` echoes the suggestions with `destination:"session"`; Orca's `claude-structured-prompt-replies.ts` is the reference, used for knowledge only. No code is copied, so no MIT notice is required; if code is ever ported, its notice goes into `THIRD_PARTY_NOTICES.md`.

The "allow everything" permission mode maps to `bypassPermissions`. Even in that mode, `AskUserQuestion` and `ExitPlanMode` still reach the user, because the CLI routes them to the host.

### 4. Session-based backend trait
`ChatBackend` is replaced by a session API. The stub implements it too, so the UI keeps a test double:

```rust
pub trait ChatBackend {
    /// Returns at once; setup checks and the process run in the background.
    fn open(&self, cfg: SessionConfig, cx: &mut App) -> (Session, UnboundedReceiver<AgentEvent>);
}
pub struct Session { /* command sender; dropping it ends the session and its process */ }
impl Session { fn command(&self, c: Command) -> bool; }
enum Command { Send(String), Answer(CardId, CardAnswer), Interrupt, SetModel(String), SetPermissionMode(String) }
enum AgentEvent {
    Setup(SetupProblem),                       // the session ended before starting
    Ready { session_id, model, permission_mode },
    Thinking, TextDelta(String),
    ToolStarted { id, name, summary }, ToolFinished { id, ok, output },
    Permission(PermissionCard), Question(QuestionCard), Plan(PlanCard),
    CardCancelled(CardId),
    Options(Vec<String>),                      // stub only
    TurnDone, TurnFailed(String), TurnStopped,
    Exited { error: Option<String> },
}
```

As built in slice 1 (tasks section 4), this differs from the first sketch: `open` never fails synchronously; setup problems arrive as `AgentEvent::Setup`, so the slow checks never block the UI thread. The chat opens a session when the window opens (so setup cards show before the first message), but `claude` itself starts only on the first message, with `--session-id <new uuid>`; later restarts use `--resume <id>`. Usage is not reported in `TurnDone` yet.

Only the new user text is sent each turn, because the CLI keeps the history. `Message` in the UI gains a list of "blocks" (text, tool card, permission/question/plan card), and the current `options` buttons become one kind of block. `SetupProblem` drives the setup cards (`NotInstalled`, `TooOld { found, min }`, `NotSignedIn`, `NoApiKey`, `FolderMissing`).

### 5. Checks before the first message (`src/claude/setup.rs`)
1. Resolve the binary: the path from Options, else `where.exe claude`, else the known install locations (`%USERPROFILE%\.local\bin\claude.exe`, the npm global bin).
2. `claude --version`: parse the leading `MAJOR.MINOR.PATCH` and compare it with `MIN_CLI_VERSION` (default `2.1.337`, see open questions).
3. Plan mode: `claude auth status --json`. Botcito reads only the logged-in boolean and the auth method, and drops the rest of the output unlogged (it may contain the account email). API key mode: check that the credential exists.

The results are cached per Botcito run. "Check again" clears the cache. The whole check runs on the background executor with a 10 s timeout.

### 6. Payment modes and credentials
- **Plan:** the child environment is the user's environment minus `ANTHROPIC_API_KEY` and `ANTHROPIC_AUTH_TOKEN`, so a stray key never silently switches the user to API billing. The user signs in themselves: the button runs `wt.exe claude auth login` (fallback `cmd /k`).
- **API key:** stored with `CredWriteW` as a generic credential `Botcito/AnthropicApiKey` (`windows` crate feature `Win32_Security_Credentials`), so no new crate is needed. It is read with `CredReadW` only at spawn time and put in the child's `ANTHROPIC_API_KEY`. In `-p` mode the CLI uses an `ANTHROPIC_API_KEY` from the environment (Orca's notes confirm that headless Claude bills the environment key). The spike confirmed that an environment key takes priority over an existing plan sign-in (`apiKeySource: "ANTHROPIC_API_KEY"` in `system/init`), so `--bare` is not needed.
- `config.json` gets a `claude` section: `mode` (`plan` | `api_key`), `path`, `default_model`, `default_permission_mode`, `last_folder`. It never holds the key.

### 7. Pet persona
`--append-system-prompt` adds a short text from the locale files: the pet's name, "answer in the user's language", and keep replies short. Claude Code's own system prompt stays in place, so tools and safety behave as in the CLI.

### 8. Sessions index
`%APPDATA%/botcito/sessions.json` holds `[{id, title, folder, created, last_active, temporary:false}]`. Temporary sessions are never written to it and run with `--no-session-persistence`. Past messages for a resumed session are loaded best-effort from Claude Code's transcript file (`%USERPROFILE%\.claude\projects\<encoded folder>\<id>.jsonl`), read-only, and only the `user`/`assistant` text and tool names are shown. This is an internal format, so any parse failure falls back to "Earlier messages can't be shown here" while the conversation still resumes.

### 9. "Continue in terminal"
Botcito ends its own process for the session (interrupt, close stdin, then terminate the Job if the process is still alive after 3 s). It then runs `wt.exe -d <folder> claude --resume <id>`, or `cmd /c start "" /D <folder> cmd /k claude --resume <id>` when `wt.exe` is missing. The session is marked "in terminal". The next message from the chat resumes it with a new process.

### 10. Pet animations
A new `Anim::Waiting` uses row 6. The chat's mapping: `Thinking`/`ToolStarted` play Working; an open card plays Waiting; `TurnDone` plays Review once, then Rest; `TurnFailed`/`Exited` with an error plays Failed; `TurnStopped` plays Rest.

### 11. Model and permission mode pickers
The model list comes from the `initialize` control response when the CLI provides one. Otherwise it is a static list (`default`, `opus`, `sonnet`, `haiku` aliases), shown with the model name reported in `system/init`. Changes between turns go out as `set_model` / `set_permission_mode` control requests. If the CLI rejects one, the change applies at the next process start instead. Permission modes shown: `default` (ask before edits), `acceptEdits`, `plan`, `bypassPermissions` (with a confirmation).

### 12. Esc, selection and copy (added after the slice-1 test)
- Esc is no longer bound to closing the window. The chat's Esc action calls `stop()` when a turn runs and does nothing otherwise; the slash list, when open, takes Esc first to close itself.
- Message text is drawn with a small selectable-text element of our own on top of gpui's text layout (gpui 0.3 has no ready-made selectable text): mouse down/drag/up track a byte range per text run, the selection is painted behind the glyphs, and Ctrl+C copies it. Only one selection exists in the window at a time. Each finished message keeps the existing copy button; code blocks get a small copy button in their corner.

### 13. Slash commands (added after the slice-1 test)
Spike on CLI 2.1.337, `-p` stream-json:
- Local commands (`/context`, `/cost`, `/model`, `/compact`...) answer with an `assistant` message whose `model` is `"<synthetic>"` and with no `stream_event` deltas, then a normal `result`. Slice 1 dropped that text because it only took text from deltas; the session now takes assistant text whenever no deltas were seen for that message id, which covers synthetic messages.
- Interactive-only commands answer the same way with the text "/<name> isn't available in this environment." The chat recognises that sentence and adds a localized note. Unknown commands go to the model as plain text, which answers in its own words.
- The command list comes from the `initialize` control request: its response has `commands: [{name, description, argumentHint}]` (183 on the dev machine, built-ins, user commands and skills included) and `models: [{value, displayName, description}]`, which also feeds the model picker (Decision 11). The response also carries `account` (with the email): Botcito never reads, stores or logs that field. A later `system/commands_changed` event replaces the list.
- To have the list before the first message, `claude` now starts when the chat opens (after the setup checks), not on the first message, and sends `initialize` at once. Startup costs no tokens; the process ends when the chat closes as before.

### 14. Debug override for testing setup cards
Debug builds read `BOTCITO_CLAUDE_PATH` (path to the program to use instead of the real `claude`, e.g. a path that does not exist for the "not installed" card) and `BOTCITO_FAKE_CLAUDE_VERSION` (pretend `claude --version` printed this, e.g. `2.1.100` for the "too old" card). Release builds ignore both. This tests the cards without renaming the real `claude.exe`, which every other Claude Code session on the machine uses. Documented in the README developer section.

## Risks / Trade-offs

- [Anthropic may block or restrict third-party driving of plan logins; see proposal.md] → API key mode is always offered; plan mode is described honestly with a terms link; owner asks Anthropic before release.
- [The stream-json control protocol is not fully documented and can change between CLI versions] → minimum version check; `Unknown` catch-alls; fixtures re-recorded on CLI upgrades; any unhandled control request gets a safe deny/cancel so the CLI never hangs; "Continue in terminal" as fail-safe.
- [`-p` may default to `--bare` in a future release ("will become the default for -p in a future release"), which ignores the plan login] → when that ships, add the CLI's opt-out flag in plan mode; the version check makes the gap visible instead of failing silently.
- [An agent that edits files and runs commands can do damage] → default permission mode "ask before edits"; "allow everything" needs a confirmation; working folder always visible; stop button.
- [Orphan `claude` processes after a crash] → Job Object with kill-on-close.
- [Reading Claude's transcript files relies on an internal format] → best-effort, read-only, graceful fallback.
- [`claude auth status` output includes account details] → only the needed fields are read; output is never logged or stored.
- [Large tool outputs and long sessions slow the gpui list] → tool output collapsed by default and truncated to 200 lines in the card, with the full text copyable.

## Migration Plan

No user data to migrate. Old `config.json` files load with the new `claude` section defaulted (`#[serde(default)]`). Until the user sets up Claude, the chat shows the setup card; the stub backend remains only for tests and debug builds (`BOTCITO_CHAT_STUB=1`).

## Open Questions

- Settled by the spike (task 1.1): the host permission flag is `--permission-prompt-tool stdio`, the control message shapes are as recorded in the fixtures, and an environment API key beats the plan sign-in.
- Product defaults listed in proposal.md (minimum version, setup wording, animation mapping, which session opens by default, Anthropic approval) are proposed defaults pending owner confirmation; changing them only adjusts constants and text.
- **Future, not for this change: pinned private Claude Code CLI.** Should Botcito install and use its own copy of the native claude binary at a fixed, tested version (in its own folder), so a broken new CLI release does not break the app? To research later: whether the native installer supports a custom install path, whether Claude Code license terms allow bundling it in our installer or only downloading it on first run, and whether it still counts as the unmodified binary signed in by the user under the Anthropic terms carve-out (it would share the login in ~/.claude). Not planned now.

## Notes from slice 1 (tasks sections 1 to 4)

- The CLI loads the user's own settings and hooks (`settingSources` default). On the dev machine, user-level SessionStart hooks changed the reply style; that is the user's Claude Code configuration and Botcito does not override it.
- The plan text for `ExitPlanMode` comes from the plan file Write (see Decision 3), not from `input.plan`.
- Slice 1 answers every permission, question and plan request itself with a denial that tells Claude only read-only tools are available; Claude then explains this to the user. Section 5 replaces this with cards.

## Notes from section 5 and the slash commands

- Debug builds also read `BOTCITO_CHAT_SEND` (send a first message when the chat opens) and `BOTCITO_CHAT_DRAFT` (start with text in the input), so cards and the "/" list can be shown and screenshotted without typing into the window. Release builds ignore them; both are in the README developer section.
- Rows for `AskUserQuestion`, `ExitPlanMode` and the plan-file Write are not shown as tool cards; their cards say it all, and the plan file path is internal.
- Text selection works per run with gpui's `TextLayout::index_for_position`; a selection can span runs and messages in reading order (keys `(message, piece, run)`), and Ctrl+C joins the selected parts of each run with line breaks. Dragging over gaps between runs keeps the last position.

## Notes from section 6

- The chat now picks the session id itself (`SessionConfig.session_id`, plus `resume` and `temporary`), so a conversation is listed on its first message without waiting for Claude's `init`.
- Transcripts are found by file name (`<id>.jsonl`) in any folder under `<claude config dir>\projects`, so Botcito does not depend on how Claude Code encodes folder names.
- Continue in terminal ends Botcito's process right away (it is only offered between replies), instead of the interrupt-then-wait sequence first planned: with no reply running there is nothing to interrupt, and the Job Object ends the process tree.
- Debug builds read `BOTCITO_CHAT_ACTIONS` (`new`, `temporary`, `history`, `terminal`) to run these actions at start for scripted screenshots; release builds ignore it.

## Notes from section 7

- The key is stored as UTF-16 in the credential blob (the convention `cmdkey` uses), under `Botcito/AnthropicApiKey`, persisted per machine for the current user.
- Options takes the key from the clipboard instead of a text field, so it is never shown in full or left in an editable field; Options shows only `prefix…last4`.
- A result with HTTP 401 (or "Invalid API key") becomes a setup card (`InvalidApiKey`) with Open Options, instead of a plain failed reply.
- The chat remembers the payment mode its process started with; if Options changes it, the next message starts a new process, so plan mode never runs with a key in its environment.
- A message that fails setup before any reply no longer leaves a history entry, and the conversation gets a new id once the problem is fixed.
