# Product

<!-- impeccable:product-schema 1 -->

## Platform

windows

Native Windows desktop app (not web). Rust + gpui 0.3 with small Win32 helpers
in `src/platform.rs`. None of the web/ios/android/adaptive values apply.

## Users

General Windows users who install Botcito (per-user Inno Setup installer) and
keep a pet on their desktop while they work. Confirmed: public distribution, not
an internal tool.

## Product Purpose

Botcito is a desktop pet that lives above the user's windows and loads pets in
the codex-pet format (the pets made for OpenAI Codex). It ships with two bundled
pets, Otto and Gesia. The pet is playful company first: it idles, blinks, sleeps,
can be dragged, launched with a slingshot, and runs from the cursor when annoyed.

Next step (branch `feature/chat-window`): the pet becomes a conversational
assistant. A chat window lets the user talk to the pet; later the pet is backed
by an LLM and the window only relays text both ways.

## Positioning

The assistant is the pet itself, not a separate app. The chat opens around the
pet where it already stands, so the conversation feels like talking to the
character on the desktop rather than launching a chat client.

## Operating Context

- The pet floats in a borderless, transparent, always-on-top window with no
  taskbar button; transparent pixels click through.
- By default it sits in the bottom-right corner above the taskbar; the user can
  drag it anywhere and the position persists.
- Existing click semantics: click wakes a sleeping pet; click while awake makes
  it wave; 10 rapid clicks in a row (configurable) trigger stalked mode;
  Ctrl+press (configurable) starts the slingshot.
- Tray icon with Options, About and Quit. Settings live in
  `%APPDATA%\botcito\config.json`. UI in English and Spanish (follows Windows).

## Capabilities and Constraints

- Chat window (confirmed requirements):
  - Opens on a single click on the pet, after waiting a short interval to rule
    out a second click (double-click).
  - No Windows open/minimize animation (nothing flying in from the taskbar). It
    appears instantly, or at most fades in from transparent to opaque.
  - The pet sits in the window's bottom-right corner. The transition must be
    seamless: the pet does not move on screen; the window appears around it.
  - Once open, the pet belongs to the window: moving or resizing the window
    moves or repositions the pet.
  - The chat area sits above the pet.
- Backend: a chat backend trait with a stub implementation (echo / canned
  replies with a delay) in this branch; a real LLM is plugged in later without
  touching the UI. Provider is undecided.
- Undecided: what a double-click does; how the window behaves when the pet is
  too close to the left/top screen edge for the window to fit.

## Brand Commitments

- Name: Botcito. Bundled pets: Otto (orange robot) and Gesia (blue-haired
  AI assistant). Pet art comes from codex-pet spritesheets; any pet folder can be
  loaded, so UI must not assume a specific character.
- Bilingual UI (en/es) through `locales/*.json`; every new string needs both.
- Chat window follows the AI-assistant category standard on purpose (chosen
  2026-12-16): the user's message sits in a bubble, the pet's reply is a
  full-width document that can hold structure (headings, lists, diagrams,
  option buttons). Quality bar: Claude desktop app and Raycast AI.

## Evidence on Hand

- Bundled pets: `assets/pets/otto/`, `assets/pets/gesia/`.
- Screenshots of the pet: `docs/screenshots/`.
- No users, testimonials or metrics exist; do not invent any.

## Product Principles

1. The pet is the protagonist; UI around it stays secondary and never covers or
   displaces it unexpectedly.
2. Spatial continuity: the pet never jumps. Every mode change keeps it where the
   user last saw it.
3. Never steal focus or get in the way of the user's work unless they asked for
   it (the pet window is `WS_EX_NOACTIVATE`; the chat takes focus only because
   the user opened it).
4. Works with any codex-pet, not just the bundled ones.
