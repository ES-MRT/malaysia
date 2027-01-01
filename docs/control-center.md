# Control Center

Quick switches for the network, sound, brightness, Focus and more, in one panel
that you arrange yourself.

![Control Center, with its modules in four columns](images/control-center.webp)

## Use it

### Open it

Click the two switches at the right of the [menu bar](menu-bar.md). Click them
again, or press Escape, to close it.

### Use a control

- A press on a module's symbol turns it on or off. Display and Sound are sliders.
- A click on its label expands it in place into a card: Wi‑Fi's networks,
  Bluetooth's devices, Focus, Display, Sound, Now Playing, Battery or Fast User
  Switching. Escape goes back, one page at a time.
- Display's card has the brightness and the same Dark Mode and Night Shift
  toggles as the menu bar's Display item. Sound's card is the menu bar Sound
  item's panel, row for row, with the same Sound Enhancements page.
- Sound's output button opens its devices.

A pill on top names the apps recording from the microphone, and Screen Recording
while an app captures the screen.

### Use it from the keyboard

Tab reaches each module that a press acts on, Sound's output button and Edit
Controls, with a focus ring around it. Space or Return presses it.

### What each control does

There are 35 controls: macOS 27's, in its categories, and Tiling. Those that work here:

| Kind | Controls |
|---|---|
| Network | Wi‑Fi, VPN, Bluetooth |
| Screen | Display, [Screen Mirroring](settings/screen-mirroring.md), Dark Mode, Night Shift, Keyboard Brightness, Screenshot and Screen Recording, which open the [toolbar](screenshots.md#use-the-toolbar) |
| Sound | Sound, Now Playing |
| Energy | Low Power Mode, Battery |
| Work | Focus, Automatically Hide and Show the Dock, [Stage Manager](stage-manager.md), [Tiling](tiling/README.md), which turns automatic tiling on or off, Open App (Haibara's Apps view), Fast User Switching, Accessibility Shortcuts |
| Time | Timer, of one minute, and Stopwatch |

The rest are dimmed and do nothing, because Malaysia has nothing behind them yet: for example
AirDrop and Calculator.

### Edit it

1. Press Edit Controls. Your windows fade out and the gallery opens between the
   menu bar and the Dock: a search field, the categories and each control at its
   size.
2. Click a control in the gallery to add it, or drag it into place. One that is
   already there is dimmed. Drag a module to move it: the others make room.
3. Press − on a module to remove it.
4. Right-click a module to choose its size, or to add it to the menu bar or remove
   it from there.
5. Press Done, or Escape. Escape first puts back what the pointer holds and clears
   the search.

Without a pointer, Tab reaches each control of the gallery, which Return adds, and
each module (its focus ring shows): the arrow keys move it one cell, Space or the
Menu key opens that menu and Delete removes it.

### Add a page

While you edit, press the "+" left of the Control Center item. The new page has
its own menu bar item and its own four-column grid, and opens in edit mode for the
gallery to fill. A page left empty loses its item when editing ends and is dropped
when the next one is added.

## How it is built

Control Center has a folder of its own and runs in the menu bar's process,
`malaysia-shell menubar`, because both show the same timer and the same services;
a second process would hold them twice. Each control is a small front for a
service that Linux already has.

```mermaid
flowchart LR
  cc["control_center/"] --> store["control-center.domain"]
  cc -->|"clear glass per module"| comp["compositor"]
  cc -->|"limitless_expansion_v1<br/>edit_controls"| comp
  cc --> nm["NetworkManager, BlueZ"]
  cc --> au["pactl, MPRIS"]
  cc --> pw["UPower, logind,<br/>power-profiles-daemon"]
  cc --> set["malaysia-prefsd<br/>Dark Mode, Night Shift, Dock"]
  cc --> own["shell: Timer, Stopwatch,<br/>Focus, Screenshot"]
  bus["org.malaysia.SystemMenu<br/>EditControls"] --> cc
```

### The pieces

All are in `crates/shell/src/control_center/`. Its status menus, its colors and
its player are in `crates/shell/src/shared/`, because the bar, the lock screen and
the notifications draw the same ones.

| File | What it does |
|---|---|
| `catalog.rs` | The controls, their categories and sizes. |
| `controls.rs` | What a press does. |
| `tiles.rs` | How a module looks. |
| `expanded.rs` | The cards. |
| `grid.rs` | Where each module goes. |
| `edit.rs`, `gallery.rs` | The edit space and the gallery. |

What is in it is kept in
[`control-center.domain`](configuration.md#control-center)
(`crates/config/src/control_center.rs`), its further pages as `pages`.

### Backends

The controls use NetworkManager, BlueZ, MPRIS, logind's `SetBrightness`,
[DDC/CI](displays.md#brightness-of-a-monitor), `pactl`,
power-profiles-daemon, UPower, Do Not Disturb, the Dock's autohide, a Timer and
Stopwatch of the shell's own, Haibara's Apps view and the Screenshot toolbar.

It shares them with the [status items](menu-bar.md#status-items), because both
live in one process: a change in one shows in the other at once. The apps in the
microphone pill are `pactl` source outputs.

### The edit space

`EditControls` on `org.malaysia.SystemMenu` enters it, until Done or Escape. The
shell asks the compositor with `limitless_expansion_v1` `edit_controls`
(`crates/compositor/src/windows/edit_space.rs`).

The compositor does it because it alone can fade out every app window. It also
ignores Expansion, Desktop switches, Haibara and the global gestures, so that no
drag ends in another place. Control Center and the widgets' editor are never
open together: opening one closes the other. The compositor remembers whose edit
space it is.

Modules get a − badge and free cells show as placeholders. Assistive technology
reads a module's name, size, row and column and opens the menu with its press
action.

### Look and sizes

Sizes are measured on macOS 27.2.1 and 27.3 at 1x.

**Modules**

- **Grid.** Four 64-point columns. A module is 1×1, 2×1, 2×2 or 4×1 and packs
  first-fit in reading order. Its size comes from the menu, as on macOS 27, which
  has no resize handle.
- **Glass.** With transparency on each module floats as its own clear Liquid
  Glass, the same in Light and Dark, and its labels turn white or black by its
  brightness, as the menu bar's do. It is darker than other clear glass, as on the
  Mac: over white it shows gray 187, over black 32, and it keeps the colors behind
  it (`module-mix`, which the compositor applies to clear glass in the desktop's
  own popups, never in an app's).
  Under Reduce Transparency the panel is solid.
- **Corners.** A 1×1 module is a circle, a 2×1 a capsule, a 2×2 has a 32-point
  corner, a 4×1 a 24-point one and an expanded card a 16-point one.
- **Symbols.** A 17-point symbol in a 36-point circle (white at 25% while off,
  white under an accent symbol while on, in light and in dark), and a 22-point one
  in a 1×1 module. Dark Mode's swaps its halves with the state; Stage Manager's
  and Screenshot's dim their frame.
- **Labels.** A title over a subtitle of up to two lines: the network, On or Off;
  Off also when the backend is missing.
- **Sliders.** They are dimmed without a backlight or `pactl`.

**Now Playing**

- A playing one shows its title and its artist on one line each, ending in an
  ellipsis when they do not fit.
- An idle one has an empty artwork, Not Playing and dimmed transport buttons, 30
  points each and 10 apart, play at the size macOS 27.3 draws it. Its card is 76
  points tall, with dimmed play and next buttons.
- Both artworks have the Mac's corner, 10 points.

**Cards**

- A card is as wide as the panel, 308 points, as the status menus and the Mac's
  panels are. It takes the status menus' 5-point padding on every side, so it is
  laid out as the module's menu bar panel, with 6 points under its slider or
  toggles.
- A row, its rule and a title start 9 points inside that padding, so a rule runs
  from 14 to 293 as the Mac's does. The wide rule over Sound Settings… fills the
  padding's width, from 5 to 302, and a slider's row keeps the kit's 11.
- In a status menu a lit circle is macOS's system blue under a white symbol, and
  the accent once one is chosen.

**Sound's card**

- Its slider is filled with the ink here, with the accent in the menu bar.
- Output (`pactl set-default-sink`) and its devices sit in a scroll area as tall
  as the Mac's, 187 points, so five devices show and a sixth scrolls, and the rows
  under them stay in place.
- On a screen shorter than the panel the area gives up the difference and the
  panel ends 5 points above the screen's bottom.

**Gallery**

- It has a quarter of the free height above it, and is centered or, on a screen
  too narrow for that, left of the modules, with nothing else on the desktop.
- It is drawn at the Mac's sizes on regular Liquid Glass, its previews clear glass
  on it, Now Playing at its large size.

## Limits

- No app can add a control of its own yet.
- The roadmap names every dimmed control and what was not compared with a Mac,
  under [Shell](../ROADMAP.md#shell).
