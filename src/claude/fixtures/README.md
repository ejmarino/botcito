# Claude Code stream-json fixtures

Recorded on 2026-12-16 with Claude Code **2.1.337** on Windows (model `haiku`, plan-mode runs switched to sonnet by themselves). They come from a throwaway driver script (not in the repo). Each run started:

```
claude -p --input-format stream-json --output-format stream-json --verbose
       --include-partial-messages --model haiku --permission-prompt-tool stdio [extra]
env CLAUDE_CODE_ENTRYPOINT=botcito, cwd = a scratch folder with notes.txt
```

Line format: `<< ` + a JSON line Claude wrote on stdout, `>> ` + a JSON line we wrote on stdin.

## Scrubbing

The raw recordings were cleaned before committing:
- paths: the user folder became `C:\Users\user`, the scratch folder `C:\Users\user\work`, and the Claude config folder `C:\Users\user\.claude`;
- removed: account fields (email, org), `credential_expires_at`, socket and memory paths, and hook output (`hook_started`, `hook_response`, `hook_progress`, `informational`, `commands_changed`), because hooks print the developer's own settings;
- in `system/init`, the `tools` list was cut to 12 entries, and the MCP, slash command, agent, skill and plugin lists were emptied;
- thinking signatures became `SIG`. Streamed deltas were joined, scrubbed and split again, so chunk boundaries differ from the originals.

## Files

| File | What it shows |
|---|---|
| `read.ndjson` | Read tool use with no permission prompt (reads inside cwd are allowed in `default` mode), then the reply |
| `perm-allow.ndjson` | `can_use_tool` for Write answered allow; file created |
| `bash-deny.ndjson` | `can_use_tool` for Bash answered deny with a message; Claude reports the denial |
| `bash-session.ndjson` | Bash answered allow with `updatedPermissions` = the suggestions with `destination: "session"` |
| `ask-single.ndjson` | `AskUserQuestion` single choice answered through `updatedInput.answers` |
| `ask-multi.ndjson` | `AskUserQuestion` multiSelect answered with a comma-joined string |
| `plan-approve.ndjson` | `--permission-mode plan`: plan file Write request, `AskUserQuestion`, `ExitPlanMode` allowed |
| `plan-reject.ndjson` | `--permission-mode plan`: `ExitPlanMode` denied twice with feedback |
| `interrupt.ndjson` | `interrupt` control request sent mid-stream, then its control_response, then `result` with `subtype: error_during_execution` and `terminal_reason: aborted_streaming` |
| `error.ndjson` | bad `--model`: `result` with `is_error: true` but `subtype: success`, `api_error_status: 404` |
| `resume.ndjson` | `--resume <id of read.ndjson>`: Claude remembers the earlier Read |
| `nopersist.ndjson` | `--no-session-persistence --session-id <uuid>`: works, and no transcript file is written |
| `mcp-remember.ndjson` | Recorded 2026-12-17 with `--mcp-config` declaring an in-process `{"type":"sdk","name":"botcito"}` server and `--allowedTools mcp__botcito__remember mcp__botcito__forget`: the `mcp_message` control requests (`initialize`, `notifications/initialized`, `tools/list`, `tools/call`) answered by hand with `mcp_response`, the `mcp__botcito__remember` tool use and its `tool_result`. Our `initialize` and its reply are left out. See the spike notes in `openspec/changes/pet-personality-memory/design.md` |
| `apikey-fake.ndjson` | plan sign-in present plus a fake `ANTHROPIC_API_KEY` in env: `apiKeySource: "ANTHROPIC_API_KEY"`, result "Invalid API key" |

## Answers for the design

1. **Flag for host permission prompts:** `--permission-prompt-tool stdio`. With only `--permission-prompts host`, no `control_request` arrived; the CLI denied the write by itself ("Claude requested permissions to write ... but you haven't granted it yet"). No `initialize` control request is needed first.
2. **Control message shapes** (confirmed):
   - CLI to us: `{"type":"control_request","request_id":"<uuid>","request":{"subtype":"can_use_tool","tool_name","display_name","input","description"?,"permission_suggestions"?:[...],"blocked_path"?,"tool_use_id","requires_user_interaction"?:true}}`.
     `requires_user_interaction: true` is set for `AskUserQuestion` and `ExitPlanMode`.
   - Our answer: `{"type":"control_response","response":{"subtype":"success","request_id":"<same>","response":{"behavior":"allow","updatedInput":{...},"updatedPermissions"?:[...],"toolUseID":"<tool_use_id>"}}}`, or `{"behavior":"deny","message":"...","toolUseID":...}`.
   - `AskUserQuestion` answers: `updatedInput = input + {"answers": {"<question text>": "<label>"}}`; multiSelect uses the labels joined with `", "`.
   - Suggestions come as `addRules` (destination `localSettings`), `addDirectories` and `setMode` (destination `session`). "Allow for this session" sends them back with `destination: "session"`.
   - Interrupt: we send `{"type":"control_request","request_id":"<ours>","request":{"subtype":"interrupt"}}`; the CLI answers with a `control_response` with the same `request_id`.
3. **API key priority:** an `ANTHROPIC_API_KEY` in the environment wins over the plan sign-in in `-p` mode (`apiKeySource` in `system/init` shows which one is used: `"none"` means the plan sign-in). So plan mode must strip that variable, and API key mode does not need `--bare`.

## Other findings

- The final `result` line has `type: "result"`, but the key is not the first one in the object; parse by key, not by prefix.
- `result.is_error` is the failure signal. `subtype` can be `success` even on an API error.
- `system/init` reports `claude_code_version`, `model`, `permissionMode` and `apiKeySource`.
- The user's own hooks and settings run (SessionStart hooks print a lot of `system` lines). Unknown system subtypes must be ignored.
- **Plan mode:** `ExitPlanMode` arrives with `input: {}`. The plan text is in the plan file that Claude wrote just before, under `<claude config dir>\plans\*.md`, and the CLI asks permission for that Write. Section 5 must take the plan text from that Write (or read the file), not from `input.plan` as design.md assumed.
- `--replay-user-messages` was not needed and is not used.
