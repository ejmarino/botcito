---
name: Botcito
description: A desktop pet whose chat window opens around it, at Claude desktop and Raycast AI craft.
colors:
  ground: "#faf9f5"
  bubble: "#f0eee6"
  ink: "#1f1e1d"
  muted: "#6b675e"
  placeholder: "#77736a"
  hairline: "#e6e3da"
  control-border: "#d6d2c6"
  control-border-strong: "#b3ad9f"
  surface: "#ffffff"
  hover: "#f3f1ea"
  code-bg: "#efece3"
  accent: "#c96442"
  accent-hover: "#b5583a"
  selection: "#c964423d"
  scrollbar: "#1f1e1d33"
  error: "#b3261e"
typography:
  headline:
    fontFamily: "Segoe UI Variable Display, Segoe UI, sans-serif"
    fontSize: "17px"
    fontWeight: 600
    lineHeight: "23px"
  title:
    fontFamily: "Segoe UI Variable Text, Segoe UI, sans-serif"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: "21px"
  body:
    fontFamily: "Segoe UI Variable Text, Segoe UI, sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: "21px"
  label:
    fontFamily: "Segoe UI Variable Text, Segoe UI, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "19px"
  caption:
    fontFamily: "Segoe UI Variable Text, Segoe UI, sans-serif"
    fontSize: "12px"
    fontWeight: 400
  mono:
    fontFamily: "Cascadia Mono, Consolas, monospace"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "19px"
rounded:
  xs: "2px"
  sm: "6px"
  md: "8px"
  panel: "12px"
  bubble: "14px"
  composer: "16px"
spacing:
  xxs: "4px"
  xs: "6px"
  sm: "8px"
  md: "10px"
  lg: "12px"
  pad: "16px"
  message-gap: "18px"
components:
  panel:
    backgroundColor: "{colors.ground}"
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    rounded: "{rounded.panel}"
    width: "420px"
    height: "560px"
  top-bar:
    textColor: "{colors.ink}"
    typography: "{typography.title}"
    height: "36px"
    padding: "0 16px"
  bubble-user:
    backgroundColor: "{colors.bubble}"
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    rounded: "{rounded.bubble}"
    padding: "8px 13px"
  input-composer:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    rounded: "{rounded.composer}"
    padding: "10px 12px 8px"
    height: "84px"
  button-send:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.surface}"
    rounded: "{rounded.md}"
    size: "30px"
  button-send-hover:
    backgroundColor: "{colors.accent-hover}"
  button-option:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.md}"
    padding: "6px 12px"
  button-option-hover:
    backgroundColor: "{colors.hover}"
  button-text:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.sm}"
    padding: "4px 10px"
  button-ghost:
    textColor: "{colors.muted}"
    typography: "{typography.caption}"
    rounded: "{rounded.sm}"
    padding: "3px 6px"
  button-ghost-hover:
    backgroundColor: "{colors.hover}"
  button-icon:
    textColor: "{colors.muted}"
    rounded: "{rounded.sm}"
    size: "26px"
  code-block:
    backgroundColor: "{colors.code-bg}"
    textColor: "{colors.ink}"
    typography: "{typography.mono}"
    rounded: "{rounded.md}"
    padding: "10px 12px"
  flow-step:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.md}"
    padding: "5px 10px"
  table-header:
    backgroundColor: "{colors.code-bg}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    padding: "6px 10px"
  table-cell:
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    padding: "6px 10px"
---

# Design System: Botcito

## Overview

**Creative North Star: "The Window Around the Pet"**

Botcito's chat is the AI-assistant category standard, chosen on purpose, and executed at the craft of the Claude desktop app and Raycast AI. The pet is the assistant, so the panel materialises around the pet where it already stands instead of launching as a separate chat client. The pet keeps its exact pixels; the panel alone fades in around it and the pet holds the window's bottom-right corner, leaning out past the panel's right edge.

The surface is quiet, warm and paper-like: a warm off-white ground, warm-grey neutrals with a slight yellow cast, near-black ink, and one terracotta action colour held back for Send, the caret, text selection and the keyboard focus ring. The user's words sit in a soft bubble on the right; the pet's reply is a full-width, unboxed document that can carry headings, lists, flow diagrams, tables, code and option buttons. Density is comfortable, not compact: 14px body on a 21px line, 16px panel padding, 18px between messages.

Depth is minimal and functional: one soft ambient shadow lifts the panel off the desktop, a whisper of shadow sits under the composer, and everything else separates by hairlines and tonal steps. The system ships light only.

**Key Characteristics:**
- Category-standard chat layout: user bubble right, full-width document reply, composer at the bottom.
- The pet is the protagonist and keeps its exact pixels through every open, close and move.
- Warm paper neutrals with a single terracotta action colour.
- Native Windows type (Segoe UI Variable, optical Text/Display cuts) and Cascadia Mono for code.
- Hairlines and tonal steps over shadows; 1.6-stroke line icons.
- Motion is one authored moment: the panel materialises from sparks on open and dissolves into them on close. The pet never takes part in it.

## Colors

A warm, low-chroma paper palette (hue around 90 in OKLCH) with one saturated terracotta voice.

### Primary
- **Kiln Terracotta** (accent): the one action colour. Fills the Send button, draws the 1.5px text caret, tints the text selection (selection, the same hue at 24% alpha) and draws the keyboard focus ring on close, option, copy and retry controls. Nothing else.
- **Fired Terracotta** (accent-hover): Send's hover fill only.

### Neutral
- **Warm Paper** (ground): the panel background.
- **Linen** (bubble): the user's message bubble.
- **Soft Ink** (ink): all primary text, and Send's focus ring (the accent ring would vanish on an accent fill).
- **Stone** (muted): secondary text: list markers, the "thinking" line, italic emphasis, icons, the copy action. 5.1:1 on the ground.
- **Pebble** (placeholder): composer placeholder; 4.6:1 on white.
- **Hairline** (hairline): panel border, top-bar divider, table row rules, horizontal rules.
- **Sand Edge** (control-border): resting border of the composer, option buttons, retry, flow steps and tables.
- **Dune Edge** (control-border-strong): hovered option border and the focused composer border.
- **White** (surface): raised controls on the paper: composer, option buttons, retry, flow steps.
- **Parchment Hover** (hover): hover fill for close, copy, option and retry.
- **Parchment Code** (code-bg): code blocks, inline code highlight, table header row.
- **Ink Haze** (scrollbar): the 4px overlay scroll thumb, ink at 20% alpha.
- **Brick** (error): the failed-reply line beside Retry.

### Named Rules
**The One Action Colour Rule.** Terracotta marks only Send, the caret, the selection and the keyboard focus ring. It is never a hover fill, a text colour, a border at rest, or a decorative tint.

**The Neutral Focus Rule.** Pointer focus on the composer shifts its border from Sand Edge to Dune Edge, never to terracotta. The terracotta ring appears only on keyboard focus-visible.

### Dark Theme
Options → Theme offers System (the default; it follows Windows app mode live), Light and Dark. Every role keeps its job in dark mode. Only the values change (`src/chat/theme.rs`):

| Role | Light | Dark |
|---|---|---|
| ground | #faf9f5 | #262624 |
| bubble | #f0eee6 | #3a3935 |
| ink | #1f1e1d | #ecebe6 |
| muted | #6b675e | #a9a59b |
| placeholder | #77736a | #9c988f |
| hairline | #e6e3da | #393834 |
| control border | #d6d2c6 | #4a4843 |
| control border strong | #b3ad9f | #6e6b63 |
| surface | #ffffff | #30302d |
| hover | #f3f1ea | #383733 |
| code bg | #efece3 | #1e1e1c |
| accent | #c96442 | #d97757 |
| accent hover | #b5583a | #e48a6c |
| on accent | #ffffff | #1f1e1d |
| error | #b3261e | #f2847b |

The accent brightens in dark mode to keep its contrast against the ground. The arrow on Send switches to ink because the dark accent is light.

**The Live Theme Rule.** No window caches the theme. Each render resolves it from the preference and the window's current appearance, so a Windows light/dark switch in the middle of the day reaches open windows right away. The Options and About windows follow the same preference with their own palette.

## Typography

**Display Font:** Segoe UI Variable Display (with Segoe UI)
**Body Font:** Segoe UI Variable Text (with Segoe UI)
**Label/Mono Font:** Cascadia Mono, for code blocks only

**Character:** The Windows platform family in its optical cuts: Display for reply headings at 17px, Text for everything else. It reads as native to the desktop the pet lives on, and stays out of the pet's way.

### Hierarchy
- **Headline** (600, 17px, 23px line, Display cut): reply headings, with 6px extra space above. All heading levels (#, ##, ###) render at this one size.
- **Title** (600, 14px): the pet's name in the top bar; also bold inline emphasis and table header cells (600 on label size).
- **Body** (400, 14px, 21px line): messages, replies, the composer.
- **Label** (400, 13px, 18-19px line): option buttons, retry, flow steps, table cells.
- **Caption** (400, 12px): the copy / copied action under a reply.
- **Mono** (400, 13px, 19px line): fenced code blocks.

### Named Rules
**The Two Weights Rule.** The chat uses 400 and 600 only. Emphasis is 600 or muted italic, never a third weight or a colour.

## Layout

The panel defaults to 420 x 560 logical px, resizable (minimum 320 wide; minimum height is the pet's height plus 200) from its left, top and bottom edges and the top-left, top-right and bottom-left corners; the size persists. A 36px top bar holds the pet's name left and a 26px close button right, separated by a hairline, and doubles as the window's drag handle. Panel padding is 16px.

The conversation fills the panel's full width above the pet, bottom-aligned so a short conversation sits just above the composer, scrolls with a 4px overlay thumb (2px radius, 3px from the right edge, minimum 28px), and stops 8px above the top of the pet's body. Messages are 18px apart; blocks inside a reply are 10px apart; list items 4px, with a 16px marker column and 8px gutter; option buttons wrap with 8px gaps. User bubbles cap at 85% of the width.

The composer sits bottom-left, 16px in from the panel's left and bottom, and spans from there to 12px short of the pet's body (never narrower than 160px). It is 84px tall at rest and grows to 176px before it scrolls; Send sits inside it at the bottom-right.

### Named Rules
**The Corner Anchor Rule.** The pet is anchored to the window's bottom-right corner, and its cell protrudes past the panel's right edge by 36% of the cell width. The panel's soft shadow occupies 14px on the left, top and bottom; the pet's cell bottom aligns with the window's bottom, so it sits within that shadow band below the panel. Moving or resizing the window carries the pet with it; it never leaves the corner.

**The Click-Through Rule.** The window is clipped to the panel with its shadow plus the pet's cell. The transparent strip above the protruding pet lets clicks through to the desktop.

## Elevation & Depth

Hybrid, leaning flat. The panel floats on the desktop on one soft ambient shadow; inside the panel, depth comes from hairlines and tonal steps (paper ground, white raised controls, parchment code and hover). The composer carries a barely visible 1px lift. No other element casts a shadow.

### Shadow Vocabulary
- **Panel float** (`box-shadow: 0 6px 14px -4px rgba(42, 34, 24, 0.227)`): the panel only, so it reads as a window over the desktop.
- **Composer lift** (`box-shadow: 0 1px 3px 0 hsla(29, 30%, 20%, 0.06)`): the composer only.

### Named Rules
**The Panel Alone Materialises Rule.** On open, the panel beams in over 820ms. About 110 twinkling sparks (white, warm gold #ffe7b0, cool blue #d2e7ff; 1.5–4px dots with a soft glow) and seven faint vertical light streaks swell and fade across the panel on a sin(πt) envelope. The panel's opacity solidifies with a smoothstep between 30% and 85% of the transition. On close, the same shimmer runs over 680ms while the panel dissolves between 5% and 55%. When Windows animation effects are off, the effect is skipped and the panel uses plain fades instead: 120ms cubic ease-out in, 110ms out. The pet is never faded, scaled or moved, and the sparks never cover it. No OS open, minimise or slide animation plays.

**The Pet Keeps Its Pixels Rule.** The chat window is created hidden at the rectangle whose bottom-right corner holds the pet at exactly the pixels its own window uses, and draws the same sprite, frame, animation clock and float bob. It is shown 40ms after creation, and the pet's own window is hidden only 90ms after that, once the chat window has painted the pet. Closing reverses the handoff: the pet returns to its own window at the exact pixels it occupied in the chat window, wherever that window now is.

## Shapes

Gently rounded throughout, with radius growing with the size of the container: 2px scroll thumb, 6px small chrome (close, copy, retry), 8px controls and inset blocks (Send, option buttons, code, tables, flow steps), 12px panel, 14px user bubble, 16px composer. Borders are 1px and always neutral at rest. Icons are line icons on a 16-unit grid with a 1.6 stroke and round caps and joins, tinted by the element's text colour, rendered at 13-16px.

## Components

### Buttons
- **Send** (signature action): a 30px square of terracotta with a white 16px up-arrow, 8px radius, inside the composer at its bottom-right. Hover deepens to Fired Terracotta. Disabled (empty field or a reply in progress) at 35% opacity with no hover. Keyboard focus draws a 1px ink ring.
- **Option** (suggestions and reply options): white fill, Sand Edge 1px border, 8px radius, 13px label, 6px 12px padding. Hover moves to Parchment Hover with a Dune Edge border; keyboard focus draws a terracotta border. Options appear only under the last finished reply and clear once the user sends.
- **Retry** (text button): white fill, Sand Edge border, 6px radius, 4px 10px padding, 13px label, hover to Parchment Hover.
- **Ghost** (copy action): no fill or border at rest, 12px muted label with a 13px copy icon, 6px radius; hover fills Parchment Hover. After a click it shows a check and "Copied" for 1.5s.
- **Icon** (close): 26px square, 6px radius, 14px muted close glyph, hover fills Parchment Hover, keyboard focus terracotta border.

### Inputs / Fields
- **Composer:** white field, Sand Edge 1px border, 16px radius, 10px top / 12px sides / 8px bottom padding, 84px minimum and 176px maximum height, body type, composer lift shadow. Placeholder in Pebble names the pet. Focus shifts the border to Dune Edge. The caret is a 1.5px terracotta bar; selection is terracotta at 24% alpha. Enter sends.

### Cards / Containers
- **Panel:** Warm Paper ground, 1px Hairline border, 12px radius, panel float shadow.
- **User bubble:** Linen fill, 14px radius, 8px 13px padding, right-aligned, at most 85% wide, no border.
- **Pet reply:** no container at all; a full-width column of blocks on the ground.

### Reply Blocks
- **Code block:** Parchment Code fill, 8px radius, 10px 12px padding, Cascadia Mono 13/19. Inline code is a Parchment Code highlight on body text.
- **Flow diagram:** a wrapping row of white steps (Sand Edge border, 8px radius, 5px 10px padding, 13px label) joined by 14px muted arrow icons, 6px gaps.
- **Table:** Sand Edge 1px outer border, 8px radius, clipped; header row on Parchment Code at 600; body rows divided by Hairline rules; cells 6px 10px at 13/19; column widths shared by each column's longest cell.
- **Lists:** muted bullet or number in a 16px column, 8px gutter, 4px between items.
- **Rule:** a 1px Hairline across the full width.

### Navigation
- **Top bar:** 36px tall, with a Hairline divider underneath. The pet's name sits at the left in Title. Minimize and close sit at the right as 26px icon buttons. Pressing anywhere else on the bar drags the window.
- **Taskbar:** while the chat exists it has its own taskbar button, showing the pet's face and name. The button offers Minimize/Restore and Close but no Maximize.
  - **Minimize** sends the pet back to the desktop in its own window, at the same pixels.
  - **Restore** (from the taskbar, or a click on the pet) rebuilds the window around wherever the pet is now, with the beam, and keeps the conversation.
  - **Close** (taskbar, Alt+F4, X, Esc) beams the window out and leaves the pet on the desktop.

### The Pet (signature component)
The pet's sprite sits in the window's bottom-right corner per the Corner Anchor Rule and is the window's second handle: dragging it moves the window, a single click (after the double-click window) closes the chat, a double click waves. Its animation follows the conversation: working while a reply streams, review when it finishes, failed on error, then back to rest with random blinks every 2.5-7s.

## Do's and Don'ts

### Do:
- **Do** keep the pet at its exact pixels through open, close, move and resize; anchor it to the window's bottom-right corner with 36% of its cell width past the panel's right edge.
- **Do** beam the panel alone (sparks plus opacity, 820ms in, 680ms out). Fall back to plain 120/110ms fades when Windows animation effects are off.
- **Do** put the user's message in a Linen bubble and the pet's reply full-width on the ground.
- **Do** keep terracotta to Send, the caret, the selection tint and the keyboard focus ring.
- **Do** separate with 1px Hairline and Sand Edge borders and tonal steps before reaching for a shadow.
- **Do** draw icons as 1.6-stroke line icons on a 16-unit grid, tinted by text colour.
- **Do** write every string in English and Spanish, and size every control to fit both.

### Don't:
- **Don't** move, fade, scale or re-render the pet at different pixels when the chat opens or closes.
- **Don't** play an OS open, minimise or slide-in animation for the chat window.
- **Don't** use terracotta for hover fills, resting borders, text or decoration.
- **Don't** box the pet's reply in a bubble or card.
- **Don't** add shadows beyond the panel float and the composer lift.
- **Don't** assume a specific pet: layout reads the pet's cell and body box, so any codex-pet fits.
- **Don't** carry the Options/About windows' orange (#f07a1a) or their cool grey neutrals into the chat; that older surface is outside this system.
