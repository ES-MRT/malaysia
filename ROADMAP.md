# Roadmap

Malaysia is being rebuilt from its foundation. Each step adds one dependency
or one Smithay feature and one visible result. A step is done when it passes
the checks in [README.md](README.md#check), is shown working and is pushed to
`the-culling-branch`.

Last update: 2026-12-12.

## Status

Steps 1 to 87 are done; [Next](#next) lists what comes. Nested, it has run on the development laptop's AMD GPU; directly on a
real display it has not run yet.

## Steps

Steps 1 to 8b were the first stage: the compositor runs directly on hardware
and nested.

| Step | What it adds | Result and verification | State |
|---|---|---|---|
| 1 | Smithay, event loop, Wayland socket | One colour in a nested window. | done `8bbad9a` |
| 2 | DRM/KMS through GBM and GLES | The same colour directly on a display. | done `da8a2c9` |
| 3 | Logging with `tracing` | Smithay's and the compositor's messages. | done `017f0a4` |
| 4 | `wl_compositor`, `wl_shm`, `xdg_shell`, `wl_output` | An app drawn on screen. | done `80a5b31` |
| 5 | The winit backend shares the frame code with DRM | The compositor inside another desktop. | done `7f75682` |
| 6 | Seat: keyboard and pointer | Typing in a window. | done `9427c17` |
| 7a | Nix package and NixOS test machine | The compositor on a virtual GPU in a full session. | done `8c058c3` |
| 7b | libseat | Start from a TTY as a user; pause and resume on VT switch. | done `447a64a` |
| 8a | udev and libinput | Real keyboard and mouse, GPU found alone, Ctrl+Alt+Fn and Ctrl+Alt+Backspace. | done `983e166` |
| 8b | Cursor | A visible pointer on a real display. | done `aa62ca9` |
| review | Code read against Smithay's source | Fixes for focus, hidden errors and a retried frame. | done `afa81d4` |
| 9 | `xdg_popup` with grabs | Menus, submenus and context menus kept inside the display. | done `5c5d116` |
| 10 | Integer output scale with mutter's rule; nested, the host's | Windows, menus and cursor at 2 on HiDPI. | done `17d9fe9` |
| 11 | `wp_fractional_scale_v1`, `wp_viewporter`, mutter's fractional rule | A sharp terminal at 5/3. | done `44fba23` |
| 12 | `limitless_window_style_v1` version 1 | A BarrierKit app leaves its frame to the compositor. | done `da4b026` |
| 13 | `calloop` signals | SIGTERM, SIGINT and SIGHUP stop cleanly and remove the socket. | done `6c0389c` |
| review | Audit on the Linux laptop | Nested, stops when the host goes and releases keys; a refused menu grab closes the menu. | done |
| 14 | `ctdesign` and the effects module | The continuous corner, outline and inner line, light and dark. | done `e43b9a5` |
| 15 | Window shadow from `WINDOW_SHADOW_*` | The macOS shadow, stronger under the main window. | done `2ed869e` |
| 16 | One `Space` per Desktop | Ctrl+Left and Ctrl+Right switch Desktops. | done `5837b11` |
| 17 | Animation clock and `DESKTOP_SWITCH_*` spring | Desktops slide with a black band of 64; a second press carries on. | done `174f353` |
| 18 | `suspended` for hidden Desktops | Hidden clients are told they are suspended and shown again. | done `8b5cf44` |
| 19 | `xdg_toplevel.move` | A window dragged by its title bar. | done `bbbedb9` |
| 20 | A dragged window goes along | Ctrl+arrow while holding a window takes it to that Desktop. | done `ca36aeb` |
| 21 | Cascade with `WINDOW_CASCADE_STEP` and `WINDOW_CENTER_TOP` | First window centred, next ones 29 right and down, dialogs over their parent. | done `f0df1b9` |
| 22 | `xdg_toplevel.resize` | Resize by edges and corners. | done `1ee5505` |
| 23 | Keyboard tiling | Fill, Center, halves and Return to Previous Size. | done `219f8d3` |
| 24 | Expansion on a key | Ctrl+Up spreads windows with no overlap on a spring of ω0 25. | done `6b8fa7c` |
| 25 | Expansion's strip | Live thumbnails of every Space, "+" and close. | done `dc70f98` |
| 26 | Drag to a Space in Expansion | A window dropped on a thumbnail moves there. | done `1d0bd89` |
| 27 | Hover ring, Ctrl+arrows in Expansion | Accent ring; spread windows slide to the next Desktop. | done |
| 28 | Nothing jumps in Expansion | Windows move to new slots on the spring; a drop on "+" makes a Desktop. | done |
| 29 | Text with `cosmic-text` | Desktop names and the hovered window's title. | done |
| 30 | Blur under the strip | The strip is macOS's material. | done |
| 31 | Full screen from a client | A Space of its own after its Desktop; leaving restores the frame. | done |
| 32 | `malaysia-expansion` and `limitless_expansion_v1` | A program and desktop entry that toggle Expansion. | done |
| 33 | Ctrl+Alt+F | Full screen and back by key. | done |
| 34 | Full-screen transition | The window grows in place while the row slides. | done |
| 35 | Split View by key | Two windows side by side with a black divider of 12. | done |
| 36 | The divider | Drag to resize, stop at 87, double-click to equalise. | done |
| 37 | Three-finger swipes | Open, close and slide the row, following the fingers. | done |
| 38 | The rest of Expansion | Alt+click, Ctrl+digit, the "+" preview, reorder, drop into Split View, Space, App Exposé, "No Available Windows". | done |
| 39 | Expansion as measured, passes 3 and 4 | A held window shrinks toward the strip; Split View preview; ring 3 outside. | done |
| 40 | Expansion's drop as measured | A released window flies to where it lands. | done |
| 41 | `ctappearance` read by `config/` | `color_scheme` and `reduced_motion` from `appearance.domain`. | done |
| 42 | The store followed live | Scheme, accent and Reduce Motion change with no restart. | done |
| 43 | wlr-layer-shell Background layer | A wallpaper under every Desktop, in thumbnails and under the strip. | done |
| 44 | `linux-dmabuf` | `eglgears_wayland` and `vkcube` draw on a hardware GPU; not offered on a software one. | done |
| 45 | `malaysia-wallpaper` with `wgpu` and `libheif-rs` | A HEIC fills one surface per display, on RADV or lavapipe. | done |
| 46 | Video with `ferricast-player` and VA-API | A looping video; H.264 1080p30 costs 6 to 7 % of a core on the GPU against 47 % in software. | done |
| 47 | `limitless_effects_v1`: the `sidebar` material | Fushi's sidebar blurs what is behind it. | done |
| 48 | `limitless_focus_manager_v1` version 3, `wallpaper` event | BarrierKit windows take the wallpaper's tint. | done |
| 49 | Every material and glass, on any surface and popup | Fushi's toolbar capsules are blurred and veiled. | done |
| 50 | Reduced fills | With Reduce Transparency each region is its kind's opaque fill. | done |
| 51 | Scroll edge | Content under Fushi's bars is blurred and toned. | done |
| 52 | Small Liquid Glass (under 64 points) | Toolbar capsules bend what is under them, with tone and rim. | done |
| 53 | Large Liquid Glass body, BarrierKit `5a58ae20` | A large glass blurs more toward its centre. | done |
| 54 | Popover spring | Edit Tags grows from its button. | done |
| 55 | Menus and popovers as glass | | planned |
| 56 | Drag and drop | A folder dragged in Fushi carries its icon; Escape, a Desktop switch or Expansion cancel. | done |
| 57 | `limitless_effects_v1` version 2: glass place, `inspector`, BarrierKit `3993d9fa` | In dark, toolbar capsules take Finder's look. | done |
| 58 | `xdg_wm_dialog_v1` sheets | A sheet has its own shadow; its parent stays main. | done |
| 59 | Top and Overlay layers, work area | Shell panels sit over the top; windows start below them. | done |
| 60 | `org_kde_kwin_appmenu`, `limitless_focus_v1` version 6, BarrierKit `a3dfec22` | The shell learns the focused window's menus. | done |
| 61 | `malaysia-shell menubar` | A 30-point bar with the app's menus and the clock. | done |
| 62 | Menu bar in full screen, BarrierKit `50654479` | The bar slides down at the top edge with the app's title bar. | done |
| 63 | `limitless_window_style_v1` version 2: popup frames, popover arrow | Popups get outline, shadow and arrow from the compositor. | done |
| 64 | Finder's dark menu and popover frames | Measured outline, inner rim and menu shadow. | done |
| 65 | Option alternates in bar menus | Holding Option swaps items. | done |
| 66 | Bar menus open one point below the bar | As macOS draws them. | done |
| 67 | A dark menu's outline all around | The owner's choice; Finder has none at top and bottom. | done |
| 68 | `malaysia-shell dock`, `zwlr_foreign_toplevel_manager_v1` | The Dock opens apps and windows; with nothing focused the bar is Fushi's. | done |
| 69 | Server-side title bars, BarrierKit `626e1fa4` | foot, Qt, KDE and GTK 3 apps get macOS's bar. | done |
| 70 | `com.canonical.AppMenu.Registrar`, frozen-app worker | Qt and KDE menus in the bar; a frozen app shows only its name. | done |
| 71 | `malaysia-config`, macOS's solid default look | Neutral colours; Dock apps and key repeat from files. | done |
| 72 | Reduce Transparency on by default | Menu bar #202020 and #dadada; solid sidebars. | done |
| 73 | `limitless_arrange_v1`: the Window menu | Fill, Center, Move & Resize and Full Screen Tile. | done |
| 74 | Black menu bar over full screen | `bar` sent while a full-screen Space is current. | done |
| 75 | Server-side bar under the full-screen menu bar | foot's bar comes down and the window moves with it. | done |
| 76 | Nothing behind the menu bar; top edge opens Expansion | Held 180 ms at the top (not measured on macOS). | done |
| 77 | `windows/closing.rs` snapshots | Sheets slide in and out; alerts fade and shrink. | done |
| 78 | BarrierKit `2cacc42`: alert grow | .9 to 1.017 at 161 ms to 1 at 245 ms. | done |
| 79 | BarrierKit `17e4296`: Icon Composer documents in the Dock | Own art per icon style and tone. | done |
| 80 | BarrierKit `320b1ea`: the Dock under Reduce Transparency | Luma wash, outline, inner glow and separator; light within 5 of macOS. | done |
| 80 | D-Bus activation in the Dock | `Activate` and `Open` through `org.freedesktop.Application`. | done |
| 81 | Bottom layer for Fushi's desktop, BarrierKit `75439a8` | Fushi's desktop under the windows, still while Desktops slide. | done |
| 82 | BarrierKit `3735658`: Dock wash power | Dark Dock #3b0000 over red, as macOS. | done |
| 83 | `limitless_window_style_v1` version 3: `set_panel`, children above parent | Panels never become main and float above their app. | done |
| 84 | `xdg_activation_v1` | A key-only-if-needed panel takes the keyboard with a valid token. | done |
| 85 | Portal Wallpaper backend, PNG and JPEG | "Set Desktop Picture" swaps the picture. | done |
| 86 | Minimize into the Dock, BarrierKit `fa156be` | Genie or Scale in 500 ms; a tile before the Trash restores it. | done |
| 87 | Trash empty or full | The Trash icon follows `$XDG_DATA_HOME/Trash/files`. | done |
| 88 | Audit of steps 61–87 | A restored window returns to its own Desktop; minimize releases popup grabs and skips a window with a sheet; Dock thumbnails follow the Dock; the Dock plate fades and follows dark/light; oversized wallpapers are refused. Seen in the box: Genie out and back from the tile. | done |
| 89 | Portal Screenshot `PickColor` in the compositor | A loupe follows the pointer; a click gives BarrierKit's Colors panel the exact pixel, Escape cancels. | done |

## Next

1. The spring of a tile (measured: ω0 45, ζ 1.38, 240 ms), then pairs and
   quarters, then restoring a tiled window when it is dragged away.
2. Liquid Glass, in order:
   1. The shadow of a large glass, from the outer rim table; a large glass in
      a window that is not main, once `ctdesign` gives the inactive look its
      own blur.
   2. Step 55: menus and popovers as glass. Sheets and tooltips stay plain
      materials.
   3. Glass containers that merge, about 9 points apart, once BarrierKit
      groups its toolbar.
   4. The toolbar place in light and at scale 2.
3. `bk` components: the lock screen and the screen capture portal.
4. Hotplug and several displays.
5. Laptop needs: display power, idle and touchpad settings such as
   tap-to-click.
6. The rest of window management, the shell and the apps, with the first
   system-service proxy (`cursetools`).

## Known gaps

### Session, hardware and output

- Displays and GPUs are read once at start: no hotplug, one display.
- The compositor must start on the active VT. Under logind, Ctrl+Alt+Fn needs
  polkit; without it the switch is refused and logged.
- A display mode with a zero total or refresh would panic the compositor.
- No page-flip watchdog: a page flip the kernel never reports freezes the
  screen until the next VT switch.
- If the session cannot resume, drawing is retried on every refresh with a
  warning each time.
- Nested works only inside a Wayland host, not X11, and the host draws its own
  cursor instead of the client's.
- The compositor starts no session and no program, so nothing exports
  `XDG_CURRENT_DESKTOP`. The `malaysia-expansion` entry, shown only in
  `X-Malaysia`, appears in no menu; `desktop-file-validate` refuses a bare
  `Malaysia`.
- The scale follows mutter's rule and cannot be set by hand. A display that
  reports a wrong size gets a wrong scale; one that reports none gets 1.
- At 1.25 and 1.75 a subsurface decoration such as foot's title bar sits one
  pixel low and loses a row (Smithay's rounding).
- A client without `wp_fractional_scale_v1` (GTK 3) draws at the next whole
  scale and is scaled down, a little soft. `wl_shm` clients fill up to four
  times the pixels on the CPU above scale 1.
- `foot` snaps to its cells at its first configure after a fractional scale and
  loses a few pixels of height the first time its state changes.
- The desktop font, Adwaita Sans, is asked for by name; with no font there is
  no text. Nothing makes it the apps' default. The machine check does not
  install it, because its OCR then misses the text editor, so its names use
  DejaVu Sans.
- Each frame that renders nothing inserts a one-shot timer for its frame
  callbacks; a reusable timer is not done.
- The spring is read when the frame is rendered, not when it is presented.

### Input and cursor

- Clients are not told which display the cursor is on, so some toolkits draw
  a soft cursor above scale 1. foot and GTK are right.
- The fallback cursor is a white square; there are no cursor themes and no
  cursor shapes (the Split View divider shows no resize cursor).
- The pointer starts at the top left corner.
- Letters in key bindings are matched by keysym, so a non-Latin layout has no
  F, C or R; digits are matched by key position.
- Ctrl+Left, Ctrl+Right, Ctrl+Up, Ctrl+Down and Ctrl+Alt+F are taken from
  apps (Ctrl+Alt+F is Emacs's forward-sexp), and Escape while Expansion is
  open. Super stands in for fn, so Ctrl+Super+F is Fill, where macOS's
  Control+Command+F is full screen.
- `pointer-gestures` is not served, and the nested session gets no swipes.
- Swipes follow gnome-shell's rule (300 to open Expansion, 400 per entry, one
  entry at most), since macOS's is not measured. Only three fingers count.
- With a Qt app Smithay logs `surface missing from known popups` when a menu
  closes; the menus work.

### Windows

- Only sheets and alerts animate on close; other windows disappear at once.
- Every window is cut to its window geometry, so a client's own shadow (GTK)
  is not shown. A rotated or flipped buffer is drawn square.
- A window narrower or shorter than 3.5 times its corner gets Figma's shorter
  tails; macOS is not measured there.
- Placement cascades per Desktop for any client; macOS cascades per app. Where
  the cascade restarts and where macOS opens the first document window are not
  measured. A window keeps its place when remapped or resized.
- A dialog is centred on its parent only when the parent is on the same
  Desktop and placed; otherwise it joins the cascade.
- Every new window opens on the current Desktop and takes the focus, even a
  window of an app on a hidden Desktop (full screen is below). Its bounds are
  the display's size, not sent again when the display changes, and GTK 3 does
  not read them.
- Move and resize start only from the bar and edges the compositor draws: no
  modifier drag, touch or tablet drag, edge snapping or drag to the display
  edge. A window can be dragged until only the held point is on screen.
- After a drag, the pointer focus and position are one motion behind until the
  next motion. A move started before a resize's last commit can leave the
  window displaced.
- A tile is applied at once, with no spring, pairs or quarters by key; a
  tiled window dragged away keeps its tiled size. A tile sends only a size, no
  `tiled` or `maximized` state, and does not follow a display size change.
  `WINDOW_TILE_MARGIN` is 0 because macOS's margin is not measured.
- Tiling quirks: an answer that arrives after a new move still lands the tile;
  a tile asked before a Return to Previous Size is answered saves the tiled
  frame; Return to Previous Size ignores later manual moves; a focus change
  between a resize's end and a tile's commit sends 0x0 first; a terminal
  leaves a gap of up to its cell size; a window whose minimum size is above a
  quarter ignores a quarter tile.
- Ours restores position and size and refuses a tile outside the client's
  minimum and maximum; what macOS does in both cases is not measured.
- The line under a server-side bar is the bar's last row, where macOS draws it
  in the content's first row.
- A maximize request gets a configure that changes nothing.
- That Ctrl+arrow carries a held window comes from macOS users, not Apple or a
  measurement. No «Assign To». A window on another Desktop is not activated, and the Dock
  sends no activation token.

### Desktops and the slide

- A dragged window released mid-slide stays still until the strip rests; a
  second press before that makes it jump. A second press carries the strip's
  speed and can overshoot by 6 % of a Desktop (not measured on macOS).
- A window wider than the display shows over the next Desktop during the
  slide, and the pointer hits the target Desktop at its rest position.
- A slide redraws the whole display for about 1.1 s; nested in a debug build it
  costs 49 to 78 ms of CPU against 4 ms for an instant switch.
- The Desktop left keeps its frame callbacks until the strip rests, and its top
  window takes the not-main shadow at the key press.
- A hidden window gets no frame callback after the `suspended` one, so a
  client that draws without waiting sleeps until shown.
- A pointer grab ends at the switch and closes the popups left behind.
- The gap colour `DESKTOP_GAP_COLOR` was observed, not sampled.

### Full screen and Split View

- Ctrl+Alt+F acts on the front window of the current entry, does nothing in
  Expansion or on a layout without a Latin f. A browser hides its toolbar too,
  as Wayland has one full-screen state.
- The transition scales the client's new buffer, with no snapshot of the old
  one, no cross-fade and no old title bar. All edges follow one spring; macOS's
  left and top edges lead, and its slide back is near a 380 ms bezier. Leaving
  starts from the whole display. Only the current entry animates, and
  Ctrl+arrow during the slide back removes the black place at once.
- A window of the same app opened over a full-screen Space stays there; another
  app's goes to Desktop 1. All return to the full-screen window's Desktop of
  origin when it leaves; macOS sends them to Desktop 1 when another Desktop is
  current. After a reorder, when that Desktop is not right before its Space,
  the row jumps with no slide.
- A portal dialog (Save As) has no parent until xdg-foreign, so over a
  full-screen app it goes to Desktop 1.
- The row holds 16 entries; with 16, full screen is answered without the
  state. Expansion draws no black behind a full-screen window and has no
  button to leave full screen; a full-screen Space is named by its `app_id`.
- An app that draws its own bar without `set_overlay` is not moved down when
  the menu bar comes down.
- Split View: each window is told it is tiled on all four edges; a client that
  keeps another width (foot) moves the gap off 12. While one window has not
  answered the other waits, and the key again sends both back. A tile under 87,
  or a window that does not fit, makes the key do nothing. A window whose
  minimum width passes half the display gets a wider tile. The divider does not
  snap and keeps its width in pixels. A double-click on another Split View's
  divider at the same place counts. The strip joins both `app_id`s with "and"
  in English. macOS's green-button menu for Split View is not built.
- A window dropped into a Split View is fitted to its width, where macOS
  stretches it, and keeps its own width as tile (one macOS run). One that never
  answers stays in the placeholder until the next click, drag or close, and
  leaves the full-screen one at half width.
- Only the first window of a Split View Space is told about the menu bar.

### Expansion

- Missing: hot corner, Mission Control key, four-finger and pinch gestures,
  Spaces ordered by recent use, Show Desktop, Option to show every close
  button, several displays, the menu bar and Dock inside Expansion, and
  shadows, corners and frame lines of the windows in thumbnails.
- Any client may toggle Expansion through `limitless_expansion_v1` apart from
  the `/proc/<pid>/exe` check; on macOS only the Dock opens Mission Control.
  `security-context-v1` (in Smithay, about 25 lines) would tell only sandboxed
  apps apart.
- The layout is the fit of the Mac script: within 3 points for one to three
  windows, 11 to 33 off for a corner pair, far off for four or more cascaded
  windows (nine end at .513 where macOS gave .434). A slot can pass the margin
  by 2 at the sides and 3 at top and bottom. The margins come from one display
  size and assume no Dock.
- A new layout (window opened, closed or resized, or the nested window resized)
  jumps to its slots. A popup mapped in Expansion is unscaled; frame lines stay
  one pixel at every scale. A click during closing reaches the real frames.
- The strip: blur works on an eighth-size copy that needs OpenGL ES 3; without
  it the strip is a flat veil. Twenty Ctrl+arrow slides cost 2.5 s of CPU
  instead of 1.8 (debug, nested). Only the dark material is measured. A dragged
  window is drawn above it. More Spaces than fit run off both sides. Every
  client draws at full rate while thumbnails show. With no wallpaper the strip
  and an empty thumbnail are 8 levels apart. The strip does not grow when the
  pointer is already at the top as Expansion opens, until it moves.
- Names are "Desktop" and a number, in English, at 14 and 12 points fitted to
  macOS's ink width. Cell names go when the strip grows and thumbnails appear
  at their final place; the hand-over is not measured.
- The hovered title shows only while nothing moves, with no fade, in a flat
  gray 244 at .365 capsule where macOS draws a light material. Only one capsule
  shows per frame, so sliding between two empty Desktops shows one.
- The ring of the current thumbnail and the hover ring use BarrierKit's accent,
  not macOS's blue. The hover ring shows at rest width while other windows
  move, where macOS shows none or a scaled one; it is drawn under the shadows
  of windows above and of the strip, and through the strip while opening.
  Nested, it stays when the pointer leaves the host window. The close button's
  cross is not measured.
- Adding a Desktop: the "+" preview within 80 of the right edge, its reach and
  motion are guesses; only the last Desktop's removal was measured. A Space
  removed while a new Desktop docks or peeks makes the row jump a frame. A
  click on another thumbnail slides the row as Expansion closes; macOS closes
  into it (low confidence). Reordered thumbnails snap with no motion.
- The windows of a removed Desktop land above the heir's, and the top one takes
  the focus.
- Ctrl+arrows, Ctrl+digit and Alt+click are ignored during a window drag; a
  click during their slide picks by the slot at rest. A Desktop still sliding
  out as Expansion opens, or an arrow during the strip's growth, can show old
  slots, and the band and the left Desktop pass under the strip.
- Dragging: the held window keeps its scale below its start point (not measured
  on macOS, nor with windows of another shape). Its old miniature leaves in one
  frame, where macOS takes three. While it flies it is hit at its slot. A
  change while windows move restarts their spring from rest.
- Space enlarges a window to at most its own size; macOS's preview size and
  motion are not measured.
- App Exposé matches by `app_id` (or client), in a grid of ⌈√n⌉ columns 40
  apart; four 1200×800 windows get about .81 where macOS gave .768. Other
  counts and how macOS hides other apps are not measured. Ctrl+arrows, digits
  and sideways swipes do nothing in it.

### Popups, menus and drag and drop

- A click outside an open menu closes it and also reaches the window under it
  without focusing it; KWin keeps that click.
- When an app closes its menu, focus and the pointer grab return at once. A
  popup destroyed before its child is a protocol error, as in wlroots. A menu
  from a popup with no grab is refused. A grabless popup that goes away leaves
  the pointer on it until the next motion; an unmapped grabbing popup keeps
  its grab.
- A popover grows (312 ms, bounce 0.19) from its anchor with a flat fill until
  full size, and nothing is drawn when it goes. It does not carry child popups,
  does not grow again when remapped, and grows after showing whole if the
  material is asked late. Menus and popovers close in one frame, as Finder.
- A drag from inside a menu is refused by Smithay (the grab has another
  serial).

### Sheets and panels

- A sheet does not move with its parent. A click on the parent raises the
  sheet and gives it the keyboard. Tiling and full-screen keys act on the
  sheet, and Expansion shows it as a window. A GTK or Qt modal dialog with a
  parent gets the sheet's shadow.
- A light alert uses the sheet's material, as its tint is not measured.
- The alert's settle curve is not measured. Fushi dims a sheet's parent
  itself; the compositor adds none.

### Effects

- Reduce Motion lands every spring at once, as gnome-shell does; macOS fades
  instead, which is not built.
- Materials: sidebar, menu, popover, tooltip, sheet and HUD read `ctdesign`'s
  measured rows; the other eight draw the sidebar's. A real macOS 27 menu or
  popover is glass (step 55). A sheet is its veil, opaque in light and 90 % in
  dark. Not drawn: `ext-background-effect-v1` and macOS's 5 % colour layer.
- A surface holds one effect, so a visual and a glass effect replace each
  other; an effect with no material or style draws nothing. The blending mode
  is ignored. A region with its own radius is not cut to the window corner.
  Thumbnails show only the regions of the window's own surface.
- A region turns from solid to blur only when Expansion or the full-screen
  growth ends. Any client may ask for effects. Each region is its own capture,
  up to 16 per surface; the GPU cost is not measured.
- Reduce Transparency and `contrast` are read as one switch: the same reduced
  fills, not macOS's Increase Contrast ones (a dark menu 50 against macOS's
  20). Fills: sidebar 247/20 (SwiftUI's; the material measures 246/56), menu
  236/50, popover 234/44, tooltip 246/56, HUD 228/38, sheet 255/30. Only the
  fill is the compositor's; outline, rim and shadow of menus, sheets and
  toolbar groups are the client's. Expansion's strip stays a 40 % tint with no
  blur. With reduced fills in a window that is not main, macOS has no
  measurement.
- Every glass under Reduce Transparency is one constant colour (regular 255/51,
  clear 64/21), on purpose: macOS's reduced glass still follows the backdrop.
- Glass: a glass with no corner radius, and a large glass in a window that is
  not main, are built from `TOOLGROUP_BG` and the regular `MATERIAL` tier with
  no saturation. No glass has a shadow; there are no containers. Small glass
  does not blur the last point inside the edge, as the reference does. While a
  popover grows or Expansion is open, glass is a flat veil. A 64-point glass
  takes the full tone delta with no blur.
- Toolbar place: drawn only in dark; light, Reduce Transparency and a large
  not-main glass use the generic glass. Not measured, drawn as the protocol
  reads: the outline between top and ends, the toolbar lens, clear glass with a
  place, scale 2. The `inspector` fill in a light not-main window and under
  Reduce Transparency is not measured.
- Scroll edge: one blur width (macOS goes from 4.0 to 3.3); the path bar's
  pocket is inferred; the three styles draw alike. Under Reduce Transparency
  the strip is the window background and macOS's toolbar hairline is missing.
  Its not-main look is not measured. In Expansion it is not drawn. A bar over a
  sidebar would tone it too.
- An automatic scheme changes at its hour only on the next file change (no
  timer). An invalid file falls back to defaults until the next valid save.
  Nothing is published through `org.freedesktop.appearance` yet.

### Layer shell, wallpaper and private globals

- Layer clients and `malaysia-expansion` are told apart by `/proc/<pid>/exe`.
  As in KWin, this stops other and sandboxed programs, not same-user code that
  forks first, and a reused pid passes. The globals are still listed to every
  client.
- One wallpaper serves every display and Desktop; a wallpaper per Desktop
  needs `limitless_window_style_v1.set_desktop` (version 5). There is no
  wallpaper store; the picture is not kept after the session. A layer surface
  is not told the output's integer scale on its own. With the strip grown, the
  wallpaper in the row and in a thumbnail share one element id and are damaged
  whole each frame.
- `malaysia-wallpaper`: a 6400x3552 HEIC stays whole in video memory (91 MB)
  with no mipmaps, so a video may shimmer in a thumbnail. At some fractional
  scales one background column shows at the edge. A draw that fails twice
  stays away until the display changes. Each loop reopens the decoder. Dynamic
  HEIC shows only its primary picture; Display P3 is shown as sRGB; a video
  with no matrix is taken as BT.709. ferricast reads each frame back to the
  CPU. A lost GPU device ends the client and nothing restarts it.
- Portal: no `show-preview`; `lockscreen` fails and `both` sets only the
  background.
- Color picking: no `Screenshot` method; the loupe is square, samples one
  display and sets nearest filtering on every upscaled texture while it is open.
- `limitless_focus_v1`'s `desktop` and `glass` events are not sent.
  `limitless_window_style_v1` versions beyond 3 are not served.

### Shell

- Menu bar: menus fill only when their app comes to the front. Electron hides
  its menu bar when the Registrar exists. Return to Previous Size is never
  greyed; the shell does not know which window was arranged. The open title's
  highlight is not drawn. About and System Settings are greyed. The system
  symbol is a stand-in. A menu opened with Option held starts unswapped until
  the next Option event (BarrierKit). The full audit is in
  [docs/menubar-audit.md](docs/menubar-audit.md).
- Dock: no blur outside Reduce Transparency, magnification, auto-hide, slot
  motion, launch bounce or minimize into the app icon. It hides in full screen.
  An app whose `app_id` is not its desktop entry name gets a question mark. Its
  measures are shell constants until `ctdesign` has them. New Fushi Window does
  nothing when Fushi has windows and none is focused (BarrierKit turns it into
  Activate). The plate does not fade with the Dock when Expansion opens.
- Fushi's desktop: Show Desktop is missing.

## Not verified

Unless an item says otherwise, a step was checked nested, in the `vm.sh` box
on llvmpipe at scale 1 or on the laptop, and **not** directly on a real
display, on a hardware GPU (frame time included), at scale 2 or a fractional
scale, on a rotated output, or in the NixOS machine check.

### Hardware and session

- Directly on a display the compositor has run only on vkms and QEMU's
  virtio GPU with software rendering and QEMU's input. A real GPU driver on the
  direct backend, a touchpad and several GPUs are untested.
- Which path a real cursor takes: Smithay puts a cursor on the hardware plane
  only for an ARGB8888 `wl_shm` buffer at the output's exact scale, uncropped,
  untransformed and small enough; everything else is drawn in the frame.
- An absolute pointer ran only as QEMU's USB tablet.
- Signals on the direct backend, and a second signal while stopping (by
  calloop's code it ends the process with that signal's status).
- A refused menu grab, a frame lost while paused, a page flip never reported.
- Scroll and the clipboard.
- Scale: checked against mutter's table and a virtual 1600x900 panel at 5/3.
  A client's cursor above scale 1 on the direct backend, GTK 4 and Qt 6 at
  scale are not checked.
- Menus: one GTK 3 app and, nested, one Qt 6 app (FeatherPad). A popup that asks
  to move after it is shown is untested; GTK and Qt nested menus closed parent
  first, or closed while a button is held, are not checked.
- `linux-dmabuf`: only nested on the laptop's AMD GPU. The skip on a software
  GPU and a buffer that fails to import are not checked.

### Frame, shadow and slide

- Frame (step 14) and shadow (step 15): headless sway at 1, 1.25 and 2. To
  measure on a Mac: row 0 of the corner at 2x (15.15 computed, 16.00
  measured), and whether the light inner line exists. The shadow's top and
  left sides, corner and spread against a Mac capture, and GPU time, are not
  checked. CPU cost: lines element about 52.4 to 54.6 ms per second, shadow
  about 4 % under a scrolling terminal (debug).
- `set_bar` was not exercised with a real `bk` app; all four bars are 16 in
  BarrierKit's data, so it changes nothing today.
- The slide (step 17): a VT switch mid-slide. The carried window (step 20) gets
  `wl_surface.leave` and `enter` at the key.

### Windows, tiling and full screen

- Resize (step 22) and tiling (step 23): GTK 4; resize of a window smaller than
  about 43 points.
- Cascade (step 21): a dialog of a real toolkit.
- Full screen (step 31): a Qt app, a video player, a dialog of the full-screen
  window. Split View (steps 35, 38): GTK 4 and Qt in a tile, a non-US layout.
- Title bars (step 69): Split View, sheets and corners. A window that destroys
  its decoration object keeps the bar; hover and cursor update only on motion.
- Full-screen title bar (step 75): the box's VNC drops plain moves, so hovering
  the lights was checked with clicks.

### Expansion

- Steps 24 to 40 were checked nested at 1 and 5/3 (step 39 at 1 only), plus the machine check for
  steps 25, 29 to 40. Not checked: the strip's spring and the drop against a
  high-speed capture; a client that never takes its tile; a title in a script
  the fonts do not cover; the blurred copy's orientation on the DRM backend
  with something behind the strip; a real launcher for `malaysia-expansion`.
- Swipes (step 37): only a uinput touchpad in the machine check. A real
  touchpad, its feel, and a swipe across a VT switch.
- Covered only by tests: a click on a window mapped under a still pointer, a
  held window that dies, a flight whose Space closes, a full-screen Space
  opened during a move, libinput failing on a VT return, the protocol toggle
  cancelling a swipe, a swipe's release under Reduce Motion, a drop's flight.
- Private globals: a sandboxed client, App Exposé after its first window
  closes, the close button's pressed colour.

### Effects and BarrierKit apps

- Materials (steps 47 to 50): the tooltip and the HUD, the inactive solids,
  macOS's 5 % layer, light levels against a macOS capture, a resize, the
  strip's thumbnail of such a window, Expansion's strip and a not-main window
  under Reduce Transparency, the dark wallpaper tint.
- Sidebar edge mask: the top and bottom edges, and the content macOS lets in
  at the divider.
- Wallpaper tint (step 48): a moved or resized window, a video wallpaper.
  Fushi got 41, 35, 35 where macOS gives 37, 35, 35 (BarrierKit's model).
- Scroll edge (step 51): leading and trailing edges (unit test only), blur
  width against macOS, the reduced fill with an accent window colour,
  Increase Contrast or a tinted app.
- Small and large glass (steps 52, 53): scale 2 and fractional, where the
  half-resolution read and rim rows change; an odd pixel height off llvmpipe;
  a glass taller than the GPU's texture limit, which freezes the frame; the
  path when the shader does not compile; per-capsule blits and four blur
  passes per large glass on a hardware GPU.
- Popover (step 54): timing against macOS, a flipped popover, Reduce Motion,
  two at once, one opened during a slide or in Expansion.
- Popup frames (steps 63, 64, 67): the arrow on other edges or near a corner,
  the appear spring from the tip, light, tooltips, a sheet opened as a popup
  (it gets the menu's shadow), the rim rows against Finder.
- Drag and drop (step 56): between two windows or apps, onto a popup, a
  Desktop switch with two Desktops, no data source, the icon on the direct
  backend, a second `start_drag` with the same click, scale above 1.
- Toolbar place (step 57): the curved ends' outline against Finder, a coloured
  backdrop, the inspector pane over a black and white edge and its saturation.
- Sheets (step 58): a sheet from a menu (the parent may not be told it is
  active until the next click); one not-active frame as it opens; a window
  between a sheet and its parent; a parent returning from full screen or a
  split while Expansion is open or its Desktop hidden (mapped over the sheet);
  two sheets of one parent (only the lower is raised); a sheet over a tiled or
  full-screen parent; GTK and Qt modal dialogs; a sheet of a sheet; a hint
  that changes on a mapped window; a parent on another Desktop; the shadow on
  a brighter ground in dark; a window active without the keyboard in
  BarrierKit.
- Alerts: light, the inspector's fills, the toolbar rim from `ctdesign`, a
  64-point glass.
- Sheet and alert animations (step 77): Reduce Motion on screen.

### Shell and wallpaper

- Menu bar (steps 61, 62, 65, 66, 70): keyboard in an open menu, hover between
  titles, light, headers, badges and the minimized mark, the 180 ms delay and
  slide timing, clicks through the hidden bar's place, a bar menu kept open in
  full screen, the slide between a Desktop and a Space, Chromium, Firefox and
  LibreOffice.
- Menu bar over full screen (step 74): Reduce Transparency off.
- Dark tint borrows dark's Dock and bar values, not measured. The light Dock
  reads #818184 where macOS gives #818181. The Dock's shadow, and whether
  macOS blurs under the plate, are not measured.
- Dock (steps 68, 80, 86): light, more apps than fit the width, the log of a
  failed `Exec`.
- Key repeat (step 71) on a real keyboard.
- Wallpaper (steps 45, 46, 85): a decode error mid-video, a wallpaper client
  that resizes, more than one display.
- Store (steps 41, 42): the light scheme over Expansion.

## macOS measurements

The measured values (shadows, springs, gaps, cascade, Mission Control, Split
View, materials, menu bar and Dock colours) are design tokens in `ctdesign`.
The tables are in BarrierKit's
[measurements](https://github.com/HBlanqueto/barrierkit/blob/main/docs/research/macos-measurements-2026-11-26.md)
and [Mission Control research](https://github.com/HBlanqueto/barrierkit/blob/main/docs/research/macos-mission-control-2026-11-26.md).
Measured on macOS 27.2.1, 2560×1440 at 180 Hz; sizes are points. Not yet in
code:

- Dock: 79 high, 6 above the bottom, reserves 85 (at 960×540: 66 and 72, width
  the screen minus 36 per side); nothing with auto-hide. Magnification 59 to
  128 in about 115 ms, radius 207; auto-hide waits about 250 ms; glass blur
  about 16.
- The Mission Control scale and cascade rule is not found: the best fit matches
  78 of 116 arrangements.
- Desktops: up to 16; an emptied Desktop stays; a window can be assigned to
  all, one or no Desktop
  ([Apple](https://support.apple.com/guide/mac-help/mh14112/mac)).
- Not understood: why the first window after a mode change opens at x 316; no
  scale animation on window open; the menu bar ink and Control Center ignore
  the light scheme.
- Not measured: banners, Notification Center, glass at slider 0, the system
  switches, mouse drag and snap, swipes, light Mission Control, other display
  sizes and several displays.
