# Stage Manager

Keep the window you use in the center of the screen and the others in a strip at
one side, as small pictures. A click changes one for another.

![A window in the center and three thumbnails at the left](images/stage-manager.webp)

It is off until you turn it on. Turning it off brings every window back to where
it was.

## Use it

### Turn it on

1. Open [Control Center](control-center.md) and press Stage Manager, the small
   window with three dots at its left.
2. The first time, a window shows what it does. Press Turn On Stage Manager, or
   Return. Not Now, or Escape, leaves it off, and the window opens again the next
   time.

![The window that opens the first time](images/stage-manager-welcome.webp)

Three more places turn it on and off:

- Settings › [Desktop & Dock](settings/desktop-and-dock.md#desktop--stage-manager).
- An item in the menu bar: choose it in Settings › [Menu
  Bar](menu-bar.md#choose-what-the-bar-shows).
- Keys of your choice: Settings › Keyboard › Keyboard Shortcuts › Expansion. It
  has none at first.

### Go from one window to another

- Click a thumbnail. Its windows come to the center, and those in the center take
  its place in the strip.
- The Dock, the app switcher and [Expansion](windows.md#see-everything-expansion)
  work as always: the window you choose comes to the center with its group.
- Windows of one app share a thumbnail, one behind another.
- The strip holds three to six thumbnails, as many as fit the height of the
  screen. The ones you used last stay; you reach the rest from the Dock.

### Use several windows together

![Two apps in the center, and the others in the strip](images/stage-manager-group.webp)

| To do this | Do this |
|---|---|
| Add an app to the center | Drag its thumbnail to the center, or Shift+click it. |
| Take a window out | Drag it to the strip, or minimize it: here it goes to the strip, not to the Dock. |
| Return to a group | Click its thumbnail. Each window returns to its place and its size. |
| Add, close or hide from the strip | Right-click the thumbnail. |

A new document or app takes the center alone. A dialog stays with its window, so
opening or saving a file moves nothing.

### See the strip when a window covers it

The strip leaves when a window is over it, when a window fills the screen and in
full screen. Move the pointer to that edge of the screen and wait a moment: it
comes back over the window, as a hidden Dock does, and leaves again with the
pointer.

![A window that fills the screen, with the strip back over it](images/stage-manager-edge.webp)

The strip is at the left, or at the right when the Dock is at the left.

In full screen, a thumbnail you click takes you to its Desktop, with its windows
in the center. The one in full screen stays as it is, and you go back to it as
always.

### See the desktop

Click the wallpaper: the center empties, and your files show. Click it again and
the last windows return.

### Choose how it works

In Settings › Desktop & Dock:

| Option | What it does |
|---|---|
| Click wallpaper to show desktop | Always, or Only in Stage Manager: a click on the wallpaper then does nothing while it is off. |
| Stage Manager | Turns it on or off. |
| Show recent apps in Stage Manager | Off, the strip stays out of sight until the pointer is at the edge. |
| Show desktop items in Stage Manager | Shows your files behind the windows. Off at first: they show when the center is empty. |
| Show widgets in Stage Manager | The same for the widgets. On at first. |
| Show windows from an application | All at Once brings every window of the app. One at a Time brings one, and another click brings the next. |

### With layouts, Desktops and displays

- **Each [Domain](tiling/README.md#two-words)** has its own center and its own
  strip. A window you take to another Desktop comes to the center there.
- **With a [layout](tiling/layouts.md)** that places the windows, only those in
  the center are placed, and they leave the strip its room, so it is never
  covered. Shift+click a second thumbnail and both sit side by side. [One at a
  Time](tiling/layouts.md#one-at-a-time) fills the screen, so there the strip
  waits at the edge.
- **In [Floating Tabs](tiling/tabs.md#floating-tabs)** a group of tabs goes to the
  strip as one thumbnail.
- **With [the frame](tiling/frame.md)** the strip is inside it.
- **In full screen** the strip is that of the Desktop the window came from.
- **A display you unplug** sends its groups to the strip of the one that stays.

## How it is built

```mermaid
flowchart LR
  ui["Settings, Control Center,<br/>menu bar, shortcut"] -->|"stage-manager.domain"| cfg["crates/config<br/>stage_manager.rs"]
  ui -->|"the first time"| welcome["malaysia-shell<br/>stage-manager"] --> cfg
  cfg --> stage["windows/stage/"]
  stage -->|"which windows, which area"| mosaic["windows/mosaic/"]
  stage -->|"pictures"| card["effects/card.rs"]
  stage <-->|"org.malaysia.Dock.Icon"| dock["Dock"]
  stage <-->|"PileMenu, ArrangePile"| bar["Menu bar"]
```

### Where the code is

| Code | What it does |
|---|---|
| `crates/config/src/stage_manager.rs` | The [`stage-manager`](configuration.md#stage-manager) domain, and whether the welcome window comes first. |
| `windows/stage/mod.rs` | Which windows are together, which group is in the center and the order of the strip. |
| `windows/stage/strip.rs` | From a work area and a window to the place of its thumbnail. Pure arithmetic, with its tests. |
| `windows/stage/cards.rs` | The picture of each window that waits, and its flight between the center and the strip. |
| `windows/stage/pointer.rs` | The click, the drag, the right click and the edge of the screen. |
| `windows/stage/icons.rs` | The icons under the thumbnails, which the Dock gives. |
| `effects/card.rs`, `card.frag` | Draw one picture turned in perspective, with its corners and its shadow. |
| `crates/shell/src/windows/stage_manager.rs` | The welcome window and its moving drawing. |
| `crates/shell/src/menubar/stage_manager.rs` | The item in the menu bar, and the menu of a thumbnail. |
| `crates/settings/src/desktop_dock/stage.rs` | The section in Settings. |

Paths without a crate are in `crates/compositor/src`. Sizes, angle and speed are
in `stage-manager` of `crates/design/tokens.json`.

### How it works

- **Groups.** Each window has the number of its group. A Domain keeps the numbers
  in the order of use, and the one in the center. A new window gets a number of
  its own, unless it is a dialog or its app is already there.
- **When it looks.** `settle_stage` runs once for each turn of the event loop. It
  reduces the windows, the Desktops and the work areas to one number and does
  nothing when that number is the same. With Stage Manager off it stops before
  that. It also waits while a window is dragged.
- **The order of the strip.** What leaves the center takes the row of what comes
  to it, so the other thumbnails stay still.
- **Full screen.** A window in full screen is a Desktop of its own, with no group.
  While it shows, the Desktop it came from puts its center in the strip, and the
  strip is drawn there only when the pointer calls it. Going back without a
  choice returns the last group used.
- **The edge.** The strip comes after 160 ms at 6 points or less from the edge of
  the work area. With a window in hand it asks for the last pixel, so that moving
  a window near the edge does not call it.
- **Pictures.** A window that waits is drawn from a picture of its size in the
  strip. It is told `suspended`, as a minimized one is. If it draws again all the
  same, its picture is renewed at most twice a second, and only while the strip
  shows.
- **Flights.** A spring with no bounce carries place, size, angle and corners at
  once. A window that is called back halfway turns around from where it is. With
  Reduce Motion windows fade in their place instead.
- **Icons.** The compositor reads no icon files. It asks the Dock once for each
  app and keeps the answer.
- **The menu of a thumbnail** is the menu bar's: the compositor says where, and
  the answer comes back with the number of the group. Both are in [the service
  for the menu bar](tiling/how-it-is-built.md#the-service-for-the-menu-bar).
- **Off.** It is one switch. The windows that wait fly back, and nothing else is
  kept but that you saw the welcome window.

### Why it is so

- macOS's strip has no published measures. Ours are our own, and so is the
  drawing of the welcome window.
- GNOME and KDE have nothing like it in their own desktops, so what it does follows
  Apple's guide.
- macOS has no right click on a thumbnail, and there an open or save panel can
  change the center. Both are things people ask for.

### What it does not do

- A thumbnail is a still picture, so a video in the strip moves in steps, or not
  at all if its app stops when `suspended`.
- The groups are not kept after you log out.
- A thumbnail cannot be chosen with the keyboard: use the app switcher.

## See also

- [Tiling](tiling/README.md), for windows that place themselves
- [Desktop & Dock](settings/desktop-and-dock.md)
- On a Mac: [Organize your Mac desktop with Stage
  Manager](https://support.apple.com/guide/mac-help/mchl534ba392/mac)
