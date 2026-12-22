# Product

<!-- impeccable:product-schema 1 -->

## Platform

windows

Native Windows desktop app (not web). Rust + gpui 0.3 with small Win32 helpers
in `src/platform.rs`. None of the web/ios/android/adaptive values apply.

## Users

General Windows users who install Botcito (per-user Inno Setup installer) and
keep an assistant on their desktop while they work. Confirmed: public distribution, not
an internal tool.

## Product Purpose

Botcito is a desktop assistant that lives above the user's windows and loads
characters in the codex-pet format (the pets made for OpenAI Codex). The UI calls
them "assistants" ("asistentes"), never "pets"; "codex-pet" only names the format.
It ships with three, Otto, Gesia and Vera, which are treated like any other. It is playful company first: it idles, blinks, sleeps,
can be dragged, launched with a slingshot, and plays catch with the cursor.

Next step (branch `feature/chat-window`): it becomes conversational.
A chat window lets the user talk to the assistant; later it is backed
by an LLM and the window only relays text both ways.

## Positioning

The assistant is the character itself, not a separate app. The chat opens around
it where it already stands, so the conversation feels like talking to the
character on the desktop rather than launching a chat client.

## Operating Context

- The assistant floats in a borderless, transparent, always-on-top window with no
  taskbar button; transparent pixels click through.
- By default it sits in the bottom-right corner above the taskbar; the user can
  drag it anywhere and the position persists.
- Existing click semantics: click wakes a sleeping assistant; click while awake makes
  it wave; Ctrl+press (configurable) starts the active interaction, and Ctrl+right
  press opens the list to choose it. Interactions are plugins: the slingshot (active
  at first) and "Catch me if you can" come with Botcito, and users can add others.
- Options has three tabs: General, Assistants (the list, importing a zip, the
  animations, personality and memory of the chosen one, and the settings for all),
  and Interactions (the keys, the active one, and every plugin with its settings).
- Tray icon with Options, About and Quit. Settings live in
  `%APPDATA%\botcito\config.json`. UI in English and Spanish (follows Windows).

## Capabilities and Constraints

- Chat window (confirmed requirements):
  - Opens on a single click on the assistant, after waiting a short interval to rule
    out a second click (double-click).
  - No Windows open/minimize animation (nothing flying in from the taskbar). It
    appears instantly, or at most fades in from transparent to opaque.
  - The assistant sits in the window's bottom-right corner. The transition must be
    seamless: the assistant does not move on screen; the window appears around it.
  - Once open, the assistant belongs to the window: moving or resizing the window
    moves or repositions the assistant.
  - The chat area sits above the assistant.
- Backend: a chat backend trait with a stub implementation (echo / canned
  replies with a delay) in this branch; a real LLM is plugged in later without
  touching the UI. Provider is undecided.
- Undecided: what a double-click does; how the window behaves when the assistant is
  too close to the left/top screen edge for the window to fit.

## Brand Commitments

- Name: Botcito. Bundled assistants: Otto (orange robot), Gesia (blue-haired
  AI assistant) and Vera (blue blob with antennae). The art comes from codex-pet spritesheets. Any package can be
  installed, so the UI must not assume a specific character.
- Bilingual UI (en/es) through `locales/*.json`; every new string needs both.
- Chat window follows the AI-assistant category standard on purpose (chosen
  2026-12-16): the user's message sits in a bubble, the assistant's reply is a
  full-width document that can hold structure (headings, lists, diagrams,
  option buttons). Quality bar: Claude desktop app and Raycast AI.

## Evidence on Hand

- Bundled assistants: `assets/pets/otto/`, `assets/pets/gesia/`, `assets/pets/vera/`.
- Screenshots of the assistant: `docs/screenshots/`.
- No users, testimonials or metrics exist; do not invent any.

## Product Principles

1. The assistant is the protagonist; UI around it stays secondary and never covers or
   displaces it unexpectedly.
2. Spatial continuity: the assistant never jumps. Every mode change keeps it where the
   user last saw it.
3. Never steal focus or get in the way of the user's work unless they asked for
   it (the pet window is `WS_EX_NOACTIVATE`; the chat takes focus only because
   the user opened it).
4. Works with any codex-pet, not just the bundled ones.
