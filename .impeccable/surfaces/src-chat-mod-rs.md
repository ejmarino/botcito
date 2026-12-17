---
version: 1
slug: "src-chat-mod-rs"
primary_target: "src/chat/mod.rs"
related_targets: []
---

# Chat window (src/chat)

Scope: the chat window that opens around the pet on a single click. Mode: Operate.
Audience/job: a Windows user talks to their desktop pet; later an LLM answers.
Constraints: the pet never moves on screen when the window opens or closes; no OS
open animation, panel fades in (pet stays solid); pet sits in the bottom-right
corner and moves/repositions with the window; bilingual en/es; any codex-pet.
Unresolved: double-click action (currently wave); behaviour when the window does
not fit between the pet and the left/top screen edge (clamped, pet slides).

## Direction contract

THESIS: The pet is the assistant, so the chat is built around it, not beside it: the
window materialises around the pet where it stands. Refuses the separate chat-client
window launched from the taskbar.

OWN-WORLD: Category standard executed at Claude/Raycast craft. Warm off-white ground
#faf9f5, user bubble #f0eee6, ink #1f1e1d, muted #6f6b62, hairline #e6e3da, one
action colour #c96442 used only on Send and the focused option. Segoe UI Variable,
14px body at 1.55, 17px semibold headings. 12px panel radius, 8px controls.

STORY: The user clicks the pet, the panel fades in around it, they type in the
composer next to the pet, their message lands as a bubble, the pet works (running
row) and answers in full-width structured text with option buttons they can press.

FIRST VIEWPORT: 420x560 logical panel. 36px top bar with the pet name and close.
Conversation fills the panel width above the pet. Composer (rounded 16px, min 84px
tall) bottom-left, beside the pet; Send inside it, bottom-right. Pet in the
bottom-right corner, protruding past the panel's right edge. Empty state: a short
greeting from the pet plus three suggestion buttons.

FORM: category standard (canon), chosen by the user on round 2. seed:c1ac354a3c8b61cf.
Signature interaction: the open/close handoff, the pet never moves. Motion grammar:
a spark "beam" transition on the panel only (820 ms in, 680 ms out; plain 120/110 ms fades when Windows animations are off; added at the user's request), reply text appears as it streams, pet
state follows codex rows (waiting, running, review, failed).

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
