# How tiling is built

What is behind [the layouts](layouts.md), [tabs](tabs.md),
[Domains](domains.md) and [the frame](frame.md), where the code is and why it is
so. The code says *space* or *desktop* where the screen says Domain.

```mermaid
flowchart LR
  set["Settings"] -->|"tiling.domain"| cfg["crates/config<br/>tiling.rs"]
  bar["Menu bar<br/>icon, Window menu"] -->|"org.malaysia.Spaces1"| bus["spaces_bus.rs"]
  bus --> cfg
  cfg --> mosaic["windows/mosaic/"]
  mosaic -->|"frames"| win["Windows"]
  mosaic -->|"tabs, names"| fx["effects/"]
  bus -->|"Changed, LayoutMenu"| bar
```

## Where the code is

| Code | What it does |
|---|---|
| `crates/config/src/tiling.rs` | The `tiling` domain, and which layout a Domain has: its own, its rule or the general one. |
| `windows/mosaic/layout.rs` | From a layout, a work area and a number of windows to one frame for each. Pure arithmetic, with its tests. |
| `windows/mosaic/mod.rs` | Gives each window its seat, notices what changed and arranges again. |
| `windows/mosaic/moves.rs` | The keys, the drag that swaps two windows and the edge of the main window. |
| `windows/mosaic/groups.rs`, `tabs.rs` | Floating Tabs: its groups. The tabs of both layouts: where each one is and what is under the pointer. |
| `windows/mosaic/lights.rs` | How each kind of app hides its own buttons. |
| `effects/tabs.rs`, `effects/label.rs` | Draw the tabs and their titles over the title bar. |
| `effects/screen_frame.rs` | The frame, and the bar of Expansion in the same piece. |
| `workspaces/axis.rs` | Which way the Desktops go. Expansion and the swipes are written once, along it. |
| `crates/shell/src/menubar/spaces.rs` | The icon and its list, and the one that Expansion opens. |
| `crates/settings/src/desktop_dock/` | The sections Tiling, Frame and Expansion, and the rules of Domains and apps. |

Paths without a crate are in `crates/compositor/src`.

## How windows are arranged

- Each window of a Domain that tiles has a **seat**: its Desktop, its display and
  its place in the row. It also keeps the frame it had while it floated, which is
  where it returns.
- `settle_mosaic` runs once for each turn of the event loop. It reduces what
  matters (the windows, the work areas, the Desktops) to one number, and does
  nothing when that number is the same. With tiling off it stops before that, so
  the usual desktop does no work.
- A window moves with the spring of the drag to an edge. It is asked for the size
  of its place, or for the nearest one that its limits allow, and starts at the
  top-left corner.
- Gaps are shared so that the windows and their gaps fill the area to the pixel.
- A hidden tab is told `suspended`, as a minimized window is, and it stops
  drawing, unless it is being recorded.
- In `own-layouts` each Desktop is a number. When Desktops move, the numbers in
  the file move with them.

## Tabs and the buttons of each app

The compositor draws the tabs, because a group holds windows of different
programs. It draws their titles with `cosmic-text`, and no icons: nothing in the
compositor reads an app's icon.

The group has one set of buttons, so the app's own set has to go. There is no
Wayland protocol for it, and each toolkit has its own way:

| App | How its buttons go |
|---|---|
| No bar of its own (foot, Qt) | They are Malaysia's: they are not drawn. |
| BarrierKit | `xdg-decoration` in server-side mode, which the kit answers by hiding them. |
| GTK 3, libadwaita | The four `tiled` states. The theme of Malaysia hides the buttons of a tiled window, and it is in place while an app is in a tab or the buttons are off. |
| Firefox with Malaysia's style | The same states, with its own style sheet. |
| Chromium, Firefox without it, others | There is no way. They keep theirs, and the group shows none while one of them is in front. |

GTK 3 updates its tiled look only while `gtk_surface1` says that some edge can
be resized, so a window that leaves a group gets that event once
(`protocols/gtk_shell.rs`). Without it, its buttons never came back.

## The service for the menu bar

`org.malaysia.Spaces1` at `/org/malaysia/Spaces`. Only Malaysia's own programs
may call it: it shows the titles and the commands of the open windows.

| Member | What it does |
|---|---|
| `Current()` | For each display: its connector, its id, the number of the Desktop it shows (0 in full screen), its layout, the general one and whether this one is its own. |
| `SetLayout(display, desktop, layout)` | Writes the choice where `chosen-by` says: the general layout, the Domain's own, or its rule. It answers once the windows follow it. |
| `PreviewLayout(display, desktop, layout)` | Arranges the Domain as `SetLayout` would and writes nothing; an empty layout, or the card closing, puts it back. |
| `Windows()` | The title, the app id and the command of each open window, for the list of apps without a rule. |
| `SeparateTab()`, `MergeWindows()` | Window › Move Tab to New Window and Window › Merge All Windows. |
| `Changed` | Something in `Current` changed. |
| `PileMenu(connector, set, app, x, y)` | A thumbnail of [Stage Manager](../stage-manager.md) was right-clicked: the menu bar opens its menu there. |
| `ArrangePile(set, deed)` | What was chosen in that menu: `join`, `close` or `hide`. |
| `LayoutMenu(connector, desktop, x, y)` | The button beside the name of a Domain in Expansion was pressed: the menu bar opens the card there (`crates/shell/src/menubar/layout_card.rs`). |

Every choice ends in a configuration file, and the compositor reads it again when
it changes. So the menu, Settings and an editor are the same path.

## The frame

- It is one shape: a ring with the bar of the menu and the place of the Dock as
  parts of its edge. It is drawn in pieces that never overlap, and only what they
  cover is captured to blur.
- The Dock in the frame draws no background of its own. An independent one keeps
  its glass and its edge goes further in.
- The bar of Expansion is the same piece when both have the same color and
  background.
- The menu bar reads the frame's color to choose white or black text, as it does
  with the wallpaper.
- A solid frame with transparency captures nothing: it is drawn as one flat
  color.
- In full screen there is no frame. Reduce Transparency and Increase Contrast
  make it solid.

## What it does not do

- A large minimum size wins over the layout: that window covers part of its
  neighbor, and a group grows to hold it. A window of fixed size never joins.
- A group that goes to a Domain in Floating breaks up into its windows.
- A window that leaves full screen returns to its group beside the active tab, not
  to its old place.
- A window that leaves a group keeps the size of the group.
- Several displays: every arranged window of a display without the keyboard looks
  inactive, and a window does not go back to a display that returns.
- With many Desktops one under another, Expansion shortens their names and hides
  the buttons with the layout.
- An inactive Firefox window shows or hides its buttons the next time it is
  active.
- The frame covers the whole display, so a video in a window may not reach a
  plane of its own while it is shown.
