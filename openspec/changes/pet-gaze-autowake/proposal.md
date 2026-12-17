# Proposal

## Why

The codex-pet format now has a v2 atlas with 16 "look direction" poses, and the owner has drawn v2 versions of Otto and Gesia. Botcito ignores those rows, so the pets can't react to where the user is working. A sleeping pet also stays asleep until clicked, so it feels inert. The exploration in `docs/explore/pets-v2-gaze.md` compared the guide, the owner's packages and today's code, and recommends the plan below.

## What Changes

- **codex-pet v2 loading**: Botcito reads rows 9 and 10 (16 look poses, 0° = up, clockwise, 22.5° steps) when the spritesheet has 11 rows and all 16 look cells are present. `spriteVersionNumber` is read but the image decides. v1 pets, and v2 pets with missing look cells, load and behave exactly as today. The 7-frame idle row in the owner's v2 art loads, and the blink keeps the guide's 6 frames.
- **Bundled Otto and Gesia updated to v2**: their `pet.json` and `spritesheet.webp` are replaced by the owner's v2 packages (copied as data only). Each `personality.md` stays. The binary grows by about 3 MB.
- **Gaze follows the mouse while awake**: after the mouse has been moving for more than 0.6 s, a v2 pet turns to look at the pointer. It keeps following until the mouse has been still for 2 s. Near the pet (deadzone) it shows its idle face. It turns one pose at a time. It never runs while asleep, falling asleep, being dragged, in the slingshot or stalked modes, walking home, or while a one-shot animation plays. It never runs while a chat window exists (open or minimized); the chat pet keeps today's animations. Blinking pauses while it gazes.
- **Global mouse position by polling**: `GetCursorPos` on the existing pet ticker, only while the pet is awake and only for pets with look poses. There is no global hook.
- **Gaze option**: "Follow the mouse with its eyes" in Options (en/es), on by default.
- **Waking on its own**: while asleep, the pet wakes up by itself after a configurable interval: Off or 5 to 60 minutes, 15 by default, randomized ±25%. It uses a calm "stir" animation. With no activity it falls asleep again after the normal "Fall asleep after" time. The Options row and its strings are added in en and es.
- **Activity defined**: clicks, double-clicks, drags, slingshot and stalked interactions, the chat being open, and chat activity (sending, reply events, cards) reset the fall-asleep timer. Mouse movement elsewhere on the screen does not. Chat activity while the chat is minimized is new.
- `docs/codex-pet-format.md` documents v2 support and the new behaviour table.

## Capabilities

### New Capabilities
- `pet-format-v2`: loading codex-pet v2 look rows alongside v1, with fallback rules, and the bundled pets shipped as v2.
- `pet-gaze`: when the pet follows the mouse with its look poses, how it chooses a pose, how it yields to other states, the option, and the cost limits of tracking the pointer.
- `pet-auto-wake`: waking on its own from sleep, its setting, and what counts as activity for falling asleep again.
- `chat-pet-states`: what the pet shows while the chat is open (idle, review while the user types, running while Claude works, failed when something goes wrong). Added by the owner during apply.

### Modified Capabilities
<!-- None: openspec/specs/ is empty. -->

## Impact

- `src/pet.rs`: manifest field, look rows, `Pet::look`, updated bundled-layout test.
- New `src/gaze.rs`: a pure tracker (movement streak, stillness, angle to pose, hysteresis, stepping) with unit tests.
- `src/pet_view.rs`: gaze state, auto-wake timer, `Stir` animation, activity rules; `src/chat/mod.rs`: reporting chat activity to the pet view while minimized; the chat renderer passes plain cells.
- `src/config.rs`: `gaze_follow: bool` (default true), `auto_wake_minutes: u32` (default 15, 0 = off). Older config files load with these defaults.
- `src/windows_ui.rs`: two Options rows. `locales/en.json` and `locales/es.json`: new strings.
- `assets/pets/otto`, `assets/pets/gesia`: v2 `pet.json` and `spritesheet.webp`.
- `docs/codex-pet-format.md`.
- No new crates. No new Win32 APIs beyond `GetCursorPos`, which is already used.
