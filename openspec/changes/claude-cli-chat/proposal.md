# Proposal: Claude Code as the pet's brain

## Why

The chat window around the pet only has a stub backend that returns canned replies. The owner wants the pet to be a real agent that can read and edit files and run commands, and wants users to be able to pay for that with the Claude plan they already have instead of API rates. The exploration (`docs/explore/claude-cli-chat.md`) showed this can be done by driving the user's own installed Claude Code CLI, the way Orca does, with an API key as the second option.

## What Changes

- A new chat backend runs the user's installed, unmodified `claude` program in stream-json mode (input and output) with its control protocol, behind the existing `ChatBackend` trait. The stub stays for tests and for the "not set up" state.
- Two ways to pay, chosen in Options:
  - **Claude plan (subscription)**: Botcito runs `claude` as the user installed it. The user signs in themselves through Claude Code's own sign-in. Botcito never reads, stores or forwards tokens or credentials.
  - **API key**: the user pastes an Anthropic Console key. Botcito stores it in Windows Credential Manager and passes it only to the `claude` process it starts, in that process's environment.
- Setup guidance in the chat when `claude` is missing, too old, or not signed in, with links and a button that opens Claude Code in Windows Terminal so the user signs in there. Botcito never signs in for the user.
- Agent features in the chat window:
  - choosing the working folder;
  - streamed replies, plus cards showing each tool the pet uses;
  - permission cards: allow once, allow for this session, deny with optional feedback;
  - question cards for Claude's `AskUserQuestion` (single choice, multiple choice, free text);
  - plan approval cards for Claude's `ExitPlanMode`;
  - a stop button, and the Esc key, which interrupts a running reply and never closes the chat;
  - selectable and copyable message text, with a copy button per message and per code block;
  - slash commands: the output of commands that print something is shown, interactive-only commands get a clear notice, and typing "/" opens a filterable list of the available commands with descriptions;
  - pickers for model and permission mode.
- Sessions: a history list to resume past conversations, and a temporary session option that lasts only while the chat window is open and never shows in the list.
- A "Continue in terminal" button that opens `claude --resume <id>` in Windows Terminal, as the fail-safe for anything the chat cannot show.
- The pet's animations follow chat state: thinking, waiting for the user, done, failed.
- All new UI text in `locales/en.json` and `locales/es.json`.

### Anthropic terms risk (subscription path, public distribution)

Botcito will be distributed publicly, and Anthropic's docs restrict third-party use of plan logins. As read on 2026-12-16:

- https://code.claude.com/docs/en/agent-sdk/overview: "Unless previously approved, Anthropic does not allow third party developers to offer claude.ai login or rate limits for their products, including agents built on the Claude Agent SDK. Use the API key authentication methods described in the Quickstart instead."
- https://code.claude.com/docs/en/legal-and-compliance: "Anthropic does not permit third-party developers to offer Claude.ai login into their own applications, or to route requests through Free, Pro, Max, or Ultra plan credentials on behalf of their users." and "Moreover, developers may not collect, store, or intermediate Claude.ai credentials or session tokens". There is a carve-out: "Nor does it prevent an end user from signing in to the unmodified Claude Code binary with their own Claude subscription, including where a platform hosts Claude Code as described under *Can customers offer Claude Code in their products?* above." That section also says "The Claude Code binary must not be modified." The page adds: "Anthropic reserves the right to take measures to enforce these restrictions and may do so without prior notice."

The docs do not say whether a desktop app that drives the user's own Claude Code in `-p` stream-json mode counts as ordinary use of Claude Code or as routing requests through plan credentials. **This is a grey area with a real risk**: Anthropic may block it, or may limit or close the accounts of users who use it. Choices that keep Botcito as close to the carve-out as possible:

- Use only the user's own installed, unmodified `claude` binary. Botcito does not bundle, patch or download Claude Code.
- The user signs in through Claude Code's own sign-in, in a terminal. Botcito has no login screen and does not offer "sign in with Claude".
- Botcito never reads, copies, stores or forwards tokens or credential files. It only checks sign-in state through the CLI's own commands and output.
- Botcito does not use the Claude Agent SDK. The SDK sentence above names it explicitly.
- Botcito identifies itself honestly, using the `CLAUDE_CODE_ENTRYPOINT` variable set to `botcito`.
- The API key path is always offered and is described in Options as the supported way. The plan option carries a short notice that links to Anthropic's terms.
- Before a public release, ask Anthropic for approval or clarification (an open question below).

## Capabilities

### New Capabilities
- `claude-connection`: finding and checking the user's Claude Code CLI (installed, version, signed in), the two payment modes (Claude plan, API key with secure storage), the setup guidance, and the rules on credentials.
- `agent-chat`: talking to the pet as an agent through Claude Code: working folder, streamed replies, tool cards, permission, question and plan cards, stop, model and permission mode pickers, and pet animations tied to chat state.
- `chat-sessions`: the session history list, resuming, temporary sessions, and "Continue in terminal".

### Modified Capabilities
- None. There are no main specs yet (`openspec list --specs` is empty). The existing chat window behavior is described in `PRODUCT.md`, not in specs.

## Impact

- Code: `src/chat/backend.rs` (the trait becomes session-based and can send answers back to the backend), `src/chat/mod.rs` (new cards, stop button, pickers, session list), new modules for the CLI process and the protocol, `src/config.rs` (new settings), `src/windows_ui.rs` (Options: Claude section), `src/pet_view.rs` (a waiting animation that uses the codex-pet "waiting" row), `locales/*.json`.
- Dependencies: Windows Credential Manager access (the `windows` crate's `Win32_Security_Credentials` feature, or the `keyring` crate), a folder picker (`rfd` or a Win32 dialog), `uuid` for session ids. There are no runtime dependencies to install besides Claude Code itself.
- User machine: Claude Code CLI, installed and signed in by the user (plan mode), or installed plus an API key (API key mode). Windows Terminal for "Continue in terminal", with a fallback to `cmd`.
- Docs: README and PRODUCT.md mention the new modes and the terms notice.

## Decisions on the open questions

On 2026-12-16 the owner approved this proposal and accepted all five defaults below as written. They are decisions now, not open questions.


1. **Minimum CLI version.** Default: require the version installed on the dev machine (2.1.337) or newer, so Botcito only targets features it was tested against. Detect it with `claude --version` at chat start and cache it per launch; when it is older, show an "update Claude Code" card with the `claude update` command. Owner to confirm the floor.
2. **Not installed / not signed in.** Default: a setup card inside the chat. Missing: explain what Claude Code is, link to the official install page, and offer "Check again". Not signed in: a button opens Windows Terminal running `claude` so the user signs in with Claude's own screens, then "Check again". An option to switch to API key mode is always shown. Botcito never signs in for the user.
3. **Pet animations.** Default: thinking and tool use play "running"; waiting for a permission, question or plan answer plays "waiting" (row 6); a finished turn plays "review" once; errors play "failed". Owner to confirm.
4. **Which session the chat opens with.** Default: continue the most recent saved session if it was active in the last 8 hours, otherwise start a new one. Owner to confirm the rule and the 8 hours.
5. **Approval from Anthropic.** Ask Anthropic for written approval or clarification for the plan mode before public release? Default: yes, and the release that ships plan mode waits for the answer or ships with API key mode only.

## Future open question (not part of this change)

- **Future, not for this change: pinned private Claude Code CLI.** Should Botcito install and use its own copy of the native claude binary at a fixed, tested version (in its own folder), so a broken new CLI release does not break the app? To research later: whether the native installer supports a custom install path, whether Claude Code license terms allow bundling it in our installer or only downloading it on first run, and whether it still counts as the unmodified binary signed in by the user under the Anthropic terms carve-out (it would share the login in ~/.claude). Not planned now.
