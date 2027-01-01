# Windows

How to move, tile and close windows, fill the screen with one and spread your
work over several Desktops. Every app's windows behave the same, without the
app's help.

![Expansion: every window of the Desktop at once, with the Spaces bar on top](images/expansion.webp)

## Use it

The [keys](keys-and-gestures.md#windows) do most of this too. Super is the
Command key of a Mac keyboard and the Windows key of any other.

### Move and resize a window

1. Drag its title bar to move it, or an edge or a corner to resize it.
2. Or hold Ctrl+Super and drag anywhere inside it to move it. With the secondary
   button instead, you resize it.
3. Double-click the title bar to zoom the window. Settings › Desktop & Dock ›
   Double-click a window's title bar to can choose Minimize or Do Nothing.

A window also crosses to a display above or below. While you drag it, its top
stays under the menu bar of the display the pointer is on. A window across two
displays is seen whole, [each display with its part](displays.md).

### Close, minimize and quit

- **Red** closes the window. The app keeps running after its last window: the
  Dock keeps its dot, and a click there, or opening the app in Haibara, brings
  the window back as it was.
- **Yellow** minimizes the window into the Dock, as Super+M does. Click its
  picture there to bring it back.
- **Quit** (Super+Q) ends the app, which can still ask you to save.

Super+H hides the front app and Alt+Super+H all the others. A dialog, or one
window of several, closes for good.

### Tile windows

1. Drag a window until the pointer touches the left or right edge, a corner or
   the menu bar.
2. A white outline shows the half, the quarter or the whole work area it will
   take.
3. Drop it. With Alt held, the outline shows a quarter of the display before the
   edge.

Drag a tiled window away and it returns to the size it had before. Settings ›
Desktop & Dock turns each of the three ways off.

Where two tiles meet, a small handle shows under the pointer at the middle of
the edge they share. Drag it to resize both, and with them every tile on that
edge, down to the smallest size each allows. Anywhere else on the edge only one
window is resized.

The menu bar's Window menu has the same as items: Minimize, Zoom, Fill, Center,
Move & Resize (halves, quarters, the pairs, Quarters for four windows, and
Return to Previous Size) and Full Screen Tile.

Malaysia can also place every window by itself, or keep several in one with tabs:
see [Tiling](tiling/README.md). To keep one in the center and the rest at a side,
use [Stage Manager](stage-manager.md).

### Fill the screen with one window

1. Press the green button, or Ctrl+Alt+F. The window gets a Space of its own,
   beside your Desktops.
2. Hold the pointer at the top edge to see the menu bar and the title bar.
3. Press green or the keys again to leave.

Green works in every app, also in those that draw their own title bar. In GTK
and libadwaita apps, Option with the green button, or a double click on the bar,
zooms the window instead. A window of fixed width, such as Settings, always
zooms and never enters full screen or Split View.

### Put two windows side by side: Split View

- Ctrl+Alt+Left or Ctrl+Alt+Right puts the window on that side and the one below
  it on the other.
- Or, in Expansion, drop a window on the thumbnail of a full-screen window, on
  the half you want it to take.
- Drag the line between them to share the width another way. A double click on it
  makes both the same.

### See everything: Expansion

Expansion is Malaysia's Mission Control: every window of the Desktop at once,
with the Spaces bar on top.

1. Press Ctrl+Up, move three fingers up, or hold a window at the top edge of the
   main display.
2. Click a window to go to it, or the background to close Expansion. Space
   enlarges the window under the pointer.
3. Ctrl+Down shows only the front app's windows.

Settings › Desktop & Dock can turn off opening it with a window held at the top.

### See the desktop

![The desktop with every window out of the way](images/show-desktop.webp)

Press Super+F11 or click the wallpaper: every window moves off the display, and
a dim, rounded frame goes around the wallpaper. Do it again to bring them back.
Settings › Desktop & Dock can leave the click for Stage Manager alone.

### Work on several Desktops

A Desktop is a screenful of windows. You can have up to 16 Desktops and
full-screen Spaces in the row.

| To do this | In Expansion |
|---|---|
| Add a Desktop | Press "+". It goes at the right end of the row, after any full-screen Space. |
| Go to one | Click its thumbnail, or Alt+click to go and stay in Expansion. |
| Send a window there | Drag it onto the thumbnail, or onto "+" for a new Desktop. |
| Give a window its own Space | Drop it on the bar, between two thumbnails. |
| Reorder them | Drag the thumbnails. |
| Remove one | Point at its thumbnail and press ✕. Its windows go to a neighbour. |
| Change how it places its windows | Press the button under its thumbnail. It shows once [tiling](tiling/domains.md#in-expansion) is in use. |

Outside Expansion, Ctrl+Left and Ctrl+Right, or three fingers sideways, slide to
the next one. A window held by its bar comes along. With several displays only
the display under the pointer slides; see
[several displays](displays.md#move-between-displays).

### Change between apps

Super+Tab opens the [app switcher](dock.md#app-switcher). Super with the key
above Tab goes through the windows of the front app. A click in the
[Dock](dock.md) does it too.

## How it is built

The compositor is the program that receives every window's picture and puts
them together on the screen. Everything around a window is drawn there.

```mermaid
flowchart LR
  app["Any app<br/>GTK, Qt, Electron"] -->|"xdg_toplevel<br/>picture and size"| win["windows/<br/>place, tile, title bar"]
  kit["BarrierKit app"] -->|"limitless_effects_v1<br/>glass and materials"| proto["protocols/effects.rs"]
  shell["malaysia-shell<br/>Window menu"] -->|"limitless_arrange_v1"| win
  ctd["ctdesign<br/>radii, shadows, glass"] --> fx
  tokens["design/tokens.json"] --> work["workspaces/<br/>Desktops, Expansion"]
  win --> work
  work --> fx["effects/<br/>corner, lines, shadow, glass"]
  proto --> fx
  fx --> filter["display_filter.rs"]
  filter --> screen["Displays"]
```

### How a window is put together

`crates/compositor/src/effects/mod.rs` (`push_window`) stacks each window, front
to back:

| Layer | File in `effects/` | What it draws |
|---|---|---|
| Popups | `mod.rs` | Menus and popovers, over the window. |
| Lines | `lines.rs` | The outline and the inner line. |
| Title bar | `bar.rs` | Malaysia's own, when the app has none. |
| The app's picture | `clip.rs`, `corner/` | Cut to the macOS corner. |
| Glass and materials | `blur/` | What is behind the window, blurred, where the app asked for it. |
| Shadow | `shadow.rs` | Shaded only around the window. |

### Why the compositor and not each app

- Only the compositor has what is behind a window, so only it can blur it.
- A GTK, a Qt and an Electron app get the same corner, lines and shadow, and
  none of them needs changes.
- The rule is that the inside of an app is its own, and what surrounds it belongs
  to the compositor.
- The figures come from `ctdesign`, the design library that BarrierKit apps
  use as well, so both sides agree. Those of the desktop's own parts are in
  `crates/design/tokens.json`.

### Frames and title bars

- Every window gets the macOS corner, outline, inner line and shadow.
- An app that asks for a server-side title bar (`xdg-decoration`, or
  `org_kde_kwin_server_decoration` for GTK 3 apps with no header bar) gets
  macOS's 32-point bar from `ctdesign`, with its buttons in the order and on the
  side of `button_layout`.
- Its traffic lights look like BarrierKit's: in dark the lower half of each
  light carries a round glow, a glyph darkens the light under it instead of
  covering it, and on a display below 2x a pressed light is the resting one
  enlarged, so its edge and its glyph are soft. The colors and the shape of
  the glow come from `ctdesign`; `effects/light.frag` draws them.
- GTK 4, libadwaita and BarrierKit apps keep their own bar.
- An app that states no decoration mode at all, such as WezTerm without `TITLE`
  in its `window_decorations`, gets the bar too, unless it is a GTK app.

The bar is in `crates/compositor/src/windows/title_bar.rs`.

### The three buttons

- **Red.** `windows/hide.rs` takes the last window off the screen and keeps the
  app. It holds for apps with an entry the Dock can show. A libadwaita app asks
  for it with `close_window` (`limitless_focus_v1` version 9); BarrierKit apps
  follow their own `should_terminate_after_last_window_closed`.
- **Yellow.** `windows/minimize.rs` bends the window with the Genie effect toward
  the edge the Dock sits on. `mineffect = "suck"` pours it through a point
  instead; the Dock's menu does not offer it, as macOS hides it. The Genie and
  Suck take 500 ms, and Scale 180 ms.
- **With a modal dialog open** over a window, its red light is grey and does
  nothing. Yellow and green stay lit and work, and the dialog minimizes, goes
  full screen and comes back with its window. The compositor does this on its own
  title bars, the libadwaita fork in its header bars, above the dimming, and
  BarrierKit in its own.

### Full screen

The code is in `crates/compositor/src/workspaces/full_screen.rs`.

- Windows with their own title bar move down with the menu bar, or draw their
  own bar under it and tell the compositor in each frame where it is
  (`limitless_focus_v1` version 8). The menu bar's lower edge stays there, so
  both move as one piece.
- GTK 3 and plain GTK 4 hide their bar in full screen. While the menu bar is
  shown Malaysia tells them they are maximized, so the bar comes back with its
  lights. The same happens in Split View.
- Firefox and the Chromium family keep their tabs and address bar, as on macOS,
  without lights at rest. With the menu bar comes Malaysia's own title bar, with
  the lights, and the tabs move down under it.
- That bar never shows the window's title in full screen and Split View. A video
  or F11 hides everything, and leaving it brings the tabs back.
- The browser's own lights go because `malaysia-prefsd` publishes an empty
  `button-layout` while a browser fills the screen (`ShowWindowButtons` on
  `org.malaysia.Preferences1`). A GTK app beside it in Split View gets
  Malaysia's title bar too.

### Work area and tiling

Windows open, zoom and tile inside the area the menu bar and the Dock leave
free, as macOS's `visibleFrame`. A Dock keeps its resting size (magnification
does not count); an auto-hidden Dock keeps only its 2-point reveal strip.

A window larger than that area is cut to it when it opens, and again each time
its app makes it larger by itself: GTK 3's file dialog goes back to its own size
whenever it gains or loses the focus. A size you give a window by hand stays.

When that area changes, every window gets new `configure_bounds`, a zoomed or
tiled window refits, and a window that was inside it moves or shrinks to stay
inside. The tiles are in `windows/tiling.rs`, the drag to an edge in
`windows/tile_drag.rs` and where a new window opens in `windows/placement.rs`.

The menu bar's Window menu asks through `limitless_arrange_v1`, which only
`malaysia-shell` may use.

### Desktops and Expansion

The row of Desktops is in `workspaces/desktops.rs` and Expansion in
`workspaces/expansion/`. The windows in it are the live ones, drawn smaller by
the same `push_window`, so a video keeps playing. The compositor owns both
because no client can see the other apps' windows. Every display keeps its own
place in the row and its own slide (`View`, in its `Frames`); a full-screen
Space is in the row of its display alone, so positions on a display count only
the entries it shows. A Dock that hides comes out while Expansion is open, on the
spring measured in macOS, and the windows leave it room; the compositor tells it
with `org.malaysia.Dock.ExpansionOpened` and `ExpansionClosed`.

### Sheets, alerts and panels

- A modal child window (`xdg_wm_dialog_v1`) is a sheet: it animates in and out
  and stays centered on its window when its size changes. Opened from a menu, it
  takes the keyboard when the menu closes. See `windows/sheet.rs`.
- An alert of the desktop with no window of its own (a password, a permission,
  Shut Down) grows from its centre past its size and settles in 430 ms, as
  macOS's do. With Reduce Motion it just appears. The values are
  `window.alert` in `crates/design/tokens.json`.
- A sheet and its window move together, whichever is dragged.
- Under a sheet of another process, such as the portal's Open and Save panels,
  the compositor dims the window and keeps clicks from it; a sheet of the app
  itself leaves both to the app. The menu bar stays the app's, and hiding the app
  hides the sheet.
- A BarrierKit panel behaves as `NSPanel`, macOS's floating window.
- An alert's panel is the regular Liquid Glass without the app asking for it,
  live while the alert grows in and fades out, and an opaque fill while its app
  is not in front.
- That alert has a window's outer line and a bright inner one, also over a
  surface that is no window, such as Greetings, where it is a popup.
- A sheet's panel is always opaque and takes the wallpaper's tint as a window
  does, where macOS leaves it neutral.

### Menus and popovers

- The compositor draws the outline and shadow of menus and popovers, and a
  popover's arrow. The arrow's height takes whole pixels, so the body's edge
  beside it is as sharp as the other three.
- A popover grows from its button with macOS's spring and closes in one frame.
- A dismissed menu stays drawn while its app fades it out. A menu its app
  destroys fades out from its last look over 250 ms, its glass still live, unless
  another menu of its parent replaces it. With Reduce Motion there is no fade.

### Hidden apps nap

An app whose windows are all closed with the red button or hidden gets the
`suspended` state and stops drawing. As App Nap does, it is slowed down, never
frozen: its systemd unit gets the idle share of the processor, what is left when
nobody else wants it.

After 30 seconds the kernel takes back the memory it does not use, into swap when
there is one. An app that is playing (MPRIS, the standard for media players) is
left alone, and showing a window ends the nap at once. See
`crates/compositor/src/nap.rs`.

### Motion

- Zoom moves the frame along macOS 27's sine and a tile along its overdamped
  spring. A window grows from 98 % to its size as it opens, without a fade; a
  panel, a full-screen window and Reduce Motion skip it. A closing window fades
  and shrinks to 98 %. The traffic lights' glyphs
  fade and a pressed light relaxes as AppKit's.
- When light or dark, the accent or the wallpaper changes, the compositor keeps
  a picture of every display as it was, its materials and glass included, until
  each window and shell surface on screen draws the new look (at most
  `THEME_FADE_WAIT_MS`).
- Then it fades the picture out over `DURATION_SLOW_MS` (`theme_fade.rs`). There
  is no fade with Reduce Motion or while the screen is locked.

### Materials and glass

A BarrierKit app asks through `limitless_effects_v1` for a material or Liquid
Glass behind part of a window, a bar, a popup or a Bottom layer surface such as
Fushi's desktop. The compositor draws it (`effects/blur/`).

- Each rect of a glass may take its own style (`set_styles`), as Control
  Center's clear modules over its regular gallery.
- A glass that fills its whole popup or shell surface, as the panels of the
  menu bar's capsules, has a clean corner. It draws no rim outside its shape,
  which the surface would cut at its straight edges and leave only in the
  corners, and it rounds with the plain arc that the surface's own picture
  draws over it, not the continuous corner. A window's glass keeps both, as
  the compositor cuts a window's corner itself.
- With Reduce Transparency each region is an opaque fill instead, which keeps
  the wallpaper tint while Tint window background with wallpaper color is on.
- When a window gains or loses main, its regions fade between their two looks
  over 250 ms (at once with Reduce Motion).
- A shell surface's plates fade with the surface through `set_opacity`.
- A popup's material, frame lines and shadow turn with `set_rotation`, as the
  Dock's fan tilts its names.
- A held switch or slider knob, in a window, a popup or a shell surface, is a
  clear lens drawn over the track with a soft shadow below it (`set_knobs`). A
  slider's lens is the Dock's and a switch's its own.

### Text that stays readable on glass

Under a menu or a glass popup the compositor reads how light its blurred glass
is, at most four times a second and without waiting on the GPU
(`effects/blur/probe.rs`). It tells the app through
`limitless_focus_surface_v1.glass` whenever the ink that suits it turns from dark
to light or back.

With Reduce Transparency it reports the opaque fill it draws there instead, a
menu's reduced fill or a glass's constant color with its wallpaper tint, never
what that fill hides.

### Wallpaper tint

Through `limitless_focus_manager_v1` the compositor tells a BarrierKit app the
average color of the wallpaper behind its window, following the window as it
moves (`crates/compositor/src/wallpaper/tint.rs`).

With `wallpaper_tinting` and Sidebars checked, the sidebar material takes that
color at the chosen strength, by the rule the kit's own sidebar and GTK's follow.
The app shifts its window, toolbar, content and form cards one step towards it,
as macOS's desktop tinting does.

With Controls checked, the glass inside a window, as the capsules of its toolbar,
is as colored as the window. The glass lets part of the window's color through
and adds its own gray; the compositor tints that gray by the same rule
(`take_tint` in `effects/blur/glass.rs`). It does the same when the window color
is the accent. With no tint the glass is the measured one.

- With several displays the wallpaper of each one is read, placed as the
  displays are: a window takes the color of the display it is on, and a window
  across two takes the color of what it covers of each. What hangs past a
  display, where there is no other, does not count.
- Under a wallpaper that keeps moving, Fluid Ink or a shader, the color is the
  wallpaper's stored dominant one for every window, so the windows are not
  redrawn several times a second. Three seconds of change in a row count as
  moving, and a second of rest brings the color under each window back. While
  it moves the wallpaper is not read again; a moving wallpaper on one display
  gives the dominant color to the windows of every display.
- The compositor's own title bar on other apps (Qt, foot) takes the same toolbar
  color from the wallpaper behind its window. GTK and Qt apps get theirs through
  [the portal](portals.md).

### Display filters

The last step before the display. Zoom, the color filters, Invert colors, Display
contrast and Night Shift share one pass over the finished picture
(`crates/compositor/src/display_filter.rs`). With all of them off it is left out,
and screenshots never have it. [Accessibility](accessibility.md) says how to use
them and how they work.

## Limits

- Expansion has no hot corners and no four-finger or pinch gestures.
- Three-finger gestures work only when Malaysia runs directly on a display, not
  nested in another desktop.
- The roadmap lists the rest for [windows](../ROADMAP.md#windows),
  [full screen and Split View](../ROADMAP.md#full-screen-and-split-view),
  [Expansion](../ROADMAP.md#expansion) and [effects](../ROADMAP.md#effects).
