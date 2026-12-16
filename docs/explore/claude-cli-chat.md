# Explore: driving the local Claude Code CLI from the Botcito chat

Status: exploration only (OpenSpec explore). No change has been proposed and no app code was changed.
Date: 2026-12-16. Branch: `feature/chat-window`.

## The idea

The chat window around the pet should talk to Claude through the Claude Code client that is already installed and signed in on the user's machine, not through the Anthropic API. The user would then use their fixed-price Claude plan instead of paying API rates. Orca (https://github.com/stablyai/orca) does this, so we looked at how.

```
 +-----------------------+        stdin: user messages, control responses
 |  Botcito chat window  | -----------------------------------------------+
 |  (gpui, Rust)         |                                                |
 |                       | <--- stdout: NDJSON events, control requests --+
 +-----------------------+                                                |
           ^                                                              v
           |  ChatBackend trait                              +-------------------------+
           +-----------------------------------------------> |  claude.exe  (user's     |
                                                             |  install, user's login)  |
                                                             +-------------------------+
```

## 1. How Orca's chat mode drives Claude Code

Orca has two modes for one agent conversation: the raw CLI in a terminal (node-pty + xterm), and a "Chat UI" (README, section "Chat or Terminal"). A conversation can move between the two because both use the same Claude session id and transcript.

### Mechanism: the Claude Agent SDK, pointed at the user's own `claude` binary

Orca does not hand-parse the CLI protocol. It uses the official TypeScript Claude Agent SDK (`@anthropic-ai/claude-agent-sdk` pinned to `0.3.346` in `package.json`) and makes the SDK spawn the user's installed CLI instead of the SDK's bundled one.

- `src/main/claude/claude-agent-sdk-loader.ts` lazy-imports the SDK.
- `src/main/claude/claude-stream-json-connection.ts` (`openClaudeStreamJsonConnection`) calls `query({ prompt: inbox.messages, options })` with:
  - `pathToClaudeCodeExecutable`: the user's resolved CLI (comment: "the SDK falls back to a bundled binary that is not installed");
  - `spawnClaudeCodeProcess`: Orca's own spawner, so Orca owns the child process (PID tracking, Windows `.cmd` quoting, kill and exit proof), see `src/main/claude/child-process/claude-agent-sdk-process-spawn.ts`;
  - `canUseTool`, `onElicitation`, `onUserDialog` callbacks for interactive pieces;
  - an async iterable of user messages (`sdk-transport/claude-agent-sdk-user-message-queue.ts`), so one long-lived process gets many turns (streaming input mode).
- Env hygiene before spawn: `withoutRejectedClaudeApiKey` (`configuration/claude-rejected-api-key.ts`) removes `ANTHROPIC_API_KEY` when the user rejected it in Claude's own config, because "Non-interactive Claude bills even rejected API keys; omit them to match the TUI's login". `withOrcaClaudeChatEntrypoint` (`src/shared/agent-launch/startup/claude-chat-entrypoint.ts`) sets `CLAUDE_CODE_ENTRYPOINT=orca`, so Anthropic can see the traffic comes from Orca.
- Base options (`structured/launch/claude-structured-launch-resolution.ts`, `CLAUDE_STRUCTURED_BASE_OPTIONS`): `includePartialMessages: true`, `systemPrompt: { type: 'preset', preset: 'claude_code' }`, the user's setting sources, and the extra CLI flag `--replay-user-messages`.

Under the SDK this is `claude -p --input-format stream-json --output-format stream-json --verbose --include-partial-messages ...` with a JSON control protocol on the same pipes (the SDK adds the permission-prompt routing flag itself; the installed CLI 2.1.337 also lists `--permission-prompts host|none`, "Who answers permission prompts with --print: host (the SDK host or --permission-prompt-tool) or none").

### How each interactive piece is mapped

| CLI piece | Orca's handling | Files |
|---|---|---|
| Streaming text, thinking | `stream_event` frames (`message_start`, `content_block_delta` with text/thinking/input_json deltas) are folded into journal rows; full `assistant`/`user`/`result` messages close them | `structured/journal/claude-streamed-block-identity.ts`, `claude-streamed-text-checkpoints.ts`, `claude-streamed-thinking.ts`, `claude-structured-journal-translation.ts` |
| Tool permission request | SDK `canUseTool(toolName, input, {requestId, toolUseID, suggestions, title, description, decisionReason, blockedPath, signal})` registers a "prompt card" and awaits the user's pick. Picks: allow, allow for session (sends the CLI's `suggestions` back as `updatedPermissions` with destination `session`), deny with optional feedback text, cancel. Malformed requests are denied. If the CLI withdraws the request (`signal` aborts) the card is removed and no answer is written | `structured/permissions/claude-structured-inbound-control.ts`, `claude-permission-presentation.ts`, `claude-prompt-registry.ts`, `structured/journal/claude-structured-prompt-replies.ts` |
| AskUserQuestion | Arrives through the same `canUseTool` callback with tool name `AskUserQuestion`; never auto-approved. The card shows the questions and options (single or `multiSelect`, plus free "other" text). The answer is sent as `{behavior: 'allow', updatedInput: {...input, answers: {questionId: value or [values]}}}` | `claude-structured-inbound-control.ts` (`USER_ANSWERED_TOOLS`), `claude-structured-prompt-replies.ts` (`questionResponse`) |
| Plan approval | `ExitPlanMode` through `canUseTool`; the plan text (`input.plan`, `planFilePath`) becomes the card subject. Approve = allow, then switch permission mode back to the build mode (`setPermissionMode`). Reject = deny with "The user asked you to keep planning..." plus the user's feedback | `claude-permission-presentation.ts` (`claudePermissionSubject`), `structured/permissions/claude-plan-approval-mode.ts` |
| MCP forms (elicitation) | `onElicitation` shows a form card; no card means `decline` | `structured/permissions/claude-mcp-elicitation.ts` |
| Other dialogs | `onUserDialog` always answers `cancelled`; `supportedDialogKinds: []` tells the CLI to send none | `claude-structured-inbound-control.ts` |
| Stop button | Control request `interrupt` (optionally `cancelQueued`) via the SDK's `query.interrupt()` | `sdk-transport/claude-agent-sdk-control-requests.ts` |
| Model, effort, permission mode, fast mode | Control requests `setModel`, `setPermissionMode`, `applyFlagSettings`; model list from `supportedModels` | `structured/launch/claude-structured-options.ts`, `structured/permissions/claude-permission-picks.ts` |
| Resume / fork | `resume: <sessionId>`; rewind uses `resume` + `resumeSessionAt` + `forkSession: true` | `claude-structured-launch-resolution.ts` |
| "Full access" | Launch with bypass permissions; `canUseTool` then auto-allows everything except AskUserQuestion and ExitPlanMode | `claude-structured-inbound-control.ts`, `claude-full-access-policy.ts` |

Size note: `src/main/claude` alone is several hundred files. Most of it is Orca-specific (relay daemon that keeps agents alive across app restarts, journals, sub-agents, mobile). The core idea Botcito needs is small: spawn, stream events, answer control requests.

## 2. Orca's license

`LICENSE`: **MIT License**, "Copyright (c) 2026 Lovecast Inc." (`package.json` has no separate license field.)

Key terms (quoted): "Permission is hereby granted, free of charge, to any person obtaining a copy of this software ... to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software", on condition that "The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software." No warranty.

What that means for us:
- Copying, adapting or porting Orca code to Rust is allowed, including in a closed or commercial app.
- If we copy or closely port a substantial portion, we must ship Orca's copyright notice and the MIT text (for example in a `THIRD_PARTY_NOTICES` file and the installer/About). Using the ideas only (protocol knowledge, UX patterns) needs no notice, but a notice is cheap and polite.
- Orca's code is TypeScript built on Anthropic's SDK, so a Rust port would mostly be re-implementing the SDK's wire protocol, which is Anthropic's, not Orca's. The Agent SDK itself has its own license and terms (governed by Anthropic's Commercial Terms, see section 4); we did not copy any of it.

## 3. Options for Botcito (Rust)

```
 A) Direct stream-json         B) SDK sidecar                    C) Embedded terminal
 Botcito --pipes--> claude     Botcito --pipes--> node/python    Botcito --ConPTY--> claude (TUI)
                               sidecar --SDK--> claude           (render VT output in gpui)
```

| | A. Spawn `claude` with stream-json, parse in Rust | B. Agent SDK sidecar (TS or Python) | C. PTY terminal (fail-safe) |
|---|---|---|---|
| Needs on user machine | Claude Code CLI, signed in | CLI + Node (or Python) runtime, or a bundled single-file sidecar (bun/pkg/pyinstaller, ~50-100 MB) | CLI, signed in |
| Effort | Medium: NDJSON reader/writer, event enum with serde, control request/response correlation, process lifetime | Medium-high: second language and build, IPC protocol of our own between Rust and sidecar, packaging in Inno Setup | High for a good result: ConPTY + a VT parser (`vte`/`alacritty_terminal`) + a gpui text grid renderer, keyboard mapping |
| Robustness | Control protocol is used by the SDKs but the CLI-side wire format is documented only through the SDK; it can change with CLI updates. We must track CLI versions | Best: the SDK is Anthropic's supported interface and absorbs protocol changes. Pin the SDK version | Very robust (it is the real UI), but no structure: we cannot make cards out of it |
| Permission prompts | `control_request` (`can_use_tool`) on stdout, we write a `control_response` allow/deny/updatedInput | `canUseTool` callback in the sidecar, forwarded to Rust over our IPC | Shown as the CLI's own TUI menu; the user answers with keys |
| AskUserQuestion / plan | Same `can_use_tool` path, tool names `AskUserQuestion` / `ExitPlanMode` | Same, via `canUseTool` | CLI TUI |
| Fits "pet chat" UX | Yes | Yes | Poor (a terminal inside a pet bubble) |
| Fits the codebase | Good: `futures`, `serde_json` already in Cargo.toml; `ChatBackend`/`ReplyEvent` already streams | Adds a runtime and a process to supervise | New heavy UI component |

A cheap middle ground for A: start with plain one-shot turns (`claude -p --output-format stream-json --verbose --include-partial-messages --resume <id>`) and permission mode `dontAsk` or a tight `--allowedTools` list, so no prompts are needed at all; add the interactive control protocol later.

Recommendation: **A**, built behind the existing `ChatBackend` trait, with the read-only/limited-tools start above. Keep C as a later "open in terminal" button that simply launches `claude --resume <id>` in Windows Terminal (no embedding), which gives the fail-safe for almost no effort. B only if A's protocol proves too unstable in a spike.

## 4. Terms and policy (read 2026-12-16)

What Anthropic's docs say, verbatim:

- Agent SDK overview, https://code.claude.com/docs/en/agent-sdk/overview: "Unless previously approved, Anthropic does not allow third party developers to offer claude.ai login or rate limits for their products, including agents built on the Claude Agent SDK. Use the API key authentication methods described in the Quickstart instead."
- Legal and compliance, https://code.claude.com/docs/en/legal-and-compliance, "Authentication and credential use":
  - "OAuth authentication is intended exclusively for purchasers of Claude Free, Pro, Max, Ultra, Team, and Enterprise subscription plans and is designed to support ordinary use of Claude Code and other native Anthropic applications."
  - "Developers building products or services that interact with Claude's capabilities, including those using the Agent SDK, should use API key authentication through Claude Console or a supported cloud provider."
  - "Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users."
  - "Moreover, developers may not collect, store, or intermediate Claude.ai credentials or session tokens"
  - Carve-out: "Nor does it prevent an end user from signing in to the unmodified Claude Code binary with their own Claude subscription, including where a platform hosts Claude Code as described under *Can customers offer Claude Code in their products?* above." That section also says "The Claude Code binary must not be modified" and "Customers may not pay for, resell, or intermediate Claude usage on their end users' behalf."
  - "Advertised usage limits for Pro, Max, and Ultra plans assume ordinary, individual usage of Claude Code and the Agent SDK." and "Anthropic reserves the right to take measures to enforce these restrictions and may do so without prior notice."
- Consumer Terms (effective Oct 8, 2025), https://www.anthropic.com/legal/consumer-terms, section 3: you may not, "Except when you are accessing our Services via an Anthropic API Key or where we otherwise explicitly permit it", access the Services "through automated or non-human means, whether through a bot, script, or otherwise."
- Headless docs, https://code.claude.com/docs/en/headless: `--bare` mode does not use the claude.ai login ("In this mode, Claude Code doesn't use your claude.ai login, your Console login, or the `CLAUDE_CODE_OAUTH_TOKEN` variable") and "`--bare` is the recommended mode for scripted and SDK calls ... and will become the default for `-p` in a future release."

Plain risk assessment (no guessing beyond the text):
- **Using the Agent SDK (option B) with the user's subscription in a distributed app directly conflicts with the SDK overview sentence**, unless Anthropic approves it.
- **Option A** (Botcito spawns the unmodified, user-installed `claude` binary that the user signed into themselves; Botcito never sees or stores a token) is closest to the carve-out wording. But the docs do not explicitly say whether a third-party GUI that drives that binary in `-p` stream-json mode counts as "ordinary use of Claude Code" or as a product that "routes requests through" plan credentials. That is a grey area. Orca does exactly this today and identifies itself with `CLAUDE_CODE_ENTRYPOINT=orca`; that is evidence of practice, not of permission.
- **Future breakage risk**: if `-p` defaults to `--bare`, the subscription login stops being used in `-p` mode unless we pass the flag that turns bare off. Watch the CLI changelog.
- **Personal use** by the owner on their own machine is the lowest-risk case. **Shipping Botcito publicly with "uses your Claude plan" as a feature is the risky case**; the safe paths are an API key option, or asking Anthropic for approval.
- Option C (user types into the real Claude Code TUI in a terminal) is plainly "ordinary use of Claude Code".

## 5. Mapping CLI events to the Botcito chat window

What exists now (`src/chat/`):
- `backend.rs`: `ChatBackend::reply(pet_name, history, cx) -> UnboundedReceiver<ReplyEvent>`, events `Delta(String)`, `Options(Vec<String>)`, `Done`, `Error(String)`; `StubBackend` only.
- `mod.rs`: messages with `Role::User | Pet`, statuses `Streaming | Done | Failed`, Markdown rendering (`markdown.rs`), option buttons (label is sent as a new user message), retry on failure, copy button, pet animations `Working / Review / Failed`, auto-scroll.
- Not there: stop button, tool cards, permission cards, question forms, plan view, model/effort picker, session id/resume, settings for the CLI path.

Mismatch to fix: the trait sends the whole `history` each turn (stateless API style). Claude Code is stateful; the backend should keep the session id (or a live process) and send only the new message. The trait needs a session handle and a way to send answers back (permission/question replies, interrupt).

| CLI event / need | GUI piece | Now | Needed |
|---|---|---|---|
| `system/init` (session id, model, tools, permission mode) | hidden; store session id; show model in top bar | no | new |
| `stream_event` text delta | streaming Markdown in pet reply | yes (`Delta`) | map |
| thinking delta | collapsible "thinking" line or pet "thinking" animation | partial (`Working` anim) | optional |
| `assistant` tool_use + `user` tool_result | compact tool card (icon, "Read src/x.rs", status, expandable output) | no | new |
| `can_use_tool` request | permission card: title/description, Allow, Allow for session, Deny (+ optional reason) | no | new |
| `AskUserQuestion` | question card: options as buttons (radio/checkbox for multiSelect), "Other" text field, Submit | partial (`Options` buttons send text as a new message, not an answer) | new reply path |
| `ExitPlanMode` | plan card: Markdown plan, Approve / Keep planning (+ feedback) | no | new |
| `result` (success, error, usage, cost) | end of turn (`Done`), errors as `Failed`, optional usage line | yes (`Done`/`Error`) | map |
| auth / rate-limit errors | friendly error with "Open terminal to sign in" | partial (`Failed`) | text |
| Stop | stop button in composer while streaming, sends `interrupt` | no | new |
| model / effort | picker in top bar or settings (`--model`, `--effort` at launch, or `set_model` live) | no | new |
| CLI missing / not logged in | setup state in chat with "Install / Sign in" help, opens a terminal running `claude` | no | new |

## Open questions for the owner

1. Audience: personal use only, or public distribution? This decides how much of the terms risk in section 4 is acceptable, and whether an API-key option is required.
2. What is the pet for: a companion chat, or a coding agent that can read and edit files and run commands? Claude Code is a coding agent; for a companion we would run it with no or read-only tools, in a neutral working folder, and with a pet persona added to the system prompt (`--append-system-prompt`).
3. If tools are allowed: which folder does the pet work in, and do we start with no permission prompts (fixed safe tool list) or build the full permission/question/plan cards from day one?
4. Option A (direct stream-json in Rust) as the recommended path, with a "continue in terminal" fail-safe instead of an embedded terminal: agreed?
5. Session model: one long-lived Claude session per pet, a new session per chat window opening, or a history list?
6. Minimum Claude Code version to support, and what to show when `claude` is not installed or not signed in.
