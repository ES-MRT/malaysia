# Roadmap

Malaysia is being rebuilt from its foundation. Each step adds one dependency
or one Smithay feature and one visible result. A step is done when it passes
the checks in [Development](docs/development.md#check), is shown working and is pushed to
`the-culling-branch`.

Last update: 2027-01-01.

## Status

Every step through 93 is done except step 55 (menus and popovers as glass);
the steps after it brought the login session, the lock screen, idle, X11
apps, the input protocols and the tools protocol, through which apps offer
tools to AI apps. [Next](#next) lists what comes. Nested,
Malaysia has run on the development laptop's AMD GPU; directly it has run on
an NVIDIA GPU with four displays, one of them rotated.

## Steps

Steps 1 to 8b brought the compositor up directly on hardware and nested; the
steps after them added the effects, Desktops, full screen, Split View,
Expansion, the wallpaper, the menu bar, the Dock, minimizing and the color
picking portal, one dependency or feature at a time. The step numbers below
refer to the table of `git show ea7f217:ROADMAP.md`; `git log` is the history.

## Next

1. The margins between tiled windows, and the look of the outline and the
   handle in light mode.
2. Liquid Glass, in order:
   1. The shadow of a large glass, from the outer rim table; a large glass in
      a window that is not main, once `ctdesign` gives the inactive look its
      own blur.
   2. Step 55: menus and popovers as glass. Sheets and tooltips stay plain
      materials.
   3. Glass containers that merge, about 9 points apart, once BarrierKit
      groups its toolbar.
   4. The toolbar place in light and at scale 2.
3. Settings › Desktop & Dock, Expansion: Group windows by application.
4. `bk` components: the screen capture portal.
5. On the real second monitor: the menu bar on every display, Expansion on
   every display, the Dock and menu bar sliding in, the active display and
   the Dock's frame rate after a move, seen so far only nested.
6. The rest of window management, the shell and the apps.
7. [Preferences](docs/configuration.md#preferences-service): the Settings sidebar flash on an
   icon style or wallpaper change, checked on a real GPU (it does not show
   nested on llvmpipe, before or after).

## Known gaps

### Not built yet

- From the [design decisions](docs/architecture.md#design-decisions): the rest of the
  `auth` component, whose polkit, NetworkManager and BlueZ agents are
  built: the keyring prompter; `oo7` secrets, PipeWire audio (sound goes through
  `pactl`), output management and night light, data control and clipboard
  history, logind's idle hint and the
  `services` proxies to logind, localed and accountsservice.
- [macOS apps](docs/macos-apps.md): Darling itself is not packaged, since
  nixpkgs dropped it in 25.05 and its nightly builds expect `/opt/darling`
  and Ubuntu's libraries. `sync` runs only when called, and reads the apps
  of Darling's own image (`/opt/darling/libexec/darling/Applications`) only
  when that folder is named. Fushi shows an `.app` bundle as a folder. The
  document kinds are read but not written as `MimeType`, and a kind named
  only by `LSItemContentTypes` has no file extension. An `.icns` file
  without PNG pictures gives no icon.

### Session, hardware and output

- Displays are probed again on each udev change of the GPU and when the
  session resumes; a display left unlit (no modes yet, no free CRTC, or a
  failed light) is tried again on each probe, but a changed mode list on a lit
  display is ignored. With the last display unplugged nothing is drawn and the
  display sleep waits; plugging one in counts as activity, so its timers start
  again; not tried on a computer. Only one GPU is driven, so a display wired to
  a second one stays dark. The NVIDIA path is in testing: it runs on an RTX 3060 with four
  displays, but that it stops the driver's leak of a fence per texture is not
  measured; nor is the Intel swapchain without
  compressed (CCS) buffers, nor picking the second GPU when only it has a
  display. The lock screen shows its sign-in on every
  display, not only on the main one as macOS's, until Settings gives them
  another role. A display taken out and put back while locked no longer ends the
  lock screen; what it shows then was not seen, as a locked session refuses
  captures.
- Closed-display mode does not ask for an external keyboard and mouse, as
  Apple's does, and the lid follows libinput only, not logind's `LidClosed`.
  A lid closed while another session is in front is left to logind.
- Several displays: Settings › Displays places the displays and
  picks the main one, and Use as mirrors one display on another. A mirror
  shows its source at the scale that fits it, with the rest of the panel
  blank instead of the picture stretched. Mirroring was checked nested only,
  where the compositor now offers its window and the unseen display to the
  pane at their one mode, 60 Hz and scale 1. Rotation was checked nested, so which way a real
  panel turns is not verified. Night Shift's Sunset to Sunrise uses the city of
  the time zone, not where the computer is. Its tint cannot be seen in screenshots, which skip the display filter;
  it was checked through the filter the compositor chose. The
  brightness slider of the built-in display was not checked on real hardware.
  Color profile gives the colors ColorSync gives for six profiles, compared by
  number; it was not seen on a real display, nor was the profile read from an
  EDID. HDR was not seen on an HDR monitor, nor its signal sent by a real driver:
  its colors were measured by number, in the shaders and nested with a client of
  `wp_color_manager_v1`, and the monitor's EDID, the kernel's metadata and the
  signal turned on, off and refused in tests, against a stand-in for the connector.
  It cuts what is brighter than the display instead of compressing it as KWin
  does, and does not read HDR from DisplayID, as some laptop panels say it. HDR in
  Automatic was seen on the box's virtual display with a simulated connector, whose
  properties only note what they are told: they change once when a video or a game
  with HDR starts and once when it ends, and not when the menu bar comes down. A
  real display may still go black more than once each time, as depth, color space
  and metadata are set one by one. mpv with its own defaults does not turn it on. Fit
  the picture needs a driver with `scaling mode`: the simulated connector got each
  choice, and no real one was seen to change. RGB range and color depth
  need a GPU whose driver has `Broadcast RGB` and `max bpc`: neither the change
  on a real display nor the 10-bit picture was seen. The brightness of a monitor
  over DDC/CI was tried only against a stand-in for the monitor's end of the
  channel: no real monitor, none of the three drivers and not the udev rule. A
  change made with the monitor's own buttons is not seen until it is plugged in
  again or the menu bar restarts.
  Next to
  macOS 27 the pane has no When connected to a TV, + menu
  (AirPlay) or ? buttons, and Advanced… has no Link to Mac or iPad: Linux has
  no counterpart for them here. The time fields of Settings were matched to a
  capture of macOS in dark, so the fill of the one being edited is not compared
  in light, and General's date and time was not seen with a 12-hour clock: the box has no
  date service. The pane was tried
  nested with two displays and with four simulated ones; its drawings of the
  devices and the turn when one is rotated are Malaysia's own, not
  compared with macOS, and a drag, a turn and the menu bar moved to the other
  display were seen nested only. Coming back from another
  VT resets every display at once, since the other session may leave them on
  other CRTCs; that, displays with the same serial and the joined arrangement are
  not yet seen on real displays. A monitor without a serial is told apart by its
  connector, so its scale and refresh rate do not follow it to another port. Every display has its own menu bar, each showing the focused app's
  menus, and all of them share one watch of each status item service; each
  display's bar slides with its own Desktop, and the bar reveals over a
  full-screen window on the display under the pointer. Displays share one list
  of Desktops and each shows its own place in it; with separate Spaces off the
  other displays show the main one's Desktop without its slide. Expansion
  opens on every display at once with each display's own windows, but the
  Spaces bar shows only on the main display, a display on another Desktop than
  the main one keeps its windows unspread, and dragging a window from one
  display to another in Expansion is not tried. Separate Spaces were seen only
  nested, with the unseen second display, not on two real displays; the same goes
  for a window across two displays, on one Desktop or on two. The Dock and the menu bar
  slide in with the full-screen menu bar's spring, not the Dock's own hiding
  time. Split
  View uses the main display only. The Dock moves after the
  full-screen menu bar's reveal delay, not a pace measured on macOS; a
  window minimized from another display flies only
  on the Dock's display. A shell surface that asked for no display moves to
  the main display when its display is unplugged; one that asked for that
  display is closed.
- A mode other than the preferred one, chosen under Show all resolutions,
  is tried only nested so far, where the display has one mode. The
  keep-or-revert alert of Settings › Displays is checked nested for the
  scale; for the mode, the refresh rate and the rotation only what Settings
  stores and restores is checked. The countdown runs in Settings, so a change
  is not reverted if Settings dies before it ends; that it goes back when the
  display is unplugged or its page is left first, and that it puts back the right
  rate or scale after a new resolution, was not seen on a screen. Adaptive sync is on for the whole
  desktop by default, where KWin's is only full screen, which is a choice here;
  neither was seen on a display that varies. Its range comes only from an EDID range-limits descriptor. Rates read with a point (59.94), not
  the locale's comma. `wp_commit_timing` was checked only nested, where there
  are no vblank times, so whether a frame lands on the refresh it asks for is
  not seen on a display.
- A display mode with a zero total or refresh is left out of the display's
  modes, and of two modes with one rate the first listed runs, so a
  progressive mode is chosen before its interlaced twin; neither was tried
  on hardware.
- If the session cannot resume, drawing is retried on every refresh with a
  warning each time.
- Nested works only inside a Wayland host, not X11. The compositor hides the
  host's cursor and draws its own, as on a display.
- Only `malaysia-session` exports `XDG_CURRENT_DESKTOP`. Under `dev.sh` or a
  bare compositor the entries shown only in `X-Malaysia`, such as
  `org.malaysia.Expansion`, appear in no menu; `desktop-file-validate` refuses a
  bare `Malaysia`.
- `malaysia-session` always starts the wallpaper. It takes localed's layout but not its variant or
  options, and the compositor logs to a file, not the journal. The D-Bus
  daemon's activation environment keeps the session's values after it ends;
  only the systemd user manager's are put back. An app the Dock opens can fork
  before it moves into its scope, and that child stays in the Dock's unit.
- The lock screen was matched against a default macOS 26 VM (light mode
  only) in the box at 1920×1200: date, time, field, name, banners, the stack
  and the Now Playing pill measure within 2 pixels. It has no help
  button and no timer pills. Its input source, battery and Wi‑Fi items open no
  menu, so a network cannot be joined there; what macOS's open while locked was
  not seen, nor a Mac with a battery. The clock is glass in the shape of its digits: its
  lens, blur, color and edges, and the tint of the date, were measured on a
  macOS 27 virtual machine over two wallpapers, and it grows with the height of
  the display. Its digits are Malaysia's own drawings in six typefaces, which cover
  on average 81 to 96 % of macOS 27's depending on the typeface and the weight.
  Serif keeps the date in the desktop's font, where macOS changes it too. Over a
  light wallpaper the clock stays white and is hard to read, as on macOS 27,
  which was seen there in its screen saver and not on its locked screen.
  All of it was seen only in the box at scale 1, not on a real
  GPU. The Now Playing panel is
  the menu bar's light one, not macOS's darker lock panel.
  Dark mode and the expanded stack were not compared. Every PAM prompt is answered with the password, so a
  second factor is not asked. Nested, logind is not watched. Locking before
  sleep waits at most 4 seconds; it is checked only by the inhibitor, and
  closing a laptop's lid has not been tried. The lock's 750 ms fade is the middle
  of the 0.5 to 1 second noted by eye on a macOS 26 virtual machine, not on
  macOS 27, and the 30 seconds that turn a locked display off come from there
  too. In the box the clock, the picture and the field fade in together while
  the desktop fades out; the 30 seconds need DRM and were not seen. The older lock and unlock fades were
  seen only nested, the unlock with a test lock client, not on DRM. The blinking
  cursor of its field redraws the display about 5 times a second, but only for
  30 seconds after the last key: in the box (debug build, llvmpipe) 300 frames a
  minute on one display and 440 to 480 on two became 1 to 13 once it rests, the
  change of the minute among them. The processor was not measured again.
  Behind the lock the music's buttons take a click or a screen reader's press,
  never a key; no screen reader was run on them, only the press it sends.
- The customized lock screen, its editor and the full player were used only in
  the box, nested, with one display seen beside another of 1920×1080, tall, very
  wide, turned, mirrored or taken out and put back, at scales 1, 1.25, 1.5 and 2,
  over Fluid Ink, the Solar System, a black hole, snow and rain: not on a real
  GPU, not with three displays, nor by touch. There a change of the lock's own
  moving wallpaper takes seconds. The lock's own wallpaper takes what each
  display has, not what each Desktop has. An editor that stops answering stays in
  front of Force Quit until its process ends. The waveform and the volume were
  seen with a test player, without sound. The fit of the editor's menu was seen
  with the clock at the top or on a side; a tall clock in the middle of a short
  screen, where no band has the menu's least height, was not tried.
  Not seen on a screen: the preview in Settings with the date hidden and
  something beside it, its Sleep, Restart and Shut Down labels, and Weight greyed
  in the editor for an own font with one weight.
- The idle lock counts from the display turning off, so with the display at Never
  the screen does not lock by itself. `idle-timeout-seconds`, which a file written
  by hand can use in its place, has one time for the battery and the power
  adapter. No screen saver or dimming comes first. An idle
  inhibitor still counts when other windows cover its own whole. Display sleep turns off the
  KMS output and is checked only on the virtual GPU of the session check, not
  on a real panel.
- `xwayland-satellite` starts on the first X11 client, as niri starts it,
  and after it ends the next client starts it again unless it lived less
  than 5 seconds; this is checked nested through the window list with a
  GTK 4 dialog on X11, not in the login session. `org.freedesktop.ScreenSaver`
  serves only `Inhibit` and `UnInhibit`, not `GetActive` or `ActiveChanged`;
  it is checked nested against the idle lock and the gtk Inhibit portal, not
  against display sleep on DRM. X11 apps are checked only nested and with
  `xdpyinfo` in the session check.
- `nix/xwayland-satellite-window-geometry.patch` reads `_GTK_FRAME_EXTENTS`
  (OnlyOffice's transparent margin) and announces it, so that GTK 3 apps such
  as Firefox draw no solid border, opens a window that starts maximized as
  a window, keeps the compositor's size while a window is maximized or in full
  screen, rounds sizes at fractional scales
  ([issue 479](https://github.com/Supreeeme/xwayland-satellite/issues/479))
  and gives a modal dialog without decorations its own window. It is checked
  nested with OnlyOffice, Firefox 162 and WPS Office 11.1 under qemu, not on a
  real panel, and it is not proposed upstream. WPS maximized, restored and
  tiled was seen with an earlier version of it. At 100 %, a Firefox profile that was maximized
  goes back to a smaller window at once, for a cause not found. At 125 %, OnlyOffice opens at twice the size and in full
  screen when it is the first X11 app, with the patch and without it. WPS draws itself at twice the size
  at 125 %, and does not tile where half the screen is narrower than the
  minimum it asks for. LibreOffice on X11 opens in full screen, with the patch
  and without it; on Wayland, its default, it opens in a window.
- Settings › Displays › Resolution's thumbnails draw a window that grows
  with the scale, not macOS's pictures of the desktop. The monitors at the top of
  Displays and Wallpaper show a still of each wallpaper, so an animated one does
  not move there, and an effect over it is not drawn. A display that reports a wrong size gets a wrong scale; one that
  reports none gets 1.
- At 1.25 and 1.75 a subsurface decoration such as foot's title bar sits one
  pixel low and loses a row (Smithay's rounding).
- A client without `wp_fractional_scale_v1` (GTK 3) draws at the next whole
  scale and is scaled down, a little soft; it reads the display's logical
  size from `xdg_output`, since `wl_output` reports that whole scale. `wl_shm`
  clients fill up to four times the pixels on the CPU above scale 1.
- `foot` snaps to its cells at its first configure after a fractional scale and
  loses a few pixels of height the first time its state changes.
- The desktop font, Adwaita Sans, is asked for by name; with no font there is
  no text. Outside the NixOS module nothing makes it the apps' default. The
  machine check does not install it, because its OCR then misses the text
  editor, so its names use DejaVu Sans.
- The NixOS module installs Fushi, the Malaysia icon theme, UPower and usbmuxd.
  Of usbmuxd only its socket is checked: no iPhone was plugged into a machine
  that runs the module. It links Fushi as `bin/fushi` in Malaysia's package, so
  each new Fushi builds Malaysia's own crates again. The session check runs with
  them on aarch64;
  on x86_64 only Fushi's and the icon theme's packages were evaluated.
- The render time is read from the render fence when the driver exports one;
  otherwise the fence is waited on and the time includes the CPU work.
  A frame starts early enough for the longest of the last 60 to 120 renders,
  since the GPU changes its clock and the same frame takes 1 or 7 ms; that it
  misses fewer refreshes is simulated, not yet seen on a real display.
  Nested, the host's frame callback is the clock: a frame starts as late as on
  a display, less a third of a refresh left for the host to compose. The rate
  is the host monitor's; when only the rate changes, it is read again at the
  next focus. The frame is composed in a texture and copied to the window: when
  a side pass took the window's surface away, the NVIDIA driver showed an old
  or partial frame. Measured on niri and sway; not seen on mutter or KWin.
- A full-screen window with one opaque buffer and nothing over it goes to the
  display without being composed, as in niri; not yet seen on a real display,
  nor an app that changes its buffers to the formats the display takes.
- Shading shadows and frame lines only around the window saves 16 to 42 % of
  GPU time per frame nested at the GPU's lowest clock; a real display has not
  been measured.

### Input and cursor

- Clients are not told which display the cursor is on, so some toolkits draw
  a soft cursor above scale 1. foot and GTK are right.
- The compositor draws its own pointers, in `crates/design/src/pointers.rs`,
  and reads no cursor theme. An app that brings its own picture, as X11 apps
  do, keeps it: its size changes, its colors do not.
- The pointer starts at the top left corner.
- Shake to locate and Pointer size grow the drawn pointer, nested too; a
  shake by absolute motion (a tablet or a nested pointer) counts as well. Its
  thresholds are not measured on macOS.
- Letters in key bindings are matched by keysym, so a non-Latin layout has no
  F, C, R, M or Q; digits are matched by key position.
- Ctrl+Left, Ctrl+Right, Ctrl+Up, Ctrl+Down and Ctrl+Alt+F are taken from
  apps (Ctrl+Alt+F is Emacs's forward-sexp), and Escape while Expansion is
  open. Super stands in for fn, so Ctrl+Super+F is Fill, where macOS's
  Control+Command+F is full screen.
- Pinches, holds and the swipes left to apps were not tried on a touchpad,
  and the nested session gets no gestures.
- Pointer constraints and relative pointer are only listed by `wayland-info`;
  no game or remote desktop has tried them. A confined pointer stops on each
  axis that would leave the region or the surface, so it slides along a
  straight edge but halts at a slanted one. The rule that only the window with
  the keyboard holds the pointer is not seen on screen.
- Text input and the input method are not tried with a real input method
  such as fcitx5, nor the keys such a method gives back through its virtual
  keyboard. A virtual keyboard is checked with `wtype` nested, into
  foot and the lock screen. The compositor composes dead keys and Compose
  sequences in fields that speak text-input-v3, see
  [Keyboard](docs/settings/keyboard.md#accents-and-compose-sequences): seen
  nested in the box with a Spanish layout in GTK 4, GTK 3, Qt 6, Firefox, foot,
  Settings, password fields and the lock screen, one accent each. A small
  stand-in input method kept the keys while connected, and the accents came
  back when it left. Not tried in Electron.
- A virtual pointer is checked with `wlrctl` nested, into `wev`: motion,
  a left click and a scroll. No remote desktop has used it yet.
- Explicit sync (`wp_linux_drm_syncobj_manager_v1`) is served only where the
  driver has syncobj eventfds; no client has used it yet.
- Sandboxed clients of the security context are checked with a small client
  nested; Flatpak itself has not run.
- Swipes follow gnome-shell's rule (300 to open Expansion, 400 per entry, one
  entry at most), since macOS's is not measured. Only three fingers count.
- With a Qt app Smithay logs `surface missing from known popups` when a menu
  closes; the menus work.

### Windows

- A titled window fades and shrinks to 98 % on close; a panel and a
  full-screen window disappear at once. A window grows from 98 % as it opens,
  as in the first macOS pass; the second one did not see it. This
  was seen nested, not directly on a display. An alert with no parent window opens
  with macOS's growth, for the desktop's own alerts only; it and the 180 ms of
  the Scale effect were seen in the box in single frames, not timed.
- Every window is cut to its window geometry, so a client's own shadow (GTK)
  is not shown. A rotated or flipped buffer is drawn square.
- Directly on NVIDIA, the display with Vesktop froze once; it has not happened
  again and its cause is not known. Vesktop's window is still hard to move
  there; nested it moves by its own title bar.
- A window narrower or shorter than 3.5 times its corner gets Figma's shorter
  tails; macOS is not measured there.
- Placement cascades per app on each Desktop, as macOS; an app's first window
  is centred. Where the cascade restarts and where macOS opens the first
  document window are not measured. A window keeps its place when remapped or
  resized.
- A dialog is centred on its parent only when the parent is on the same
  Desktop and placed; otherwise it joins the cascade.
- A window its app makes larger than the work area is cut to it again. GTK 3's
  file dialog asks for its own size at every change of focus, so it is drawn at
  that size for about 20 ms. Seen with Mousepad on one display; not with a GTK 4
  or Qt dialog that grows, nor on a second display.
- Every new window opens on the current Desktop and takes the focus, even a
  window of an app on a hidden Desktop (full screen is below). Its bounds are
  the work area of the display it opens on, not sent again when the display
  changes, and GTK 3 does
  not read them.
- Move and resize start from the bar and edges the compositor draws, or with
  Ctrl+Super from inside the window: no touch or tablet drag, or drag to the
  next Desktop. A window
  can be dragged until only the held point is on screen.
- Tiling by drag: the outline's line, corner and color and the handle come from
  two pictures of macOS 27 in dark mode, at one pixel per point. Not measured:
  their light mode, their fades (ours take the tile's spring), how near a
  corner gives a quarter (100 points) and how near an edge is with Option held
  (a quarter of the display). A second tile does not take the size the first
  one left, a fast throw toward an edge does not tile, and Alt pressed with the
  pointer still counts from its next move. A half beside two quarters moves
  with both; whether macOS does so is not known.
- After a drag, the pointer focus and position are one motion behind until the
  next motion. A move started before a resize's last commit can leave the
  window displaced.
- A tile and Zoom scale the window's picture between the two frames until the
  client answers. Fill and Zoom send `maximized`; the other tiles send only a
  size, no `tiled` state. Once a window has answered a size it was asked for,
  each later configure carries the size it has, never 0x0, because GTK 3 goes
  back to its saved size at 0x0; a change of decoration mode can still send
  0x0. Seen on screen for a GTK 3 window in a tile, not for the other cases.
  No tile follows a display size change.
  `WINDOW_TILE_MARGIN` is 0 because macOS's margin is not measured.
- Tiling quirks: an answer that arrives after a new move still lands the tile;
  a tile asked before a Return to Previous Size is answered saves the tiled
  frame; a window dragged away or resized by hand has no Previous Size left; a
  terminal leaves a gap of up to its cell size; a window whose minimum size is
  above a quarter ignores a quarter tile.
- Ours restores position and size and refuses a tile outside the client's
  minimum and maximum; what macOS does in both cases is not measured.
- The line under a server-side bar is the bar's last row, where macOS draws it
  in the content's first row.
- An app's request to maximize counts as its green button, so a Maximize item
  in the app's own menu enters full screen too. One sent before the window
  shows is ignored, and the window opens at its normal size. Text Editor
  hides its traffic lights in full screen, so it leaves with Ctrl+Alt+F and
  not with the green button.
- Browsers are known by a list of `app_id`s; only Firefox was looked at. On
  macOS its page stays still while the tabs move down over it; here the whole
  window moves. The Mac's Firefox was read in its code, not captured.
  A GTK window can't be resized from its edges while maximized, as in GNOME;
  dragging it away gives its size back under the pointer.
- While a window enters or leaves full screen the wallpaper stays still behind
  it. macOS shows black there until the window covers the screen.
- The red button keeps an app running only where Malaysia sees the press: on
  its own title bars and in libadwaita. GTK 3, plain GTK 4, Firefox and other
  apps that draw their own button still close, and so does Ctrl+W.
- An app that states no decoration mode and still draws its own title bar
  gets Malaysia's bar above it; only GTK apps are told apart, by `gtk_shell1`.
- With a dialog open the red light turns grey on Malaysia's title bars and in
  libadwaita. GTK 3, plain GTK 4 and Firefox bars, and a libadwaita header bar
  outside an `AdwWindow`, keep it red. The lights of GTK and Firefox were not
  looked at on a display with a scale above 1.
- The lights of Malaysia's title bar carry BarrierKit's round glow in dark, its
  plus-darker glyphs and, below 2x, its enlarged pressed light: seen in the box
  at 1x beside Settings, in light and dark, at rest, hovered and pressed. At
  rest in dark no pixel of their core is more than 4 levels from the kit's,
  and the minimize light hovered or pressed none more than 2; the × of close is
  smoothed otherwise than Skia's and is up to 15 away.
  Not seen: a display at 2x or between 1x and 2x, a real GPU, the `accent` and
  `wallpaper` styles and Increase Contrast. How far they are from macOS is the
  kit's own distance, in BarrierKit's `docs/research/macos-control-metrics.md`.
  The lights `malaysia-prefsd` gives GTK 4, GTK 3 and Firefox have the glow
  and the glyph's color too: seen in the box at 1x in gtk4-demo,
  gtk3-icon-browser and Firefox 162 with the CSS written by hand into their
  settings, not served by the portal, in light and dark. At rest no pixel of
  their core is more than 6 levels from the kit's. The edge of their × is up
  to 53 away, since CSS cannot blend it with plus darker; a pressed light
  grows in GTK 4 and Firefox with a sharp edge, and not at all in GTK 3.
- A kept app comes back with the same window, where a macOS app may open a new
  one, so nothing asks to save on closing. Log Out does not ask either.
- A hidden app that starts playing after it was hidden keeps its low share of
  the processor until a window opens, closes or hides. An app started without
  systemd, or an X11 app, never naps.
- That Ctrl+arrow carries a held window comes from macOS users, not Apple or a
  measurement. No «Assign To». A window on another Desktop is not activated.

### Automatic tiling

- [What it does not do](docs/tiling/how-it-is-built.md#what-it-does-not-do) is in
  its page.
- The dimming of the other windows changes with no fade.
- In Tabs, only the floating groups move by the free part of their bar.
- A thumbnail of Expansion shows a group with its tab bar, while the large
  picture shows its windows apart.
- The gallery of Control Center counts the Dock at its usual distance from the
  edge: with the frame on and the Dock independent, it is 8 points short.

### Stage Manager

- [What it does not do](docs/stage-manager.md#what-it-does-not-do) is in its page.
- The angle, the sizes and the places of the strip are ours: Apple publishes none,
  and the strip of a Mac was not measured. The time of a change (0.62 s) is one
  reading of a Mac's log, and that it does not bounce comes from the animation of
  its welcome window.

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
- The gap color `DESKTOP_GAP_COLOR` was observed, not sampled.

### Full screen and Split View

- Ctrl+Alt+F acts on the front window of the current entry, does nothing in
  Expansion or on a layout without a Latin f. A browser hides its toolbar too,
  as Wayland has one full-screen state.
- The transition scales the client's new buffer, with no snapshot of the old
  one, no cross-fade and no old title bar. All edges follow one spring, and
  the corners, edge lines and shadow fade with it, square on the frame the
  window fills the display and back; macOS's left and top edges lead, and its
  slide back is near a 380 ms bezier. Leaving starts from the whole display.
  Only the current entry animates, and Ctrl+arrow during the slide back
  removes the black place at once.
- A window of the same app opened over a full-screen Space stays there; another
  app's goes to Desktop 1. All return to the full-screen window's Desktop of
  origin when it leaves; macOS sends them to Desktop 1 when another Desktop is
  current. After a reorder, when that Desktop is not right before its Space,
  the row jumps with no slide.
- The row holds 16 entries; with 16, full screen is answered without the
  state. Expansion draws the shared wallpaper behind a full-screen window, not
  black, and has no button to leave full screen; a full-screen Space is named by its app's
  desktop entry, or by its `app_id` when it has none.
- An app that draws its own bar without `set_overlay` is not moved down when
  the menu bar comes down.
- Split View: each window is told it is tiled on all four edges; a client that
  keeps another width (foot) moves the gap off 12. While one window has not
  answered the other waits, and the key again sends both back. A tile under 87,
  or a window that does not fit, makes the key do nothing. A window whose
  minimum width passes half the display gets a wider tile. The divider does not
  snap and keeps its width in pixels. A double-click on another Split View's
  divider at the same place counts. macOS's green-button menu for Split View
  is not built.
- A window dropped into a Split View is fitted to its width, where macOS
  stretches it, and keeps its own width as tile (one macOS run). One that never
  answers stays in the placeholder until the next click, drag or close, and
  leaves the full-screen one at half width.
- Only the first window of a Split View Space is told about the menu bar.

### Expansion

- Missing: hot corner, four-finger and pinch gestures, Spaces ordered by
  recent use, Option to show every close button, several displays, and
  shadows, corners and frame lines of the windows in thumbnails.
- The Space and hover rings are #3a9afc in dark, as macOS 27's with the
  blue accent; light and the other accents keep the accent ring until they
  are measured, and the Space ring's corner (about 4 on macOS) stays square.
- Show Desktop leaves `EXPANSION_REVEAL_EDGE` of each window in view. That
  token is 0: macOS 27 leaves 13 points at the bottom, over the frame, and the
  other sides are not measured. Neither is the motion, nor how the frame
  appears: here it fades with the windows.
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
  window is drawn above it. When more Spaces than fit, the thumbnails shrink
  until the row clears "+"; macOS's sizes for a long row are not measured. Every
  client draws at full rate while thumbnails show. With no wallpaper the strip
  and an empty thumbnail are 8 levels apart. The strip does not grow when the
  pointer is already at the top as Expansion opens, until it moves.
- Names are "Desktop" and a number at 14 and 12 points fitted to macOS's ink
  width. Cell names go when the strip grows and thumbnails appear at their
  final place; the hand-over is not measured.
- The hovered title shows only while nothing moves, with no fade, in a flat
  gray 244 at .365 capsule where macOS draws a light material. Only one capsule
  shows per frame, so sliding between two empty Desktops shows one.
- The hover ring shows at rest width while other windows move, where macOS
  shows none or a scaled one; it is drawn under the shadows of windows above
  and of the strip, and through the strip while opening. Nested, it stays when
  the pointer leaves the host window. The close button's cross is not
  measured.
- Adding a Desktop: the "+" preview within 80 of the right edge, its reach and
  motion are guesses; only the last Desktop's removal was measured. A Space
  removed while a new Desktop docks or peeks makes the row jump a frame. A
  click on another thumbnail slides the row as Expansion closes; macOS closes
  into it (low confidence). Reordered thumbnails snap with no motion.
- A window held over the bar between or past the thumbnails opens a slot
  there, and dropped there it goes full screen in a new Space. Not measured on
  macOS: the slot's motion, and whether Mission Control follows the new Space.
  Moving to another gap closes the first slot at once.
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
  from a popup with no grab is refused. An unmapped grabbing popup keeps its
  grab.
- A window that opens or comes forward while a menu of the bar or the Dock
  still holds the keyboard (a BarrierKit menu stays 205 ms after a choice)
  gets the keys when the menu goes. Seen on screen for About This Computer,
  first open and chosen again, and for Minimize in the bar's Window menu; not
  for the Dock's menu, Hide, Close or the app switcher. A choice that leaves
  no window (the last one hidden, minimized or closed) is not covered, and
  neither is a window that opens while an app's own menu is open.
- A popover grows (312 ms, bounce 0.19) from its anchor with a flat fill until
  full size, and nothing is drawn when it goes. It does not carry child popups,
  does not grow again when remapped, and grows after showing whole if the
  material is asked late. Popovers close in one frame, as Finder. A
  BarrierKit menu's fade-out (200 ms) and choice blink (205 ms) were seen in
  the box at 1x in dark, and in light with Reduce Transparency, on coarse
  frames.
- A menu its app destroys fades out (250 ms, eased) from a picture taken when
  its `xdg_popup` goes, at the parent's current place; one its app had faded
  to nothing is not pictured. The picture holds its content; its material
  and glass stay live under it. It goes the frame another popup of its parent
  shows, as macOS swaps menus when the pointer crosses the menu bar. Seen
  nested with a GTK 4 menu (Nautilus), a BarrierKit app menu and the menu
  bar's menus at 60 frames a second; not seen: Qt, foot, a popup unmapped
  before it is destroyed (it just vanishes), Reduce Motion, scale above 1.
- A drag from inside a menu is refused by Smithay (the grab has another
  serial).
- The glass luma sent to a menu is the average of its blurred backdrop
  passed through the material's saturation, veil, cap and floor, not the
  pixels the shader draws: its rim and edges are left out. Under Reduce
  Transparency it is the luma of the opaque fill of the surface's first
  region, so a popup whose regions differ in style takes the first one's ink;
  seen in the box at 1x with Control Center's grid, card and edit space, in
  light over a dark wallpaper and in dark with the wallpaper tint. While the
  shell and the compositor reload an appearance change one after the other
  (up to 84 ms apart in the box), the luma follows what the compositor draws
  in between, and the ink can flip twice. Seen
  nested with a BarrierKit app menu in dark (light ink over a dark window,
  dark ink over a white wallpaper); not seen on DRM, at scale above 1, or with
  the backdrop changing under an open menu.

### Sheets and panels

- A window that draws its own title bar, as GTK's, cannot be dragged by it under
  the portal's Open or Save panel: it takes no clicks. Dragging the panel moves
  both. A click on the parent raises the
  sheet and gives it the keyboard. Tiling and full-screen keys act on the
  sheet. Expansion shows it on its window, at the window's scale, but still
  as a window of its own: it has its own ring and title, and a drag of the
  window leaves it behind; not seen on screen. A GTK or Qt modal dialog with a
  parent gets the sheet's shadow.
- A sheet's tint was seen on Settings' picture sheet only, not on another app's.
- A panel that takes the keyboard is drawn active while its app's main window
  keeps its active lights, as AppKit's key and main windows; the color panel
  becomes key when shown. Not checked on screen with Fushi's panels.
- An alert's glass was measured against macOS only in front, with the Liquid
  Glass slider at the tinted end. Not in front, or with Reduce Transparency, it
  is a flat fill; macOS's look there is not measured. Not seen on a real GPU or
  at scale 2.
- An alert's edge was measured against macOS's Setup Assistant in light; in
  dark it keeps a window's lines, not measured beside macOS.
- The alert's settle curve is not measured. Fushi dims a sheet's parent
  itself; the compositor dims only under a sheet of another process.

### Effects

- Reduce Motion lands every spring at once, as gnome-shell does; macOS fades
  instead, which is not built.
- Materials: sidebar, menu, popover, tooltip, sheet and HUD read `ctdesign`'s
  measured rows; the other eight draw the sidebar's. A real macOS 27 menu or
  popover is glass (step 55). A sheet is its veil, opaque in light and 90 % in
  dark. Not drawn: `ext-background-effect-v1` and macOS's 5 % color layer.
- A surface holds one effect, so a visual and a glass effect replace each
  other; an effect with no material or style draws nothing. The blending mode
  is ignored. A region with its own radius is not cut to the window corner.
- Wallpaper tint: its amount is BarrierKit's `WALLPAPER_TINTING`; no capture
  of a Mac window over a colored wallpaper has measured macOS's. With two
  displays the tint was seen only nested, with a second display that is not
  shown: a window dragged across takes the other wallpaper's color, in dark and
  light, at scale 1 and 1.25. Not seen on two real monitors, nor with displays
  of different scale.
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
- Every glass under Reduce Transparency is one constant color (regular 255/51,
  clear 64/21), on purpose: macOS's reduced glass still follows the backdrop.
- Glass: a glass with no corner radius, and a large glass in a window that is
  not main, are built from `TOOLGROUP_BG` and the regular `MATERIAL` tier with
  no saturation. No glass has a shadow, not even an island sidebar's; there
  are no containers. The fade between main and not main is a crossfade over
  the solid (or a blend of the two glass looks for small glass); its 250 ms
  and curve are not measured against macOS; a large glass with a corner radius
  fading was not seen, as no app draws one. Small glass
  does not blur the last point inside the edge, as the reference does. While a
  popover grows or Expansion is open, glass is a flat veil, except an alert's.
  A 64-point glass takes the full tone delta with no blur.
- A glass that fills its popup or shell surface, as the panels of the menu
  bar's capsules, draws no outer rim, where macOS draws one outside the view,
  and rounds with a plain arc: a surface that drew a continuous corner over it
  would show the glass at the ends of the arc. Under a dark veil over light
  glass the pixels along the arc are about 10 levels lighter than one
  antialiased edge would be, as the glass and the veil are blended one after
  the other.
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
- An automatic scheme changes within a minute of its hour: `malaysia-wallpaper`
  checks the clock each minute and rewrites `wallpaper.state` on a flip, so it
  needs `malaysia-wallpaper` running. A `.domain` file that is not valid TOML
  reads as all defaults until the next valid save. The fork tints a libadwaita window with the wallpaper
  behind it only when the window has an `AdwToolbarView`, the only windows
  its focus mode follows; others get the wallpaper's dominant color.
  `org.freedesktop.appearance` is served only while
  `malaysia-wallpaper` runs; otherwise apps get gtk's values. KDE apps' own
  `KColorScheme` colors are not tinted (no `kdeglobals`). Malaysia's Qt
  theme was checked inside Malaysia in the box, with no qt6ct, on featherpad
  (Qt 6) and qdbusviewer (Qt 5) beside gnome-calculator keeping Adwaita's
  icons: scheme, accent, wallpaper tint, Breeze icons and text size follow
  live. A Qt window takes the tint of the wallpaper behind it through the
  compositor's `WindowTint1.Behind` signal: FeatherPad's toolbar was
  49,43,41 on the left half of the Golden Gate and 46,43,44 on the right
  (before, 50,41,34 on both); one palette per app, the window moved last,
  with no fade, and not checked with Qt 5 or an Xwayland Qt app, whose pid
  is Xwayland's. Unlike libadwaita, Qt's window and toolbar take the wallpaper tint
  more strongly than the fork's header bar, Fusion keeps its own shapes and
  metrics, and Qt draws `Adwaita Sans` with fontconfig's fallback where it is
  not installed. A widget that copied the palette when it was made may keep
  the old accent (FeatherPad's open tabs did under qt6ct; not checked
  again), and Qt Quick apps were not checked. Settings' freedesktop Options
  leave out main's text size rows and a GTK icon theme apart from Qt's (GTK
  keeps Adwaita unless the pack is unified); the pane was checked inside
  Malaysia in the box (own themes with its alert, unified pack, Go Back), not
  set beside main's, which was not built, and its Import buttons were not
  pressed.
- `button_layout` moves the compositor's title-bar buttons and GTK 4 and
  libadwaita's own while they run (checked in the box with gnome-calculator
  and featherpad). BarrierKit apps and the shell keep theirs leading, as
  macOS does; Settings has no control for it yet, only `appearance.domain`.
- GTK 4 and libadwaita apps draw macOS traffic lights through the fork's
  `gtk4-css` (checked in the box with gnome-calculator: on the left, trailing,
  backdrop, dark, hover and pressed, moving live). Sway offers no minimize and
  the calculator is not resizable, so its minimize and zoom showed only
  disabled; their glyphs were checked rendered outside GTK. GTK 3 apps and
  Firefox get the same lights (checked inside Malaysia in the box with
  gtk3-demo, gtk3-icon-browser and Firefox 160: hover, pressed, backdrop, dark,
  the accent style and `button_layout`). GTK 3 follows every change live, but
  shows a glyph only on the button under the pointer, since its containers
  have no hover state. Firefox gets them only with `firefox-traffic-lights`
  (off by default; turning it off gave back `userChrome.css` and `user.js`
  byte for byte in the box) and reads its stylesheet only at start: the scheme
  and `button_layout` change live, the style and colors of the lights at its
  next start. Its margin fits Firefox's normal density, not the compact one.
  Neither scales a pressed light or fades the glyphs in as the
  compositor does. Apps on stock libadwaita and plain GTK 4 apps get no lights.
- Settings › Appearance has no picture above the Liquid Glass slider, which
  would need the compositor's glass over an image inside the window. Sidebar
  icon size scales the rows by AppKit's 11, 13 and 15 pt text, not measured on
  macOS. The scheme cards are measured on one capture of macOS in the light
  appearance; their desktop's mark is white, as there, and a pale wallpaper
  hides it. The two colors of Text highlight color's Automatic were read from a
  capture of macOS, and how macOS names a color chosen in the panel is not
  known; here it is Custom. The + that chooses any accent color is Malaysia's
  own. Icon & widget style shows Malaysia's own weather icon, not Apple's; Dark
  draws dark icons in both schemes, and choosing a style resets its tone. Sidebar
  tiles keep a plate in every style; the lift that keeps Clear and Tinted visible in
  dark mode was judged by eye in the box, not measured against macOS. Under
  Reduce Transparency, Light stays neutral as it does with glass, since the
  wallpaper tint covers Light only with `wallpaper_tinting_in_light`.
- Liquid Glass's slider moves app glass along macOS's clear, middle and
  tinted knots, blur included, and the Dock and Control Center's clear glass
  along the clear knots; menus, popovers, HUDs and tooltips move their veil
  toward the opaque one by the regular glass's fill and widen their blur as
  the regular glass does. Measured on macOS 27 (2026-12-21, at 0, 0.5 and 1):
  the blur of the Dock, Control Center's modules and the menus grows and their
  fill turns toward the appearance's tone, while the menu bar, sidebars, the
  window header, desktop widgets and text do not change; how much the menu's
  blur grows is taken from the regular glass, not fitted to those captures.
  Control Center's modules, pills and cards take a tone of their own, only in
  popups of the desktop's own surfaces: within 1 level of macOS 27.2.1 over five
  grays, and within 4 of the Mac's modules and cards on 27 and 27.3 (6 with the
  slider tinted, on the virtual machine); the pills are about 6 darker than the
  Mac's. The panel behind them does not dim the wallpaper
  by 10 % as the Mac's does. In the box a module over white reads 187, as computed.
  Control Center's gallery while editing is regular glass under clear
  modules, as on macOS 27 (2026-12-22, Light and Dark at 0.5): the mean of its
  content is within 9 levels of the Mac's in both, over a wallpaper that is
  not placed exactly as the VM's.

### Layer shell, wallpaper and private globals

- Layer clients, `malaysia-expansion` and the shell's private requests are
  told apart by `/proc/<pid>/exe`. As in KWin, this stops other programs, not
  same-user code that forks first, and a reused pid passes. Layer shell is
  hidden from sandboxed clients; the private globals are still listed to
  every client.
- A display or Desktop with its own wallpaper runs one more
  `malaysia-wallpaper` process, its own GPU context included. The miniature in
  Displays and the Appearance cards, the menu bar ink, `wallpaper.state` and the
  lock screen follow the wallpaper of the main display, on every display and
  Desktop. Desktop numbers follow the order of the Spaces, so moving a
  Space carries its number's wallpaper to another. There is no wallpaper
  store; the picture is not kept after the session. A layer surface is not told the output's integer scale on
  its own. With the strip grown, the wallpaper in the row and in a thumbnail
  share one element id and are damaged whole each frame.
- Fluid Ink and the Solar System have the tabs of an animated wallpaper (Colors,
  Motion, Displays, and Events in the second), and so has the black hole, with its
  own things in a fourth. Snow, rain and the sun still have one list, and an
  added shader shows its options as its file orders them.
  With other ink colors on each display, all the menu bars follow those of the
  main one.
- Fluid Ink and the Solar System over several displays were seen on virtual
  displays only: their speed on a real GPU, the pointer in the ink, and Drops
  ink, Clear and See Now pressed in the sheet are not checked. Through
  the wide lens of the Solar System, stars far from the middle look larger.
- Layer surfaces: a material or scroll edge on a Top or Overlay surface's
  subsurface is not drawn (BarrierKit opens chrome subsurfaces only in
  windows), and the Dock has no glass plates under its icons. A Bottom
  surface's materials were seen only with a test BarrierKit desktop, not with
  Fushi's.
- Settings' Edit menu ends at Select All: macOS adds Writing Tools, AutoFill,
  Start Dictation… and Emoji & Symbols, which are not in it.
- Settings › Wallpaper's Screen Saver… opens Energy, since Malaysia has no
  screen saver, and Clock Appearance… shows no picture of the lock screen, where
  macOS does; its glass is darker than macOS's in dark mode, as in every popover.
  A display with a wallpaper of its own keeps it when Show on
  all Spaces is turned on again; only the ones of the Desktops are forgotten. A
  tile cannot be dragged onto a display with the keyboard, and Tab shows no ring on
  a display there or in Displays. Add Photo… was not tried
  in the box; the photos row was checked
  by writing `photos` by hand. Colors are named by their
  hex value, not by name. Shuffle counts from when the daemon starts, so a
  restart changes the wallpaper even with Every Hour or Every Day, and it
  shuffles only your photos, the colors and the added folders, not the
  system wallpapers. A folder's pile follows its files only when Settings reloads
  or `wallpaper.domain` changes. Custom framing uses a 16:10
  frame, and it reads the 320 px miniature, so a large zoom looks coarse there
  but not on the display.
- Shaders over the wallpaper were seen only nested: the cost on a real GPU of
  a shader file was not measured, nor two displays, scale 2 or a
  Desktop with its own shader. Nested, each height of snow the wallpaper sends
  makes the compositor draw once more, so with `with-windows` it still draws
  60 frames a second under the wallpaper's 30; not checked directly on DRM. Under a full-screen or covering window they
  drop to one frame a second with the wallpaper. The snow on
  a window falls when it closes or is moved fast, not when it is resized.
- Save to Desktop was seen on virtual displays, one turned and one with a
  wallpaper of its own, with Fluid Ink. An HDR display, whose surface is not 8
  bits, saves nothing and says so in the log. The Solar System, a `.frag` and a
  real GPU are not checked.
- With an empty cache `malaysia-wallpaper` makes every thumbnail before it shows
  the wallpaper: over a minute without a GPU, so Hello starts over a plain
  background there. How long a real GPU takes is not measured.
- A change of the settings that keeps the swap chain was measured nested, on two
  virtual displays without a GPU: a redraw of Fluid Ink went from 34 to 20
  milliseconds a display. A real GPU is not measured. A frame that fails was
  provoked by hand there; a surface lost on a real GPU is not checked.
- Choosing another effect no longer stops the wallpaper: nested, on two displays
  with an RTX 3060 and a debug build, the longest wait between two frames went
  from 420 to 86 milliseconds with the black hole and from 1.2 seconds to under
  75 milliseconds with the Solar System. Real displays are not measured.
- The entrances and exits of the effects were seen on one nested display. The
  cost of two effects at once on a real GPU, and several displays, are not
  checked. An effect that is on at login appears without an entrance.
  While Desktops slide, the one leaving shows a still of its wallpaper, so
  its flakes stop for that moment and, without `with-windows`, the Dock's
  snow slides with it. A window across two displays wears the snow and the
  rain of both, seen nested only. Windows' and Dock's snow back after an unlock was not seen
  on screen. The snow's automatic detail was not seen on a real GPU nor on a
  battery, and what each level saves was not measured; it notices only late
  frames, not a fan or a warm computer. A
  shader file that does not compile is reported only in the log of
  `malaysia-wallpaper` and draws nothing; a file edited while it is chosen
  shows after another choice. The options a shader file declares have no
  preview in Settings, and its tile keeps showing their defaults. A switch or a
  menu holds the wallpaper still while the shader is built: half a second for a
  long one on an Apple M4, 15 to 60 seconds with software rendering, not seen on
  a Linux GPU. It reads the
  frames of 32 windows at most. The menu bar's text
  follows how the shader looks three seconds in, not what it does later.
- The Sun effect was seen nested on one display without a GPU, over Fluid Ink:
  its tile, the day, the night with its moon, and its sheet in Spanish, whose
  preview and the desktop followed a switch, a menu and the hour. A real GPU and
  its cost, scale 2 and the sheet in English are not checked. Under a window the
  shade goes on, so nothing bright trails a moving one, and the shadows slide
  out and fade with the windows when the desktop is revealed and follow one into
  the Dock, only on the Dock's display; seen nested on an RTX 3060 with two
  displays, with the sun at a fixed hour. Sunrise and sunset are whole hours chosen by hand, not those
  of the place, and with the clock's time it still draws every frame. Its light
  does not reach the windows, whose shadows stay the compositor's, and the sun
  and the moon cannot be a picture of one's own. In the preview the sun is
  placed with the pointer only, seen with the sun and the moon; the keyboard has the Fixed hour and
  Height sliders. The menu bar's text follows the light of the moment the sun was
  chosen or changed, not the night that comes later. The sheet of an added
  shader has the same preview, seen with a copy of the sun.
- The black hole's cost was measured only on an Apple M4 with Metal at 1600×1000
  with the picture read back: 6 to 10 ms a frame with one hole or its star, 10 with
  five holes and 58 with 99, or 70 while they are born; not on a Linux GPU, at 4K,
  or at scale 2. The wallpaper was seen with software rendering on one and two
  virtual displays: the birth, the end, snow or rain over it, one hole across both
  displays, Bounce and 99 holes. Wander, holes of their own on each display and three
  displays were not. On two displays that share a hole, the first drawing after login
  shows it on the display that comes first, until the other one is known. The Settings
  sheet was seen and pressed only in a test window with three made-up displays,
  without its pop-up menus, the question above five holes or the arrow keys. Its
  preview opens a Vulkan device of its own and shows only the wallpaper where there is
  none. Behind it the preview shows the 320 px miniature, or a plain color while there
  is none. The light takes one color from the whole wallpaper, not from what is behind
  each hole: a video gives that of its first frames, and Fluid Ink with colors of your
  own but no background keeps the last one.
- The Solar System: the desktop has to be covered to move the camera on it, since
  a wallpaper takes no clicks. There are no buttons on the screen meanwhile: the
  place and the rest are changed in the menu bar or in Settings. The camera stops
  about a third of a radius above a world, does not walk on the Moon, and is not
  moved with a touchpad's pinch or a gamepad. The countdown of an Incursion is not
  kept when the session ends. Below twenty frames a second it goes slower than
  real time.
- The menu of the animated wallpaper is that of one of them: the main display's,
  or the first that has one. The names in it are written again in the shell, as
  those of Focus.
- The rain was seen only nested, with software rendering: neither its cost on a
  Linux GPU nor how smooth it looks there was measured, nor two displays or
  scale 2, nor the cost of the drops over the windows. What gathers on a window
  is behind the others: a widget or a window behind hides it. The preview in
  Settings leaves out the drops over the windows, shows steady rain while the
  weather changes at random, and does not follow the pointer.
- Old wallpaper thumbnails stay in `~/.cache/malaysia/wallpaper-thumbnails`
  when their file changes or goes. Thumbnails are made one at a time, in the
  order of the gallery, when the daemon starts and when `wallpaper.domain`
  changes, so a picture dropped into a `wallpapers` folder waits for that.
- `malaysia-wallpaper` keeps about 44 MB of video memory for a 1080p still
  (220 MB with wgpu's default blocks); only measured nested, and a 4K video,
  whose frames outgrow the smaller blocks, has not been tried.
- `malaysia-wallpaper`: a picture less than twice the size of a display, or
  framed with Center or Custom, stays whole in video memory (91 MB for a
  6400x3552 HEIC), and nothing has mipmaps, so a video may shimmer in a thumbnail. At some fractional
  scales one background column shows at the edge. A draw that fails twice
  stays away until the display changes. Each loop reopens the decoder. A
  dynamic HEIC follows light and dark, also when its appearance sits inside a
  time-of-day (`h24`) or `solar` entry, but not the time of day itself, and decodes its picture again on each change; Display P3 is shown as sRGB; a
  video with no matrix is taken as BT.709 from 720 rows and BT.601 below.
  ferricast reads each frame back to the CPU. A lost GPU device ends the client
  and nothing restarts it. An animated `.frag` wallpaper draws about
  thirty frames a second and has no texture inputs (`iChannel`) or `iMouse`;
  it was seen moving only on llvmpipe in the box, and its cost on a real GPU is
  not measured. The repo ships one system wallpaper, Collapse, the default; Tide is not back.
  Fluid Ink's first frame waits
  for 260 warm-up steps (about 6 s on llvmpipe), with the last wallpaper or
  black on screen meanwhile. Its tile, the Appearance cards,
  the menu bar's ink and the window tint come from a small still made once
  for each palette, not from the live flow, so in dark a bright part of the
  ink can pass under the menu bar's white text.
  A custom palette's menu bar ink and window tint come from its background
  alone, and its paper or glow follows the brightness of that background,
  not the system's light or dark. Every change a color well sends writes
  `wallpaper.domain`; its still is made 0.4 s after the last one and took
  about 1.9 s on llvmpipe. The color
  panel opened over the palette sheet's preview in the box.
  Custom colors live in `custom-colors`; the single `custom-color` written
  before is no longer read.
  Collections: the box has no `xdg-desktop-portal` frontend, so Add Folder…
  and Add Images… (as Add Photo…) open nothing there; the editor was checked
  on a collection written through `malaysia-prefsd` (edit, remove a source,
  rename, Save, Delete Collection), and a collection's Shuffle was not
  clicked. Against macOS 27's pane, the chosen tile's caption is bold, Your
  Photos' tiles keep captions and no tile has the download badge.
  The Colors row is malaysia-main's round swatches; macOS 27's own Colors
  section was not captured to compare. The Custom Framing window was opened
  and drawn, but a drag, a corner pull and Apply were not driven, and its
  corner pull is not measured against main's. Pause was clicked and is stored,
  but the daemon's pause on a video or animated wallpaper is unchecked. With the
  scroll bar shown, a row of five tiles wraps its fifth.
- Wallpaper portal: an app sets the picture once the portal's question is
  accepted. There is no preview window, so a request with `show-preview`, as
  Loupe's and Nautilus's, is refused; `lockscreen` fails and `both` sets only the
  background. The question itself was not seen on a screen.
- Color picking: the loupe samples one display.
- Screenshots: Shift+Super+4 keeps the compositor's own selection, with no size
  readout and no constrained drag (Shift, Option); the toolbar's selection has
  them. A selection ends at the edge of the display it
  started on, in both. A window is always taken with its sheets: macOS takes a
  sheet alone, or the window without it, with Command held.
- Screenshot toolbar: with several displays, what macOS takes with the Capture
  button in the entire screen mode, where its thumbnail floats and what it
  does when a display is unplugged were not seen, and Apple does not document
  them: here the display that holds the pointer is taken, as KDE's Current
  Screen, and unplugging one closes the toolbar, as in GNOME. A window across
  two displays is tinted only on the one that holds the pointer. No Markup: a click on the
  thumbnail opens the file with its app. A recording ends while 50 MB are
  left on the disk, so its index fits and it plays; seen in a test only, not
  on a disk that fills. The file is saved at once instead
  of when the thumbnail leaves. A thumbnail dragged and dropped nowhere does
  not come back to its corner, and a drag to the right is a drag as any
  other: macOS swipes the thumbnail away with it, here a sideways scroll
  does. A recording's thumbnail is a film symbol and its dragged picture an
  empty card. The tint
  over a window has square corners, the pointer is not a camera or a
  crosshair, and the countdown is a number on the button. Save to has no
  Mail, Messages or Preview, and Options has no Show Mouse Clicks. A portal
  screenshot that asks is never answered when the toolbar is not running.
  Opened by `--open` while Control Center is open, the panel stays and keeps
  the keys.
- Screen recording: each recorded picture is drawn again from the scene, also
  into a dmabuf. The hardware encoder is VA-API only, for Intel and AMD: on
  NVIDIA, and where the trial picture fails, the recorder goes back to `wl_shm`
  and OpenH264, which costs frames (see [Not verified](#shell-and-wallpaper))
  and takes a display of at most 3840×2160. An error of the encoder after the
  trial ends the recording. ferricast comes from the HBlanqueto fork until
  its author takes three changes ([SergioRibera/ferricast#8](https://github.com/SergioRibera/ferricast/pull/8)): the packed header parameters given to the driver
  as they are, not as a pointer to a box; the picture's regions kept until the
  driver reads them; and a VA-API encoder that takes a part of a picture. The
  sound is the microphone only, as Opus, which AVFoundation plays; AAC needs
  an encoder that is not free. The thumbnail and the menu bar's capsule are in
  the recording of a display. The stop item ends every capture, another client's
  too, and does not name the client.
- The recording's capsule: macOS 27.3's `screencaptureui` shows a Live Activity
  with the elapsed time and a stop button, and one with a countdown before it.
  No text or view of its files offers a pause; it is Malaysia's addition. Read
  in the files of the app, not seen on a Mac. Here the countdown stays on the
  toolbar's button, and the microphone stays open in pause.
- Recording one window: macOS 27.3 has it as Record Selected Window, between
  the other two. Its programs name a capture of one window apart from the
  desktop, whose picture keeps its shape and is only ever made smaller
  (`SCStream.h`), and an Include System Audio choice; how macOS shows a window
  that is minimized, closed or resized was not seen. Here a minimized or hidden
  window holds its last picture. There is no choice for the sound of the app.
  PipeWire can give one stream alone (`parec --monitor-stream`), but that ends
  when the app closes the stream, as between two songs, and nothing ties a
  stream to a window: browsers play from another process.
- Screen capture: open to every unsandboxed client; the menu bar and Control
  Center show that the screen is captured while a session lasts, so a session
  of one frame comes and goes unseen. Only a picture the person keeps plays
  the shutter: a frame through the protocol, a portal screenshot and an AI
  app's `take_screenshot` play none. A client can capture the whole display;
  `ext-foreign-toplevel-list` holds only the window the person chose to record,
  so other clients cannot choose one. No wlr-screencopy. A
  frame is drawn again from the scene after the display's frame, so each
  capturing session costs one more render, and a `wl_shm` frame is read back
  and copied whole whatever changed. A client that turns between more than two
  dmabufs gets each drawn whole. Nested, the pointer is the host's
  and is never in the picture.
- `limitless_focus_surface_v1`'s `desktop` and `glass` events are not sent;
  `limitless_window_style_v1`'s `set_cards` and `set_plates` are ignored.

### Shell

- The authentication alert: the password field has no placeholder, as
  BarrierKit's `SecureField` draws none; there is no Touch ID (fprintd); two requests
  at once show two alerts.
- Greetings: the Hello and Welcome are written in Malaysia's own letters, as a
  tube of frosted glass that the compositor lights from below, with the
  proportions of macOS's and the same sharp corners where strokes meet. No
  macOS capture of the Korean, Greek and Hindi words was compared, and it was
  not seen on a real GPU. The steps after Language keep a menu bar or Dock
  already running in the old language until they restart; the time zone step
  has no map and no city menu, and its automatic switch is only kept;
  Accessibility's
  Motor and Hearing screens have no setting, and Vision and Cognitive are
  laid out as a form, not yet as macOS's own screens. A preview that is
  killed on the look or the colors step leaves what was chosen there. The Assistant step
  only turns on `agent-control`; which apps the AI apps may use is chosen in
  Settings › Assistant.
- Greetings: what Other Network Options holds in macOS 27 was not seen, so its
  sheet is Malaysia's own; a company network asks for no user name there, only
  in Settings › Wi-Fi. Not checked: joining a real network, and a real NixOS.
- Greetings on a computer with no account: a keyboard chosen there is given to
  systemd-localed for the login screen, which NixOS refuses, so there the login
  screen keeps the declared one. A device that asks for a code types it in the
  pairing alert.
- Transfer Your Data: encrypted disks are not opened, apps of dnf, apt and
  pacman are not listed, and a package name taken from an old NixOS may not
  exist in the new one.
- The password hint typed in Greetings is kept by AccountsService, but neither
  the lock screen nor the authentication alert shows it, and Settings › Users &
  Groups has no field for it. The age range of `person.domain` is kept and
  nothing reads it.
- The first desktop after Greetings differs from a new macOS 27 account in
  what Malaysia does not have: Click wallpaper to
  reveal desktop, Spaces options (rearrange by use, switch on activate,
  group by app), close windows when quitting an
  app, and tabs when opening documents.
- Left from the first-boot mode: an encrypted home (systemd-homed with LUKS, for
  FileVault's part) and Screen Time on malcontent.
- Each shell process looks up a theme icon once and keeps the answer, so an
  icon theme or icon installed while it runs shows after it restarts.
- Menu bar status items: no Personal Hotspot section; the clock has no
  open pill.
- Control Center: the controls without a Linux backend in Malaysia are drawn
  dimmed and do nothing: AirDrop, Home, Quick
  Note, Voice Memo, Music Recognition, Hearing, Voice Control, Alarm (no time picker),
  Text Size, Calculator, Camera and Lock Screen. In
  the bar's Display panel the two toggles were captured off only: lit, they
  take Control Center's colors, and their hover is not drawn.
  A brightness slider's track ends 1 point before the Mac's, and in a card or
  a menu bar panel its large sun sits 1 point lower. In Control Center's
  Sound module and in Sound's card and menu bar panel the small speaker is 9
  by 13 against the Mac's 10 by 14. The muted speaker was not captured on the
  Mac. The Mac's
  capture shows five outputs filling its scroll area of 187 points; that a
  sixth scrolls there, as it does here, was not captured. A popup the
  compositor shortens ends 5 points above the screen's bottom; the Mac's
  figure is not measured. A shortened card has no bottom corners, and in a
  shortened Sound panel or card the Output header can be cut. In Now Playing's idle card and
  in its large tile play and next sit 1 point left of the Mac's, and all take
  one dimmed ink where the Mac draws play brighter than the others. Neither
  was captured on the Mac with a player playing, so in the large tile the
  place of the title and the artist, on one line each, is not measured.
  Focus has no Reduce Interruptions, which the Mac's card lists, and in
  Spanish Sleep reads Descanso where the Mac writes Sueño. Keyboard Brightness's panel
  was not captured (the Mac at hand has no keyboard backlight). In Spanish the
  Settings… rows take the Mac's capitals where a capture shows them (Displays,
  Sound, Wi‑Fi, Bluetooth, Focus); Battery's, VPN's, the Dock's and Game
  Mode's were not captured. The 1×1 module beside Dark Mode is
  Automatically Hide and Show the Dock here and Capture Screen on the Mac at
  hand. Stage Manager's, Capture Screen's and Dark Mode's glyphs are macOS's, their
  lines thinner than its medium weight. Extra
  pages all use Control Center's own glyph (the icons macOS offers for a page
  were not captured), open at Control Center's place at the right of the
  screen rather than under their item, and may hold a control that another
  page also holds; the "+" button is 30 points wide where the Mac's is 32, and
  the motion of adding a page is not measured. Control Center and the Sound
  panel do not scroll: on a screen shorter than them, or with more outputs
  than fit, their last rows are cut. A menu of the Dock taller than the
  screen asks the compositor to shorten it and then scrolls like a menu of the
  bar; under a Dock at the bottom its lower arrow is cut by the height of its
  tail, and it was not seen on a screen that short. A drop lands at the next
  place in reading order, not on the exact free cell; a click outside the
  editor, the Dock included, does nothing, since Apple's guide only says to
  click Done. The gallery takes the Mac's sizes at 1x (738 by 899 points, a
  246-point sidebar, 46-point rows with 26-point icons) and, with transparency
  on, is one Liquid Glass panel under a black tint at 45 percent that keeps
  the wallpaper's hue, with the Mac's 12-point corner and a translucent
  search field 20 points in from the top and left. It has no What's New
  card, by choice. Its glass rounds at 12 points while the modules keep 32,
  as limitless-effects v6 gives each glass rect its own corner. "Done" is the
  Mac's 28-point glass-prominent capsule 20 points from the edges, filled
  with the accent as on the Mac, whose captures show the owner's accent
  #5c79f5 where Malaysia shows its own; the light tint and the scroll bars are not matched, and the search
  field's rim is estimated. Now Playing shows in it at its large size. The edit fades are measured from a recording of the Mac (gallery
  about 190 ms, badges about 420 ms, empty cells about 250 ms on entry, all
  faster on exit) but Malaysia keeps 350 ms for each; their curves and the
  rearrange motion are not measured. On Linux AT-SPI offers a module only its
  press action, so a screen reader moves a module from the keyboard, not by an
  action of its own; nobody has tried it with Orca. Right-click menus in edit
  mode draw under the modules' glass in the nested session. The gallery has no
  third-party controls: nothing lets an app publish one yet. The
  expanded view grows from the module's place without the privacy pill's
  offset. With transparency on, the panel has no plate, only a flat untinted
  blur (sigma 2.5, fading out over an estimated 12 points at the edge) of what
  lies under its modules' column; each module, pill and expanded card is its
  own regular Liquid Glass, each with its own corner and at most 32 of them,
  as is each gallery preview in view, which keeps its whole shape and is cut
  flat where the gallery's scroll area ends, as on the Mac at rest (whether
  the Mac fades that edge while scrolling is not measured), with macOS's
  fills behind the glyphs of the modules and of the cards' rows (white at 25%
  while off, white while on, read on captures of 27.3 in light and 27.2.1 in
  dark); over glass bright enough for dark ink they keep a black well and the
  status menus' lit color in light, and in dark the white disc does not show,
  neither compared with the Mac. That lit color is system blue while no accent
  is chosen (#0088ff, read on 27.3's Sound, Bluetooth and Wi-Fi panels in
  light) and the accent once one is. Two cases come from Apple's rule and were
  not compared with a capture: dark, which takes system blue's own #0091ff,
  and a chosen accent, which takes AppKit's control accent. The empty artwork
  is macOS's fixed step of 20 levels only over
  glass as light as in those captures, and the edit space's empty cells are
  black at 12%, a mean of one dark capture whose tint is not flat; under
  Reduce Transparency it is the menu
  material under Control Center's own tint and corner, and in the edit space
  the column and the gallery are regular glass's reduced fill under that
  tint, not compared with the Mac. Its light colors and
  the dark glass over bright wallpapers are not measured against the Mac. The
  menu bar's Now Playing panel is the capsules' dark glass in Light and Dark;
  under Reduce Transparency it is the menu material under that panel's veil
  made opaque, at the menu bar panels' corner. Against macOS 27.2.1 at 1x in
  dark, Malaysia's own symbols differ in shape: AirDrop has no slash
  when off. The corners are macOS
  27.3's at 1x, fitted on window captures that read a known capsule 0.6
  points low. Not measured: a 2×1 slider and a 2×1 Now Playing, which stay
  capsules; the shapes under Reduce Transparency, where an expanded card
  keeps the panel's 40-point corner; and the inside of a card, whose rows
  start 19 points from its edge against the Mac's 14 and whose slider block
  is taller than the Mac's. The glass takes the card's corner at once when a
  module expands, and the modules keep theirs until the card's first frame
  is laid out; the Mac's transition is not captured. For one frame a card
  opened after another takes the glass of the other's last place, and a
  closing one leaves glass only under Edit Controls. The menu bar's panels
  take the Mac's 16-point corner through BarrierKit's menu bar extra surface,
  and a real menu keeps its 12.5. In light, on the alpha taken from captures
  over white and over black, the Sound panel fits 16.0 at the top and 15.7 at
  the bottom where the Mac's fits 16.5 and 16.0, and a menu
  fits 13.0. In dark the outline lies outside the body, as on every menu, and
  the panel fits 18.0; the Mac's dark panels and its shapes under Reduce
  Transparency are not captured. Display's and Keyboard Brightness's keep
  Control Center's slider, not the Sound panel's. The Sound panel's symbols are BarrierKit's drawings of
  macOS 27.3's: a filled speaker and one with three waves at the slider's
  ends, and each output's kind. In light, measured on the Mac's screen, the
  circle of an output that is not chosen takes 20 of 255 from the panel, a
  darkening blend that Malaysia draws as black at 9.4 % (the same on a panel
  near 213, up to 6 off on a much darker or lighter one), and its symbol is
  black at 53 %. Not captured on the Mac, so not matched: the low end while
  muted (Malaysia draws the filled slashed speaker), the menu bar's speaker
  at each level (it keeps Malaysia's own drawing), the symbol of headphones,
  a Bluetooth speaker or a television (Malaysia draws a speaker), the circles
  in dark, and Control Center's Sound card on screen. The symbols keep their
  sizes, 12 points on a row and 10 and 15 at the slider's ends, where the
  Mac's are about 13.5 and 16.
- GTK reads `gtk_shell1`'s capabilities once, so a GTK app started before the
  menu bar keeps its menus in its window until it restarts.
- The libadwaita fork mirrors the enabled state of the actions a window
  installs on its widgets, not their state, so such a check or radio item
  shows no mark.
- A system that sets `qt.platformTheme` to `gnome` (QGnomePlatform, whose
  theme has no D-Bus menu bar) is overridden by `malaysia-session`'s
  `QT_QPA_PLATFORMTHEME=malaysia`; not checked in a real session.
- Accelerators a GTK app sets with `set_accels_for_action` are not shown:
  GTK exports no accelerators over D-Bus, only `accel` attributes in the menu
  model.
- A Help search result does not open its menu in the bar and point at the
  item, as macOS does; the result shows its menu path instead.
- The app-name menu's Services submenu is always empty. Show All brings
  hidden apps back by activating each app's latest window and then the focused
  one again, so the order of the other apps' windows changes. Close shows no
  shortcut, as the compositor binds none.
- When the bar is short, app menus that do not fit hide from the right (the
  app's own menu stays) and status items from the left (Control Center
  stays), with no way to reach them.
- Menu bar right side against macOS 27.2: the Mac's pitch is uneven (Now
  Playing to Spotlight 32.5, Wi‑Fi to Now Playing 35) where Malaysia keeps 36,
  so those two sit 4 to 5 px further left; the clock starts 1 px further from
  Control Center; the open pill may be 1 px shorter (the Mac's read from a
  scaled JPEG); there is no Super-drag to reorder items; tray apps with only a
  colored icon stay in color; no light Mac bar was measured.
- Menu bar items without a backend are left out: Siri, Time Machine, Weather,
  Screen Mirroring, AirDrop, Accessibility Shortcuts, Hearing
  and Text Input (the compositor loads one keymap and switches no layout).
  Display has no active state on Linux, so it shows only with Always Show;
  Sound's menu bar panel lists no output devices (Control Center's expanded
  Sound does); Fast User Switching cannot switch to another account without a
  display manager; Settings has no per-app «Allow in the Menu Bar» list; no
  seconds, flashing separators or analog clock. The Mac's Fast User Switching
  panel was seen with one account only, so where Malaysia puts the others is its
  own choice. The user, VPN and Timer glyphs
  are drawn, not fitted to a Mac capture; Keyboard Brightness draws
  `light.max` with no capture to check it against, and its slider's ends
  are the display's two suns; Control Center's small Display tile and the
  brightness indicator still draw a sun of their own. Settings › Menu Bar has no rows for the items left out, and its
  Clock Options sheet only the four clock options; its icons are tiles of
  original symbols, not macOS's app icons. Display and Keyboard Brightness
  were not run in the box (no backlight or keyboard LED there).
- Notification Center: no two-finger swipe from the trackpad's edge (libinput
  reports two fingers as scrolling, with no edge), a list taller than
  the screen scrolls with no scroll bar and glass for at most 32 cards and
  widgets.
  Settings › Notifications has no Learn More link, its Show notifications rows are not indented as
  macOS's, and it has no rows for showing notifications while the display sleeps
  or is mirrored or for Summarize Notifications (no backend for either);
  there are no `org.gtk.Notifications` or portal notifications, and the list is not kept
  across restarts. The soft blur behind the open panel takes Control
  Center's panel blur and feather, not the earlier Malaysia's wider veil; it
  goes at once when the panel finishes closing. Its column, its margin and
  the gap between its widgets are macOS 27's, measured on public captures;
  the cards' other sizes come from the earlier Malaysia.
- Focus: no people, filters, custom kinds, start by place or app, or sharing
  between devices. Urgent notifications come through until turned off, where
  macOS starts with that off.
- Widgets: of macOS 27's, Home and Find My are missing, for want of a service or
  an account that holds their data, and so are the Clock app's alarms, which
  need something that wakes the computer. Stocks shows daily closes of six
  indexes and ten currency pairs: no shares, no crypto and no prices of the
  moment, which need a key. Calendar, Reminders, Notes, Contacts, Journal,
  Reading List and Shortcuts read files in Documents, not accounts; a calendar's
  extra dates (`RDATE`) and its rules by the hour, by week number, by day of the
  year, or by year with a day but no month are not followed.
  TV shows Apple's movie chart, not what one was watching. A city is
  chosen among 52, not searched. The weather has no place of its own beyond
  them: it does not ask GeoClue. The icons and the layout are Malaysia's, drawn
  after public captures and not measured, and a widget without colors shows the
  sky's words and drawings in one ink. The veil and the inks of a dimmed card
  are measured on one Mac capture in the dark appearance over a dark
  wallpaper; over a bright one macOS may pass more of its color, and the light
  appearance is not measured and has no veil. An album is a folder of Pictures. Photos
  keep their colors when the other widgets lose theirs. The cards' corner and
  their full color in Notification Center are measured on public captures of
  macOS 27; the light of their edges and their backgrounds, on a Mac at 1x in
  light and dark. The light is the same in both, so a white card does not show
  it; at 2x it was not seen. macOS also draws the edge pixels of a corner a
  little darker, and its corners end some 5 px sooner, which Malaysia does not
  follow. The black line on the sides of Batteries and of a dimmed card belongs
  to their glass: a solid card has none. The glass of Batteries, Clock,
  Contacts and Shortcuts is measured on Batteries, on a Mac at 1x over one wallpaper in light and dark;
  with a real battery's rings it was not seen. In the light appearance the solid
  cards stay plain, as Calendar and Photos are there and the others were not
  seen, and News, Now Playing, Top Albums and Top Movies take Calendar's
  background, for want of a capture. Of the skies only the cloudy day is
  macOS's. Top Albums and Top Movies take the layout of Podcasts, not seen on a
  Mac. Stocks has a headline under its chart on a Mac, and Malaysia the day's
  change or a larger chart. Of the small Weather widgets only the top of two
  was seen. Podcasts has a microphone where macOS has its own mark. Calendar's
  widgets are measured in macOS's own gallery; an event with hours, List and
  the lower half of Date were not seen there. macOS shows a photo in Contacts
  when there is one, which is missing, and the button of Photos plays a memory
  there, where Malaysia opens the photo; its year is the file's, not the
  camera's. Journal's questions are Malaysia's own. Journal has a book where
  macOS has its colored butterfly, and the two layers of Shortcuts have sharper
  corners than macOS's own glyph, which has no public name, so BarrierKit does
  not draw it. The phone is an outline where macOS fills it; the laptop and the
  headphones were not seen there. City Digital's numerals are Malaysia's
  drawings; only 0, 1 and 2 were seen on a Mac. How Notification Center's
  widgets look there in the Clear and Tinted styles was not seen. The extra
  large size is two large ones side by side and the gap, not measured, and does
  not go in Notification Center, as people report of macOS 27; macOS also has
  an upright one, which is missing.
- Widget gallery: its size, list, previews, dial and rings are measured on
  public captures of macOS 27; City Digital, World Clock, Date and the medium
  and large Batteries were not seen there. Its place over the Dock and its
  veil are measured on macOS 27 in light and dark, and so is the gray of a
  widget's remove button, seen in the box in light and dark; how much it blurs is not,
  and a glass widget that shows past its top and one side keeps only the glass of
  the larger part; its app icons are Malaysia's drawings, it has no Widgets on the
  Desktop card with its picture atop All Widgets, and opens on every display
  at once; the keys reach only one of them. Fushi's icons do not make room for
  a widget. The grid is the owner's choice from macOS's widget size and gap; how
  macOS shares out what is left over is not known. A widget keeps its position in
  points, so a larger resolution does not keep it at the right edge. A display
  without a serial number is known by its connector. Outside the gallery the
  widgets take no keys, so Escape does not close a widget's menu there: a
  click does. A long menu of cities opened low on the desktop runs under the
  Dock. About This Mac, which is not in the list of windows, does not dim
  them. Seen nested, with a second display unplugged and plugged back in, a
  stand-in for UPower with four devices, and thumbnails made beforehand, since
  that box cannot run the thumbnailer's sandbox; not run on DRM, with a real
  battery or with the session check.
- Menu bar: menus fill only when their app comes to the front. An X11 app
  that registers its menu by window id hides its own menu bar and shows
  none in ours: windows of `xwayland-satellite` have no X11 id or process of
  their own. An Electron window is matched by its process, so a process
  with several windows shows the menu it registered last. The NixOS module's
  `libdbusmenu-glib` for Electron is checked in the box, not in a real
  session. Firefox's menus with `appmenu-gtk-module` loaded were
  seen in the box with Firefox 162, the module set by hand in `GTK_MODULES`
  and the two preferences in a throwaway profile,
  not with LibreWolf, Zen or Floorp; Firefox gets the two preferences from
  `firefox-global-menu` (off by default), which writes only the profiles under
  `mozilla/firefox`, not those of LibreWolf, Zen or Floorp; it was turned on
  and off in the box with Firefox 162 and a throwaway profile. Return to Previous Size is never
  greyed; the shell does not know which window was arranged. The system symbol is a stand-in. Force Quit lists apps by
  window and ends the process of each window, as well as those that run its
  `Exec`; an X11 app is found only by its desktop entry, and a notification says
  when nothing was closed. A real Flatpak was not tried. A window that opens later covers
  it, since its window does not ask to float; its shortcut activates the open
  window (restores it, and shows its Desktop when `switch-on-activate` is on;
  the change of Desktop is not seen on screen), and its menu item does not. Restart, Shut Down and Log Out do
  not ask apps to quit first, and their alert has no
  «Reopen windows when logging back in» (Malaysia restores no session), unlike
  macOS. About This Computer has no More Info… and no model year, and names an
  Apple core only up to M2; its glass was checked nested over Sonoma, not on
  DRM. The standard About panel finds an app's own About by its label in the
  session's language or in English, reads no package manager's version and no Snap
  `meta/gui` metainfo, and has no credits file; Recent Items shows apps opened
  before Malaysia started only once they open a window. A menu opened with
  Option held starts unswapped until the next Option event (BarrierKit). Icons
  sent by name are ignored, nothing limits what an app sends but the depth and
  number of a GTK app's menus, and the menu worker has no test.
- Dock: no fan on a side edge. A kept folder is not followed when a folder
  above it is renamed, when it moves while the Dock is not running, or on
  another disk (following it there would keep the disk from being ejected); it
  shows "?". An app asks for attention only through `xdg_activation_v1`: the
  `urgent` of a LauncherEntry is not read, and a Dock that restarts forgets who asked. The bounce scales with the icon, which
  macOS was measured at one size only, and the place of Remove over a dragged
  icon is the Dock label's own, not compared with a Mac. The icon chosen with
  Ctrl+F3 grows but does not darken as macOS's does, and the growth jumps from one
  icon to the next. Three fingers up bring a hidden Dock out at its own pace, not
  the fingers', and a hidden Dock that restarts in Expansion stays hidden until
  the next opening. The gap, the dark plate over the icon that takes a drop and
  Haibara closing as an app is dragged out are not compared with a Mac.
  After Ctrl+F3 a press on the window
  that is already active leaves the keyboard in the Dock until Escape: the
  Dock is not told of that press. A press on the desktop does the same. While
  the Dock or a banner's reply field holds the keyboard a window that is
  pressed or opens becomes the active app for the bar and the Dock, and the
  keys stay with the layer until it lets go: the Dock lets go at once; the
  reply field is not seen on screen. Haibara's surface covers the display, so
  a press outside its panel goes to Haibara, which closes: the window below is
  not pressed and the active app stays the same. A window that opens while
  Haibara is open becomes the active app; not seen on screen.
  Options ▸ Assign To needs the compositor to keep a desktop per app: a stable
  id for each desktop, the desktop chosen when a window opens and, for All
  Desktops, windows that belong to no single one. A recent file belongs to an
  app when its bookmark's `exec` runs the same program. It hides in full
  screen. An app whose `app_id` is not its desktop entry name gets the generic
  icon. Its measures scale the 59-point Mac measures; the magnification reach
  (3.75 icons) is a shell constant until `ctdesign` has it. New Fushi Window
  does nothing when Fushi has windows and none is focused (BarrierKit turns it
  into Activate).
- The app switcher: holding Tab does not repeat; Up and Down do not open App
  Exposé; H on a hidden app does not show it again; the panel is on the main
  display only; and while it is open the screenshot keys do nothing. An app
  with only minimized windows gets the latest one back. Super+Q, Super+H and
  Alt+Super+H act on the app the menu bar shows, and only the first display's
  menu bar takes them, as with Shift+Super+?.
- The menu bar's capsules: a long title ends in an ellipsis and does not scroll, the
  skip buttons do not dim when the player cannot skip, and the open capsule
  does not grow half a point as the Mac's does. An artwork that is not square
  sits at the top of its tile, where the Mac centres it: BarrierKit's `Image`
  draws it there. A row of Activity has no chevron and no detail of its own.
  An AI app's row lasts while the AI app stays connected, not for a time after
  its last call, and the control of the pointer goes to the AI app whose
  latest call went to the pointer's tools, or to a row without a name when
  none did. The microphone has no page in Privacy & Security, so its gear
  opens the pane. Not listed, because Malaysia cannot observe them: the
  camera, which app uses the location (GeoClue says only that it is in use),
  an app that reads the keyboard or the pointer on its own, and one app
  automating another.

### Settings

- Panes: macOS's without Family, iCloud, Wallet & Apple Pay and Game Center,
  whose place Game Mode takes. Your Account is the local counterpart of Apple
  Account. General lacks AirDrop & Handoff, Sharing, Time Machine and Transfer
  or Reset.
  Search finds titles, not the networks or devices inside a pane. Suggestions
  start with Displays, Bluetooth and Menu Bar; the popover's place, width,
  corner and rows are measured on macOS 27 in dark at 1x only, and how macOS
  ranks its Suggestions is not documented.
- The help button opens the guide on GitHub, in English: there is no help viewer
  and nothing to read without a connection.
- The knob lens (a dark ring and a light rim over the track) is measured on
  macOS 27 in dark at 1x only. The slider lens and the held shadow come from
  the code before the rebuild and were not measured again; the only sliders
  with a knob are in Settings › Accessibility › Display, and their held lens
  was not looked at. The menu bar's Wi-Fi switch shows its glass knob,
  nested.
- Desktop & Dock has no Show Items on Desktop: Fushi draws
  the files of the desktop. Menu Bar has no Automatically hide and show the
  menu bar (the shell's bar never hides), Show menu bar background (the bar's
  background is a design token, not a choice) or Show suggestions in the
  controls gallery (Control Center's edit space has no suggestions). Wi‑Fi has
  no Details… while it is off, and no help (?) button; Advanced… shows only
  with NetworkManager, as it lists its known networks. The window opens at
  865 × 625 points (`settings.window` in BarrierKit's `components.json`); the
  macOS 27 Mac compared opened at 865 × 890, which may be a size it
  remembered, so the default height is not measured.
- Sound: no startup sound;
  the balance is lost when the volume goes through 0. In the menu bar's
  panel the left speaker is the kit's one-wave symbol and the Output header
  its 11-point caption: the kit has no plain speaker and no 12-point
  semibold, which macOS 27 draws there. Sound Enhancements'
  Surround Sound plays four of MIT's KEMAR measurements, diffuse-field
  equalized and at ear height: `H0e000a.wav`, `H0e030a.wav`, `H0e090a.wav`
  and `H0e135a.wav`, which the package installs in `malaysia/surround` of
  its data folder. They are 128 points long and lose the bass under 200 Hz:
  before its level is set the centre speaker arrives 6.7 dB down at 100 Hz
  and 9 dB down at 50 Hz, and the LFE with it; a stereo stream loses less,
  0.7 dB and 3 dB, since both front speakers reach each ear. It has one
  layout, 7.1 with the sides at 90° and the rears at 135°, the LFE plays
  from the centre's place, its level is 2 dB down so that a stereo stream
  keeps its power, set by measurement and not by ear, and it is one switch
  for every output, with no page in the Sound panel: on speakers it has to
  be turned off by hand. Volume per App has no switch that leaves an app out of the
  enhancements on the selected output: WirePlumber skips the engine only for
  an app pinned to a device, and a pinned app no longer follows a change of
  output. An app shows the name it gives PipeWire, and the icon of its icon
  name or its program's name when the icon theme has one. The limiter does not look ahead: no sample passes its ceiling,
  but the first peak it catches is bent. The ceiling is −1 dBFS for a sound
  that came in under it and the sound's own level, up to 0 dBFS, for a louder
  one: the plugin sits after the equalizer, so a peak the equalizer raised
  is held only at 0 dBFS. Night Mode, Clarity and Ambience
  have one control each and their other values are fixed, chosen by
  measurement and not by ear. Boost at 0 % is silence while the volume shows
  as before. Import reads only Equalizer APO's parametric lines with PK, LSC
  and HSC filters that give Fc, Gain and Q: a GraphicEQ line, a shelf given
  by its slope, a bandwidth in octaves, a channel or an include makes the
  file refused, and so does a gain beyond 12 dB, since clamping it would
  change the curve. FxSound's `.fac` and other apps' presets are not read:
  no real file was at hand to check a reader against. One setting
  for every output. Its page in the menu bar's Sound panel and in Control
  Center has no Reset and shows no scale. Its chain is stereo behind
  Surround Sound. An app that
  asks for one device by name plays around it, and an app that records what
  plays gets the sound from before the effects. The preset curves come from
  the design's sketch, not tuned by ear. Brightness needs a kernel
  backlight or a monitor with DDC/CI, and it is never automatic.
- Keyboard, Mouse, Trackpad and Printers: no
  input-source item in the menu bar, no double-click speed and no scanners;
  layout names are not translated.
- Printing: a change of paper or orientation in the dialog scales the pages
  the app already made; the app does not lay them out again, as in macOS. Save
  as PDF keeps the document as the app gave it, without the chosen pages or
  layout. No watermark, no scale in percent, no booklet, no paper order by
  hand, no help button and no Selection in the app, which the portal does not
  tell. The dialog has no parent window until xdg-foreign. While nothing
  prints, the menu bar asks CUPS for its jobs every 10 s, which keeps a
  socket-activated `cupsd` awake. Malaysia's IPP client has no TLS, so a remote
  server that requires it is refused. It was seen in the box against the
  simulated printers, never with a real `cupsd` or printer. The capsule follows
  the views and symbols of macOS 27.3's Print Center; which state takes which
  color is Malaysia's reading, not seen on macOS. A failed job leaves the menu
  bar after five seconds. Settings shows a jammed printer as paused. Print
  Center follows the window and the sidebar of macOS 27.3; its job row, its
  menus and its information sheet follow macOS's labels, not a picture. It has
  no scanner button, no printer pools and no picture of each model.
- Shortcuts and function keys: seen nested in the box (the sheet, a recorded
  shortcut followed at once by the compositor, the menus and Modifier Keys in
  both label styles, the volume indicator, the Print keys), not on hardware.
  An Apple keyboard is told from the others by rules checked on sample text
  of `/proc/bus/input/devices` only; the function-row swap, `hid_apple`'s
  `fnmode`, keys above code 255 (the microphone key), the sleep key under
  logind, the backlights and the track keys with a real player wait for a
  real machine, and the copy of Ctrl+Shift+Print was not read back. Not
  built: finer volume steps (Shift+Option), the microphone and dictation
  keys of an Apple keyboard, an action for the fn or globe key, the indicator
  over the lock screen, shortcuts the user adds for an app's menu items, and what else
  macOS's sheet lists: Switch to Desktop 1 to 16, the focus on the menu bar,
  the status menus and a window's toolbar, the display's brightness on keys of
  one's choice, the input sources (their keys are chosen in Input Sources),
  Quick Note, Presenter Overlay, Services, Accessibility, Live
  Speech, Live Captions and Game Overlay. The indicator's sizes, place,
  segments, speaker and white ink come from three pictures of macOS's volume
  indicator in dark mode, at about one pixel per point: its colours in light
  mode, its brightness symbols, its muted speaker and the third wave of its
  speaker are not measured. Nor is how macOS turns the Control Center icon
  into the speaker and back: here they crossfade as the capsule comes and
  goes, and the brightness keys leave that icon alone. It keeps a fixed place
  instead of sitting under its menu bar item, a level between two steps lights
  a whole segment, its keyboard light symbol is close to the display's, and it
  can cover a notification banner. Print and Shift+Super+5 call
  `org.malaysia.Screenshot`, which the screenshot tool serves. Any app that
  is not sandboxed may take the desktop's shortcuts while it has the
  keyboard, all but Lock Screen and Force Quit, and nothing asks first; so
  the sheet that records a shortcut cannot record those two's keys.
- Game Controllers: the pane, each controller's page and the racing wheel
  follow the proposal, drawn as symmetric as the controllers are, with raised
  bumpers and low triggers that carry no letters, and
  `malaysia-gamepads` applies buttons, dead zones, curves, pedals, the wheel's
  centre and rotation, and vibration and force strength per app in front, and
  moving around the system, Home and Share, turning off when idle, touchpad and
  Steam pads as mouse, and motion.
  Seen with thirteen simulated controllers in a second box container that has
  `/dev/uinput` and `/dev/input`: `gamepad-lab measure` passes every button,
  stick, trigger, pad, paddle, motion, rumble and 250 reports a second at about
  1 ms, and `gamepad-lab layer` passes keys, swapped buttons, dead zones and
  rumble through the copy, and the d-pad moving around the system only while no
  game has the controller open, Home, Share pressed once and twice, the
  touchpad and motion held or let go, and a Steam pad moving the pointer; each
  page was seen live in Settings. The kernel's own
  `hid-playstation` and `hid-nintendo` bind controllers that `gamepad-lab
  drivers` emulates through `/dev/uhid` (DualSense over USB and Bluetooth,
  DualShock 4, Switch Pro Controller), and their charge reaches the menu bar,
  which shows it and hides it with the switch. The profile's light bar, player
  lights and Home light reach those emulated controllers as the drivers' own
  output reports, and the DualSense's adaptive triggers and haptic strength
  reach it through `/dev/hidraw` byte for byte, over USB and Bluetooth: seen in
  a throwaway box container with the VM's `/dev` and `/sys` and test udev lines
  that open the LED files and hidraw nodes. Not seen: any of it on a real
  controller, the Xbox 360 controller's ring light (`xpad` cannot be emulated
  through uhid), and the layer applying it
  live as the app in front changes. Not seen with a
  real controller, a real game or Proton. Not seen: turning off when idle (the
  box has no Bluetooth and a simulated controller has no address), a recording
  started or stopped by holding Share, and the udev rule for the touchpad and
  motion sensor on real hardware. Home opens the app chosen under Other app
  through the Dock, and the Steam pads' D-pad, Stick and Scroll wheel modes
  press the d-pad, move the stick on their side and scroll: checked with the
  layer's tests, not with a real Steam Controller or the Dock running. A
  generic controller lists only the buttons it has, Another controller
  button… offers its numbered ones, and the buttons named with Identify
  Buttons… reach games as A, B, X, Y and the bumpers. The DualShock 4's speaker volume and the
  DualSense's microphone switch reach the controller's PipeWire output and
  input: seen in the box with stand-in nodes under the simulated controllers'
  sysfs path, applied when they appeared 2 s after the controller, within 1 s
  of a change, and leaving the built-in output alone. Not seen with a real
  controller's sound card; over Bluetooth there is none. The racing wheel's parts
  reach games as one controller, and the pedal, shifter and force options act in
  it, with nothing changed until someone chooses them ([what games
  receive](docs/settings/game-controllers.md#what-games-receive-from-a-wheel)):
  the gears, clutch, pedals, forces and the layout of the joined controller are
  checked with tests of their logic, and through the layer with four simulated
  devices by `gamepad-lab joined <malaysia-gamepads>`: each option, pedals
  unplugged and back with one held down, and that the forces of the system end
  when force feedback goes off and when the service stops, also the spring of a
  driver that has no other, and grow from nothing when the wheel comes back. The
  soft stop was checked in the service's own code, on a simulated wheel with a
  stand-in for the driver's `range` file. Identify Gears… and Calibrate… were seen
  learning a simulated shifter and pedal. Not seen: a real wheel, a real game or
  Proton recognising the added axes and buttons. udev leaves
  writing that file to root; without it the service scales the steering to the
  rotation chosen. Games on SDL's HIDAPI drivers or Steam Input read the controller directly and skip the layer.
  Vibrate on connect and with system notifications, the Elite's trigger travel,
  the 2015 Steam Controller's two-stage triggers, the 2026 one's tap and the
  Xbox trigger motors over Bluetooth act through the service; where the driver
  offers no way, the row says Not available and why. Seen with simulated
  controllers: `gamepad-lab layer` for the first ones, and `gamepad-lab drivers
  xone-bt` and `gamepad-lab xbox` for the trigger motors, bound by the kernel's
  own `hid-microsoft`; how far the shorter travels reach waits for a real
  controller. Lights and triggers are tried again for up to three seconds,
  because udev may open their files after the controller appears: seen with
  the first try refused.
  Settings waits for the kernel to say that `/proc/bus/input/devices` changed
  to show or hide the Mouse and Trackpad panes, and so does
  `malaysia-gamepads` while no controller is connected; not seen with a device
  plugged in.
- Keyboard: the pane and its sheets copy macOS 27.3's (shortcuts in 14
  groups, modifier keys per keyboard, input sources with each layout's
  drawing, text replacements, dictation, the setup assistant). Seen in the
  box with the compositor directly on vkms and `mouse-lab`'s simulated
  keyboard: Control+Space changes between two sources, a modifier set for one
  keyboard by `vendor:product` changes only that keyboard, and a source added
  in Settings reaches the keymap. Not seen on hardware: the keyboard
  backlight card, the Touch Bar button, fn alone changing the source on an
  Apple keyboard, two real keyboards. The keyboard light's turn-off time,
  its turning off with the display and the low-light setting were seen on
  vkms with `keyboard-lab`'s stand-ins for logind, iio-sensor-proxy and a
  `kbd_backlight` folder; no real light or sensor has been tried, and the
  light coming back was seen after a wake from sleep, not after a key.
  BarrierKit's apps follow Keyboard navigation and text replacements; seen in
  Settings nested in the box: off, Tab skips the pane's controls for the search
  field, on (with Control+F7) it reaches the sliders, and «omw» and a space
  became the stored text in a text field. Not tried with a screen reader.
  Control+F1 to F8 and Control+Return move the keyboard focus. Seen nested in
  the box, light and dark: the menu bar with menus of BarrierKit, GTK and Qt
  apps, in full screen and with two displays, the status items and the clock,
  the next window among the three toolkits, Settings' toolbar, Fushi's view
  options as the floating window, a text field's contextual menu, and
  Control+F1 off and on; while locked and while a shortcut is recorded they do
  nothing. The lit title is the focused element on AT-SPI. Not tried: an actual
  screen reader, a game that keeps the keyboard, two floating windows at once.
  Other apps get text replacements from the compositor through text-input-v3:
  seen nested in the box in GTK 4 (gtk4-demo), GTK 3 (Mousepad) and Qt 6
  (qt6ct), each with its Undo, and untouched in a password field, foot and
  Settings; a text with an accent is replaced too. Not tried with fcitx5 or
  IBus, nor in a browser. Smithay hands the surrounding text only to an input
  method, so `text_replacements.rs` reads the requests in its own `Dispatch`;
  an accessor in Smithay would remove it.
  Touch Bar shows writes `hid-appletb-kbd`'s `mode` through a udev rule; seen
  with a stand-in folder, never on a Mac with a Touch Bar, nor the rule itself.
  Stored, not applied, each with its reason in
  [Keyboard](docs/settings/keyboard.md#stored-not-applied-yet): keyboard
  navigation in GTK and Qt apps (no freedesktop setting reaches them),
  Control+F5 and Control+Return in those apps (nothing asks them to move their
  focus), the typing options (they start on and would change what every
  BarrierKit app types), the keyboard type (Linux's keyboard model does not
  change the keymap), fn for emoji (no character viewer), App Shortcuts and
  the macOS shortcuts of features Malaysia lacks.
  Layout names come from xkeyboard-config in English, and the own language is
  put first only where the system's locale service answers.
- Dictation: `malaysia-dictation` recognizes speech on the computer with
  sherpa-onnx and NVIDIA Nemotron 3.5, and the compositor writes the text
  through text-input-v3, see [Keyboard](docs/settings/keyboard.md#dictation).
  Seen nested in the box with recorded voices, made by a computer, played into a
  simulated microphone: Spanish and English with their accents in GTK 3
  (Mousepad), GTK 4 (gtk4-demo), Qt 6 (qt6ct) and Settings' search field;
  nothing written in a password field, on the lock screen or without a field;
  Control twice, fn twice and Command twice start and stop it, and Control+C
  does not; Escape, a click and another window end it; the program killed half
  way leaves the desktop working. With Dictation off, its shortcut asks whether
  to turn it on, and with no microphone it says so. In Haibara's search it was seen with a recorded
  sentence and a stand-in microphone. Both alerts were measured
  against macOS 27 and seen in light and dark: Not Now, Escape, Don't Ask Again,
  OK with and without the model, and the way to Settings. After Return the
  microphone sign and the text are on the new line (Mousepad). The download was
  tried against a local server: complete, cancelled, cut short, with one byte
  changed, without network and without disk space. The model loads in about 1
  second, or in 6.5 seconds when it is not yet in the disk cache. Not tried: a
  real voice or microphone, noise, an Intel or AMD processor, a session directly
  on a display, a browser or Electron app, fcitx5 or IBus, a computer with less
  than 6 GB of memory. In a Qt 6 field narrower than its text, the microphone
  sign was drawn to the right of the caret. The model sometimes mistakes a word
  («y» for «en»).
- Mouse: Malaysia's own proposal. The pane lists each mouse; its page has
  a drawing whose numbers match the rows (tilt and thumb wheel, and their rows, only on mice that have them),
  Buttons, Wheel, Test and, for mice that can change them, Speed and Lights, and Forget This Mouse… asks before it clears them; each button
  takes an action for every app or for one app (choosing another action hides
  Open an App…'s list), applied by the compositor
  before the app sees the press (`org.malaysia.Mouse1` lets Settings hear the
  mouse). Seen in the box with the compositor directly on vkms and
  `mouse-lab`'s simulated mice (3 buttons; 5 with tilt and fine wheel; a
  Bluetooth one with BTN_TASK; a role-playing one whose side keys come from a
  second, keyboard interface): every mouse listed and the tablet left out, the
  Test tab hearing BTN_SIDE, BTN_EXTRA, KEY_3 and the wheel, the side keys
  joined to their mouse as Side button 1 to 12, Show Desktop run from a side
  button set in Settings and from a side key set for Settings alone. Not seen
  on hardware: a real role-playing mouse, tilt and thumb wheels, the
  Bluetooth battery. Logitech mice that speak HID++ 2.0 take the speed level
  in use, report rate, free spin and lights through hidraw, and the page shows
  only what each mouse can change. They are also asked their name, type,
  buttons and thumb wheel, so the list, drawing and count show the buttons the
  mouse confirms; behind a receiver (a `hid-logitech-dj` child, or a Bolt
  receiver, which Linux 7.4 leaves to hid-generic) the 16 buttons and
  horizontal wheel the receiver declares are not used, and a Bolt's mouse is
  found in its slot. A trackball (HID++ type, or «trackball» in the name the
  mouse gives) and a vertical mouse («vertical» in that name) have drawings of
  their own; a mouse not recognized gets a plain, symmetric one with only the
  buttons it confirms, and the page counts the buttons that have no place on
  the drawing (back nearer the palm, forward nearer the tip, from Logitech's
  G502 guides; the MX guides name both buttons together); a pressed button on them was seen in a Skia render, not in a
  live window, since the nested desk hears no presses. Checked with `mouse-lab hidpp-check`'s simulated G502,
  MX Master, MX Anywhere over Bluetooth, a Bolt-style receiver, a receiver
  with a 3-button mouse, a vertical mouse, a trackball, another brand and a mouse that never answers, all
  through `/dev/uhid`; not with a real mouse, a real receiver, Bluetooth mice
  taken by `hid-logitech-hidpp`, or two mice on one Bolt receiver. Newer Logitech
  mice take DPI (0x2202), report rate (0x8061) and RGB Effects (0x8071), whose
  facts come from libratbag, Solaar and OpenLogi, not from Logitech. **Not tried
  on a real mouse:** those three, and Save on the mouse, which writes the speed
  levels its own button cycles and the report rate in its onboard profile
  (0x8100, formats 1 to 5 only; off unless chosen; the old profile is kept and
  can be put back). Other makers go through libratbag's `ratbagd` when it is
  installed, seen only with a stand-in of its service. Missing: saving on mice
  with newer profile formats (6, 7 and 10), Logitech mice older than HID++ 2.0,
  and Razer, which needs OpenRazer.
- Lock Screen, Password and Users: a fingerprint is enrolled but does not unlock,
  automatic login needs GDM or LightDM, and Never does not stop the lock before
  sleep.
- Time limits of a user: only the user's own compositor counts and locks, so
  someone who opens a text session or deletes `time-used.toml` gets past the daily
  limit; the limit itself they cannot change. A count they make unreadable or
  unwritable locks the screen; that was seen in tests only. An administrator has
  no limits.
- Users & Groups has no guest user, since only LightDM offers one and
  AccountsService cannot turn it on, and no sharing-only accounts. A password
  reset leaves that user's login keyring on the old one. Advanced Options only
  changes the shell: AccountsService changes neither the ID nor the group, and
  its new account name or home folder can break the session. On NixOS, every
  activation, boot included, writes again the full name, the login shell and
  the home folder of a user declared in `users.users`; with
  `users.mutableUsers` off it also resets the password and removes the users
  that are not declared, and there Settings says that the accounts are fixed and
  has no Add User…. The picture stays. Settings does not say that the name, the
  shell and the home folder go back.
- The picture picker has no Memoji, which are Apple's: its characters are flat
  pictures, so their heads tilt but do not turn, a character cannot be made to
  look like a person, and there are no stickers and no poses with hands. The
  three tabs are measured on macOS 27.3, which has 29 poses: the 17 with tears,
  hearts, stars or clouds are missing. Google has not said which license its 3D
  images carry; they are used under the stricter of the two its repository
  names, the OFL. There are no HEIC photos,
  which Skia does not read. Its camera is the first that gives MJPEG or YUYV
  through V4L2: there is no choice between two, and the ones that only
  libcamera drives, such as Intel's IPU6, do not show. `~/.face` is written
  only for your own account and only when the picture is set here, and an old
  `~/.face.icon` in another user's home still hides the new picture in SDDM.
  The login screens were read in their code, not run. Dropping a file on the
  picker's preview has not been seen, nor the camera with real frames.
- Privacy: no microphone permission, which the portal does not keep, and no
  automatic time zone. An app outside a sandbox that asks for the location
  through the desktop portal gets it whenever Location Services is on.
- General on NixOS: the computer's name and the region are declared in the
  system's configuration, so hostnamed and localed refuse the change and the
  page says why; the time zone and the clock do change. Seen in the session
  machine.
- Your Account: an iPhone or iPad is listed only when UPower reports it, and its
  row opens Fushi, not the device in it. Family opens Users & Groups; it has no
  page of its own with the time used today. The session language is kept in AccountsService and applies
  only if the login screen uses it.
- Previous System Versions tells how many there are, not their size, which Nix
  knows only after deleting. Clean Up… was tried with stand-ins, never on a real
  NixOS.
- Internet Accounts: the sign-in to Microsoft 365 was tested with stand-ins for
  the browser, Microsoft and GNOME Online Accounts, not with a real account.
  iCloud and Nextcloud were accepted by the real GNOME Online Accounts against
  servers made for the test, not Apple's. Google was simulated from its button to
  the added account. Not verified, for lack of real accounts: that Apple accepts
  the app password, GNOME's window of Google with a person in it, the space that
  Gmail tells, and the counts of Microsoft Graph.
- OneDrive files: GVfs's patch was tested against a stand-in for Microsoft's
  server, not with a real account.
- Software Update checks, prepares, installs and goes back on NixOS, and
  updates Flatpak and Snap apps. It was seen in the box with stand-ins for
  `nix`, `flatpak` and `snap`, and has not yet run against a real NixOS update,
  Flatpak or snapd. On Debian, Fedora and Arch, in files of their own, it checks
  and installs with their package manager; only the reading of its answers was
  tested, and Malaysia has no package there. Update Tonight's units ran on
  a real systemd in a container, with stand-ins for the locked session, the boot
  menu and the restart; the daily update of Flatpak apps and Snap's hold ran only
  in tests. A night whose install failed is tried once and Settings says why. Not
  verified: a Snap app's window joining its pinned Dock icon. Missing: flake inputs that are not on GitHub are
  not checked; `-small` channels are taken for the full ones; after going back, a
  newer Malaysia may not be offered until its branch changes.
- Graphics: the figures, what holds the card back, its connection, the drivers'
  names, the card modes (AMD through hwmon, NVIDIA through `nvidia-smi`, until a
  restart) and the crash dump are not verified on AMD, Intel or NVIDIA hardware,
  nor with a hybrid laptop's card asleep. The fan is not changed: nothing can
  promise its return to automatic, so its menu exists only in
  [a simulation](docs/graphics.md#the-fan-is-only-simulated). Several cards were
  seen simulated in the box, where three test apps opened from the Dock were each
  told the card chosen for it: no game has yet run on that card, and no real
  external card was connected. Between two
  NVIDIA cards, OpenGL games always use the first.
- Game Mode: no skipping of color filters for direct scanout. Fast response,
  which shows torn frames, is ready in Settings and hidden: its row waits for a
  display whose offer has `fast-response`, and the compositor never writes it.
  Smithay lacks `wp_tearing_control_v1`
  ([1325](https://github.com/Smithay/smithay/pull/1325)) and the flip that does not
  wait for the refresh ([1948](https://github.com/Smithay/smithay/pull/1948),
  [2276](https://github.com/Smithay/smithay/pull/2276)). With them, the compositor
  has to offer it where the driver has `DRM_CAP_ATOMIC_ASYNC_PAGE_FLIP`, and flip
  that way for the game in front. Until then Vertical sync off gives whole frames
  without waiting (`mailbox`), not torn ones. Tell the television was
  seen to mark a simulated connector while a game is open and to clear it after: no
  television was seen to answer. The limit on battery was seen with a simulated
  battery, 30 frames a second without power and about 60 with it, not on a laptop. The frame limit,
  scaling, sharpness and figures were seen with a test program nested, not with a
  real game or on a real GPU. An X11 game was seen with a test program that says
  it is a Steam game: the priority goes to it, not to `xwayland-satellite`. One
  that registers with GameMode by itself was not tried. Turning Game Mode off in the middle of a game was
  seen nested with a terminal as the game: its sharpening leaves at once. The
  scaling leaving was not seen. Instant replay encodes in software where the driver
  has no VA-API encoder, as NVIDIA's. Its display, the stop item, a failed save,
  an unplugged display and a lock were seen with a stand-in game nested in the
  box; that it starts again after an unlock was not seen, as the box cannot
  unlock.
- BarrierKit has no trackpad or at sign symbol, and the Mouse tile does not
  take its mouse yet: those tiles take the nearest one.
- Layout: the window, sidebar, search field, rows, cards and bar follow
  macOS 27.2's in dark at 1x; the font is not SF Pro, there are no help (?)
  buttons, no Obtain details links and no device pictures, and light mode and
  the active window were not measured. The search field's glass does not take
  light from the rows scrolled behind it, as macOS's does near its foot, and
  in light it is about 10 levels lighter; the line under it under Reduce
  Transparency is measured in dark only. The green button zooms only the
  height. On one Mac, macOS 27.2.1 reported a `visibleFrame` that still left
  out the Dock's height with auto-hide on; Malaysia follows Apple's documented
  small boundary area instead.
- Wi‑Fi: no question before joining a phone's hotspot.
- VPN: forms only for OpenVPN, IKEv2, L2TP, Cisco IPsec and OpenConnect; the
  other plugins connect and are removed, and are edited with their own tool.
  A WireGuard key pair is not made here. The tunnels of Mullvad, NordVPN and
  others were tried only against `crates/services/examples/network.rs`.
- Network: [what macOS has and Malaysia leaves out](docs/network.md#not-on-linux-or-left-out);
  no bridge or bond is made here, only shown.
- Sheets of Settings with a password field: Return does not press the default
  button, because BarrierKit's `SheetButtons` gives it no shortcut.
- Energy and Battery: checked only against `crates/services/examples/power.rs`,
  a stand-in for UPower, power-profiles-daemon, UDisks2, NetworkManager and
  logind. The menu bar's battery was seen there in every state, in light and dark at
  2x. Not tried: a real battery, charge limit, disk, network card or sleep.
  History covers seven days, what UPower keeps, not macOS's ten. Not offered:
  Start up after a power failure (each firmware does it its own way),
  Optimized Charging, automatic graphics switching, HDR video, Power Nap, energy
  by app, waking over Wi‑Fi, the help (?) button, and what happens when the
  battery runs out, which is UPower's `CriticalPowerAction` and needs root.
  Sound over Bluetooth does not hold off automatic sleep.
- Accessibility holds only Vision › Zoom, Display and Motion, Physical and
  Motor › Keyboard and Pointer Control, General › Shortcut, and Apps from Other
  Environments › freedesktop Options, laid out from Apple's macOS 26 guide, not
  measured on macOS. Menu bar size Large sets the menus' titles and the clock
  at 15 points in a bar of the same height; status item labels keep their size.
  Invert colors is macOS's Classic mode; Smart is not offered, because it
  leaves pictures, video and dark apps as they are, and a compositor gets each
  window as one finished picture: only the app knows where its photos are, and
  Wayland's content type marks whole surfaces. Not offered: Dim flashing
  lights, Auto-play animated images (nothing plays them) and Vehicle Motion
  Cues. Zoom has the full screen style only: no Split Screen or
  Picture-in-Picture, no other modifier than Control, no trackpad gesture, no
  image smoothing choice, no following of the keyboard focus, and the picture
  always moves with the pointer. Its step, its range of 1 to 20 and its first
  zoom of 2 are choices, not measured on a Mac. Sticky Keys has no beep and no
  choice of the tiles' corner, Slow Keys has no key click sounds, and the
  delay's range, the second allowed between two of the five presses and the
  tiles' look are choices, not measured. Pointer Control has Mouse Keys only:
  no double-click speed, no spring-loading, no ignoring of the trackpad, and no
  other pointer or head control; the speeds, delays and first step are choices,
  not measured. The accessibility shortcut has no triple press of Touch ID,
  speaks no items, has no menu bar item and does nothing while the screen is
  locked; its window was laid out without a capture of the Mac's, so which
  group holds each feature is a choice, it has no Hearing group because Malaysia
  has none of its features. In the box the first click outside closes it.
  Display
  contrast has no measured macOS curve; its maximum of 2 is a choice.
- Menus: no Hide, Hide Others, Show All or Services on Linux (BarrierKit).

### Search

- Haibara: Settings' sub-panes among the actions, and the journal under the
  app's id for apps opened from Haibara or the Dock, are not seen in a
  session. The idle delay before the browse buttons show (3 s), how they
  come in and the selection's move between rows were not in the Mac
  recordings and are estimated; the keyboard selection's #678cf6 was measured
  with the blue accent only, so other accents keep their own color; typing
  right after Escape leaves a view can be lost while the field takes the
  focus back; no drag of a result out of the list; Actions lists only the
  toggles, logind's actions, the Settings
  panes and the apps' `[Desktop Action]`s, with no suggestions, quick keys,
  parameters or app intents, and its English titles were not read on a Mac;
  Clipboard has no history, by design until opted in; the file icons come
  from a short extension table, not the MIME database; the last row hands
  Fushi a `.savedSearch` that Fushi only selects; no GNOME `SearchProvider2`
  or KDE `krunner1` results or network results.
- Haibara's glass is macOS 27's in tone within about 5 levels at both ends of
  the Liquid Glass slider in dark and at the tinted end in light, by
  calculation. The light clear end has no gray ramp of the Mac to compare; the
  blur between the ends is a straight line, not measured. The caret takes the
  text's color: the Mac's is white in dark, and gray in the only light capture,
  which may be a step of its blink. The light fill of the filter chips is a
  lower bound, read over a nearly white panel.
- Agents: `malaysia-mcp` keeps no activity log and serves no MCP resources.
  The alert shows every declared argument as JSON, each cut at 120
  characters, one alert at a time; a tool that asks first refuses an argument
  it does not declare. A call whose click lands on System Settings answers as
  done and the next one reports it; all of System Settings is out of an
  agent's reach, not only its Assistant pane. A process of the same user outside a sandbox can
  still write `privacy.domain` or bind the virtual pointer and keyboard.
  The alert asks per call or always, with no «Allow for this session»; the AI
  app's name in it is the one it gives itself. An app's icon is kept as the
  path found the first time. Codex does not follow
  `notifications/tools/list_changed` unless its `mcp_tool_list_changed`
  feature is on. BarrierKit apps give no text through AT-SPI (`get_text` reads
  the placeholder), no `EditableText` (`set_text` refuses) and `type_text`
  does not reach their fields (`press_keys` does); the menu bar and other
  layer surfaces are not on the accessibility bus, and Settings' window has no
  accessible title. Chromium and Electron read the accessibility switch only
  when they start. Settings › Assistant has no built-in assistant yet; it
  connects AI apps only when the
  Assistant is turned on there or one is switched on, not when one is
  installed later or when Greetings turns it on; an opencode.jsonc with
  comments is not edited and shows that the connection failed; it does not
  find apps installed as Flatpaks or Claude Desktop, whose Linux configuration
  path is not published; Gemini CLI's and Codex's connection were read from
  their source, not run.
- A query holds at most 10 000 rows, the ones with the shortest names, not
  the most relevant.
- Contents are matched word by word: a pattern with a space, such as a
  phrase, matches no document.
- A live query runs again in full after each change the index applies, at
  most four times a second, and keeps its rows in memory.
- A predicate without a plain name comparison at its top, such as an `||` of
  names, reads every name: 40 to 60 ms over 115,000 names in the box, against
  under 1 ms to 20 ms with one.
- Folders excluded while the service is not running stay in the saved index
  until they change or `Rebuild` runs.
- `/nix` is left out only below a root that is the whole disk: a store that
  is its own mount is still read when a folder inside it is asked for, and a
  `/nix` indexed before stays in the saved index until `/` changes or
  `Rebuild` runs.
- The fanotify, inotify and `/.flatpak-info` checks need a Linux kernel; the
  `vm.sh` box has one, macOS never runs the service.

## Not verified

Unless an item says otherwise, a step was checked nested, in the `vm.sh` box
on llvmpipe at scale 1 or on the laptop, and **not** directly on a real
display, on a hardware GPU (frame time included), at scale 2 or a fractional
scale, on a rotated output, or in the NixOS machine check.

- The tools protocol was checked nested on the laptop with a throwaway
  provider, Haibara and the compositor: listing, calls, `ToolsChanged`,
  provider files coming and going, the per-app switch, `agent-control` off
  (core tools only, no service started, Haibara refusing a direct `busctl`
  call), and the alert: Enter and Escape refuse, Allow is
  reached with Tab, and it closes when `malaysia-mcp` exits. `claude mcp list`
  reports the server connected; a model calling the tools through Claude
  Code, Codex or Gemini CLI was not run, nor Haibara's `run_action` beyond
  Dark Mode.
  `malaysia-mcp` started without the session's environment was checked in
  the box with a stand-in for systemd's user manager, and its answers when an
  app or the session bus is missing on a private bus; over SSH, under a real
  systemd user session and on the laptop it was not run.
- The compositor's [tools](docs/ai-tools.md) were tried nested with
  `busctl`, all but `move_window` to another desktop Space, which needs a
  second desktop that no tool creates. The Settings tools were tried nested
  against `malaysia-prefsd` alone: a change reached the `Changed` signal, but
  no running shell was watched applying it. The shell's tools were tried
  nested with the system bus and PulseAudio faked, so `set_service` and Low
  Power Mode were tried only to their errors; their read side was tried
  against the real buses, where the volume read nothing because `pactl` is not
  installed. The System tools were tried nested against fakes of logind,
  UPower, power-profiles-daemon, UDisks2, systemd, an MPRIS player and
  `pactl`, and their read side against the real buses; NetworkManager's and
  BlueZ's changes were tried only to their errors.
- `malaysia-darling` was checked on 2026-12-25 in the Mac's podman machine
  with Darling's arm64 nightly of 2026-12-21. Darling ran in an Ubuntu 26.04
  container of its own that shared the `vm.sh` box's process table and the
  desk's Wayland and D-Bus sockets, and a lab script stood in for `darling`
  in the box. System Preferences and TextEdit, which Darling ships, opened
  from Haibara, from the Dock and with a file through `malaysia-darling
  open`, with the compositor's frame, their menus in the menu bar and their
  icons in the Dock. TextEdit's app menu showed each standard item once, and
  Force Quit ended TextEdit and left System Preferences running; for that
  the desk ran with the same privileges as the lab's Darling, since Force
  Quit reads the environment of a process to know it is of this session. Not
  verified: Darling installed beside Malaysia on one system, where its
  processes must let the shell read that environment, an x86_64 computer, an
  app built only for Intel, an app Darling does not ship, and `.dmg` or
  `.pkg` files.
- Wi‑Fi, Bluetooth, Network and VPN were driven on 2026-12-26 nested in the
  `vm.sh` box, in light and dark and in English and Spanish, against the
  [simulated services](docs/network.md#try-it-without-a-network): joining with a
  wrong and a right password, WPA3, the hotspot, the offer of a near network,
  the three kinds of pairing code, each action on a service, the firewall, and
  adding, connecting and deleting a VPN. Not verified: real NetworkManager,
  BlueZ and firewalld, a real VPN plugin, importing a file (`nmcli` is not in
  the box), an enterprise network joined to the end, a password kept in the
  keyring and the Connect button of the offer.
- Checked only in part on 2026-12-31, in the `vm.sh` box:
  - **Notifications:** what a Flatpak app reaches was tried through
    `xdg-dbus-proxy` 0.1.9 with a test client, not with an installed Flatpak app.
    Opening Notification Center while an answer is being written on a banner
    loses the text.
  - **Agent input:** an AI app that may press keys cannot run Log Out Now or
    Ctrl+Alt+Backspace, nor use Option in the shell's menus. The box has no
    logind, so the log out itself was not tried.
  - **Screenshot portal:** an app's interactive request is cancelled when the
    toolbar was already open, when the person presses its keys, or when it does
    not open within five seconds. It was tried with a stand-in for the portal.
  - **Haibara:** the chosen row following its item as files arrive was tested in
    code, not seen on a screen.
  - **Clock:** setting the time was tried in the box's machine; a real suspend and
    a new time zone in a running session were not.
  - **Style sheet of GTK 4:** Import… and Remove were tested on files, not clicked.
  - **Bursts on the system bus:** up to 4096 signals wait while a state is read;
    not seen with a real NetworkManager or BlueZ.
  - **Open files:** at the hard limit, a new connection still ends the session.
- GitHub Actions runs fmt, clippy and the tests on x86_64. The NixOS machine and
  session checks do not run there.
- Settings' title bar under the pointer was driven nested on 2026-12-27, in
  light and dark, at rest, over a button, over the sidebar and in Displays: its
  colors are those of the scrolled form. Not verified: the pace of its fade on
  screen beside the Mac's, with Increase Contrast, and the icons of a real mouse,
  game controller or tablet.

### Hardware and session

- The audit of 2026-12-24: seen nested on the development laptop's AMD GPU
  were the blur drawn with GL calls of its own (about 40 % less compositor
  CPU with a window open, the same pixels), a 10-bit HEVC wallpaper with the
  colors of its 8-bit twin, the wallpaper ending without a crash when the
  compositor dies, `xwayland-satellite` and the lock screen ending at
  SIGTERM and started again, the lock screen refusing the tools' pointer,
  keys, window list and screenshot, banners with markup and entities in
  their text, and the menu bar idle at two wake-ups a second. Not checked:
  all of it directly on DRM and in a release build, the lock field's dimming
  and shake at a wrong password, virtual pointer and keyboard clients while
  locked, the AT-SPI tools while locked and their five-second limit, the
  restart delays of the shell units, the Secret portal, Settings opened from
  the tools when its service has no display, the Haibara and widget fixes,
  the index fixes on a real disk, and an HDR video. From the second round
  of that audit, seen nested: the first X11 client starting
  `xwayland-satellite`, a `ScreenSaver` cookie, a direct call to a tool that
  destroys refused, a screenshot through the tools with everything allowed,
  and `open_settings_pane` opening Settings inside the nested session. Not
  checked: the alert being allowed by a person, an empty password at the
  lock screen, which the pinned BarrierKit now sends, and Fluid Ink's new cost
  directly on DRM. From the third round, seen nested beside a running
  Malaysia session: `dev.sh` leaving that session's display files, settings
  and data as they were and no process behind, the portal's access dialog
  for a picture asked without the toolbar, a request closed five seconds
  after it was made ending without an error, the Dock laid out against
  its surface's real size while a folder's stack closes, and the
  assistant's alert as a glass window that asks for the password, stays
  above a window opened after it and refuses an agent's click, text typed
  in its two fields under another app id, and Fluid Ink on the desktop and
  behind Greetings with no wallpaper chosen. Not checked: a real password
  in that alert, right or wrong, dragging it, the
  lock client being reaped after an unlock, a request closed in the same
  millisecond it is made (its `Close` still finds no object), and whether
  the Dock's glass can show one frame early when its surface shrinks. Seen
  nested: the widgets travelling with their Desktop while Desktops switch
  and into a full-screen Space, and staying still while a window grows to
  full screen. Not checked: that slide on a second display, where the
  widgets stay in place, directly on DRM, or with icons on Fushi's desktop.
  Measured nested at 60 frames a second, an idle Settings window over Fluid
  Ink: 192 wallpaper colors in 14 seconds and four to six redraws every
  second before, one color and no redraw after it opens with the steady
  tint. Not checked: that tint with a shader wallpaper, the change from
  Fluid Ink to a picture, and the watts it saves.
- The login session ran only in the session check, through GDM's automatic
  login on QEMU's virtio GPU. Choosing Malaysia in GDM on a real machine,
  logging out, and whether the GTK portal's icon theme overrides the session's
  `settings.ini` are untested.
- Directly on a display the compositor has run only on vkms and QEMU's
  virtio GPU with software rendering and QEMU's input. A real GPU driver on the
  direct backend, a touchpad and several GPUs are untested. Tap to click,
  natural scrolling and the secondary click are set on each touchpad libinput
  adds (again after a VT switch), but no real touchpad has run them.
- Which path a real cursor takes: Smithay puts a cursor on the hardware plane
  only for an ARGB8888 `wl_shm` buffer at the output's exact scale, uncropped,
  untransformed and small enough; everything else is drawn in the frame.
- An absolute pointer ran only as QEMU's USB tablet.
- Several displays are checked only nested, with the unseen second display of
  `MALAYSIA_NESTED_SECOND_OUTPUT`: the wallpaper and Fushi's desktop show on
  it, the pointer and a dragged window cross onto it, and the window keeps
  redrawing there. Unplugging it with `SIGUSR1` moves the window back to its
  relative place on the main display, and plugging it back in brings back
  the wallpaper and the desktop. Pushing the pointer against the second
  display's bottom edge moves the Dock there and back, and unplugging it
  brings the Dock home. No second real monitor has been lit yet, at start or
  by hotplug, so the lock surface made for a display plugged in while
  locked has not been seen.
- A stored layout was checked nested only, with the unseen display to the
  left or to the right of the window's display and as the main display, and
  with a live edit; the windows stayed on their display when the main
  display changed. EDID names were checked only in a unit test.
- Closed-display mode has not run: no lid was closed or opened under
  Malaysia, so the built-in panel turning off and back on, the move to the
  external display, the sleep on battery or without a display, the 8 s grace
  after unplugging the power or the display, and the check after waking are
  untried.
- The theme's cursors and shake to locate directly on a display, at its
  scale, and on the hardware cursor plane.
- Display filters were checked nested only, through a build whose screenshots
  took the filtered frame: grayscale, Red/Green, Color Tint, invert and a
  contrast of 2, with invert and Red/Green turning each other off. While a
  filter is on, each frame takes a second pass that redraws only the damage,
  and no window goes straight to a plane; the cost on a real GPU, rotated
  displays and the hardware cursor were not measured. The corrections are
  AOSP's daltonizer, whose tritan shift AOSP itself calls arbitrary, and
  were not compared with macOS.
- Ctrl+Alt+Backspace and Ctrl+Alt+F1 to F12 while a panel holds the keyboard
  in Expansion.
- Signals on the direct backend, and a second signal while stopping (by
  calloop's code it ends the process with that signal's status).
- A refused menu grab, a frame lost while paused, a page flip truly never
  reported (the watchdog, which takes a flip not reported in 30 refreshes as
  done, has only fired on late ones). Triple buffering ran only on vkms with
  llvmpipe; a real GPU and its render fence are untested. Adaptive sync, a
  rate change on a real display, the EDID range and the variable
  `wp_presentation` refresh are untested: vkms has no `VRR_ENABLED` and one
  60 Hz mode.
- Render times logged with `malaysia_compositor::frames=debug` have not been
  read on a real display.
- Scroll and the clipboard.
- Scale: checked against mutter's table and a virtual 1600x900 panel at 5/3.
  A client's cursor above scale 1 on the direct backend, GTK 4 and Qt 6 at
  scale are not checked.
- Menus: one GTK 3 app and, nested, one Qt 6 app (FeatherPad). A popup that asks
  to move after it is shown is untested; GTK and Qt nested menus closed parent
  first, or closed while a button is held, are not checked.
- Screen capture: `grim` only nested on the laptop's AMD GPU at scale 1.25.
  Directly on a display, the pointer in the picture and a session that waits
  for damage (a screencast) are untested.
- Screenshots: the Desktop file, the clipboard (`wl-paste`) and the portal's
  `Screenshot` were checked nested by calling the backend on D-Bus, before the
  portal opened the toolbar; the keys themselves only by a unit test, and
  the portal only without xdg-desktop-portal in front. Shift+Super+4's
  outline and its crop were checked from a selection started in code. Nested,
  with virtual keys and pointer: the dim before a drag, the dim around a
  dragged area and the window picked with Space; the crosshair is untested.
- `linux-dmabuf`: only nested on the laptop's AMD GPU. The skip on a software
  GPU and a buffer that fails to import are not checked. The wait for a
  buffer's GPU work before its commit applies is not checked on any GPU.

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
  A title is drawn again on resize only while it is cut short; until the fonts
  load, titles and labels are left out for those frames. The bar of an app
  that states no decoration mode was seen on `weston-simple-shm`, which states
  none as WezTerm does without `TITLE`; WezTerm itself was not run.
- Ctrl+Super+drag inside a window: a real mouse or trackpad, the middle
  button, GTK 4 and Qt windows.
- Full-screen title bar (step 75): the box's VNC drops plain moves, so hovering
  the lights was checked with clicks.

### Automatic tiling

- Seen nested, on llvmpipe, with foot, Fushi, Settings, GTK 3, libadwaita,
  Firefox, mousepad, kcalc, xterm through X11 and a made-up client that refuses
  sizes, answers late or gives no name. Not tried: a Chromium app, a Qt app with
  a bar of its own, an app from Flatpak.
- Trackpad: every swipe with Domains one under another. Only its arithmetic has
  tests.
- Two displays: a window or a tab dragged from one to the other, because the
  nested pointer never leaves the first. Rules, unplugging and plugging back were
  seen.
- On a real GPU: the cost of the frame, and a video under it.

### Stage Manager

- Seen nested, on llvmpipe, with Fushi, Settings, foot, Firefox, mousepad and
  kcalc, on one and two displays, with every kind of layout, in light and dark and
  with Reduce Motion, under a window that fills the screen, in full screen and in
  Split View. Not tried: a video in the strip, a window that changes its picture
  all the time, an X11 app, a game, where a pointer at the edge calls the strip.
- On a real GPU: the cost of a flight with six thumbnails.
- With a screen reader: the welcome window and the menu of a thumbnail.

### Expansion

- Steps 24 to 40 were checked nested at 1 and 5/3 (step 39 at 1 only), plus
  the machine check for steps 25, 29 to 40. Not checked: the strip's spring
  and the drop against a high-speed capture; a client that never takes its
  tile; a title in a script the fonts do not cover; the blurred copy's
  orientation on the DRM backend with something behind the strip; a real
  launcher for `malaysia-expansion`.
- Swipes (step 37): only a uinput touchpad in the machine check. A real
  touchpad, its feel, and a swipe across a VT switch. The release rule is
  gnome-shell's (progress is distance over 300), not measured on macOS.
- Covered only by tests: a click on a window mapped under a still pointer, a
  held window that dies, a flight whose Space closes, a full-screen Space
  opened during a move, libinput failing on a VT return, the protocol toggle
  cancelling a swipe, a swipe's release under Reduce Motion, a drop's flight.
- Private globals: a sandboxed client, App Exposé after its first window
  closes, the close button's pressed color.

### Effects and BarrierKit apps

- Print Center was used with the stand-in printers of
  `crates/services/examples/printers.rs`, and the jobs' first pages also with
  CUPS 2.4.20 on a private socket. Which drawing a real printer gets, how a
  screen reader reads its sidebar, and a first page at scale 2 are not verified.
- BarrierKit at its macOS 27.3 values: the picture chooser's scrolling list
  was seen from Greetings at the largest text size only, since Users & Groups
  needs AccountsService, and neither were the Delete buttons of Users &
  Groups; the usage charts of Graphics were not seen, since a virtual card
  reports no use; the input level of Sound was not seen, since the box has no
  sound server; the fields that say
  Required, Optional, Unchanged or Automatic when empty, passwords among them
  (the network, VPN, Wi-Fi, 802.1X, Bluetooth, account and collection sheets),
  and the earlier systems of Software Update with their number were not seen,
  since the box runs none of those services; the lock screen's cursor at
  BarrierKit's pace, a focus ring closing in and a sheet and an alert fading
  at their new times were not seen, since the capture is slower than they are;
  Text highlight color in a one-line field was read in BarrierKit's code, not
  seen; none of it on a real GPU or at scale 2. Fushi at the rev of the flake,
  on the same BarrierKit, was not built with Nix.
- Materials (steps 47 to 50): the tooltip and the HUD, the inactive solids,
  macOS's 5 % layer, light levels against a macOS capture, a resize, the
  strip's thumbnail of such a window, Expansion's strip and a not-main window
  under Reduce Transparency, the dark wallpaper tint.
- Sidebar edge mask: the top and bottom edges, and the content macOS lets in
  at the divider.
- Wallpaper tint (step 48): a resized window, a video wallpaper, and the
  sidebar material against Finder over a colored wallpaper: it now follows
  `Resolved::tint_part` and the tint strength, not AppKit's measured share.
  The dark toolbar group (back and forward) keeps the measured levels and
  tints the gray they add; it was computed, not seen on screen.
  Fushi got 41, 35, 35 where macOS gives 37, 35, 35 (BarrierKit's model).
  The server-side title bar (foot, dark, tint on) is 47, 44, 42 beside
  Settings' 45, 42, 41, and 38, 38, 38 with the tint off; macOS's Terminal
  bar (41, 41, 42) is within two levels of a neutral one in the VM, so
  whether AppKit tints it is not settled.
- Scroll edge (step 51): leading and trailing edges (unit test only), blur
  width against macOS, the reduced fill with an accent window color,
  Increase Contrast or a tinted app.
- Small and large glass (steps 52, 53): scale 2 and fractional, where the
  half-resolution read and rim rows change; an odd pixel height off llvmpipe;
  a glass taller than the GPU's texture limit, which freezes the frame; the
  path when the shader does not compile; per-capsule blits and four blur
  passes per large glass on a hardware GPU.
- The corners of the capsule panels: seen nested on llvmpipe at scale 1, in
  light and dark, on Now Playing and Activity. Not seen: scale 2 and
  fractional scales, a hardware GPU, and the Printing and recording panels,
  which share the code.
- Popover (step 54): timing against macOS, a flipped popover, Reduce Motion,
  two at once, one opened during a slide or in Expansion.
- Menu and popover edges: in light the sides of a menu are black at 13 %, where
  macOS 27.3 shows 37 to 61 %, with a light line inside the top and bottom; in
  dark the light line of a popover's top and bottom is +16 levels, where a macOS
  virtual machine shows +50. Both wait for values in `ctdesign`. The popover's
  sharp edge beside its arrow was seen in the box at scale 1 only.
- Popup frames (steps 63, 64, 67): the arrow on other edges or near a corner,
  the appear spring from the tip, light, tooltips, a sheet opened as a popup
  (it gets the menu's shadow), the rim rows against Finder.
- Drag and drop (step 56): between two windows or apps, onto a popup, a
  Desktop switch with two Desktops, no data source, the icon on the direct
  backend, a second `start_drag` with the same click, scale above 1.
- Toolbar place (step 57): the curved ends' outline against Finder, a colored
  backdrop, the inspector pane over a black and white edge and its saturation.
- Sheets (step 58): a sheet from a menu, whose parent may not be told it is
  active until the next click. One not-active frame as it opens. A window
  between a sheet and its parent. A parent returning from full screen or a
  split while Expansion is open or its Desktop hidden (mapped over the sheet).
  Two sheets of one parent (only the lower is raised). A sheet over a tiled or
  full-screen parent, GTK and Qt modal dialogs, and a sheet of a sheet. A hint
  that changes on a mapped window, and a parent on another Desktop. The shadow
  on a brighter ground in dark, and a window active without the keyboard in
  BarrierKit.
- Alerts: light, the inspector's fills, the toolbar rim from `ctdesign`, a
  64-point glass.
- Sheet and alert animations (step 77) and an alert with no parent: Reduce
  Motion on screen.
- Appearance fade: seen nested for light to dark and back and for a new
  wallpaper through the portal; not seen for an accent, on a second display,
  with Reduce Motion or on DRM. An app that does not redraw for the new look
  holds the old picture the whole `THEME_FADE_WAIT_MS`, and a second change
  during a fade jumps.

### Shell and wallpaper

- The shell's folders, its orders over D-Bus and the three editors were checked in
  the box, nested at 1440x900 on llvmpipe, in light Spanish, with pictures of
  before and after: Control Center, its editor, the widgets' editor and the lock
  screen's, Escape with a widget, a control and the clock in hand, and every
  order of opening Control Center and the widgets' editor, which are never open
  together. The three galleries offer a piece the same way: a click, Return and a
  drag add it. Delete with a piece in hand removes that one only. A touch screen
  and a screen reader were not tried in any of the three. With the menu bar
  stopped: Force Quit, the log out alert and Ctrl+Super+Q. The print portal starts
  on the first call and refuses a caller that is not the desktop portal. Not
  checked: a real app that prints through it, the systemd units of a NixOS
  session, and Log Out Immediately, which there had no logind to ask.
- Screen Mirroring was checked nested on the laptop, with ferricast 0.1.4 on both
  ends: sent from the pane over AirPlay and Google Cast, stopped from the Control
  Center's card, received over AirPlay after it was accepted, and the pane without
  the service. Checked again in the box between two network namespaces. Google
  Cast stays black behind NixOS's closed firewall while the pane says that it is
  sending. One window cannot be sent, so it is not offered: `offer_to_record`
  lists only the window chosen for a recording. The service, 44 MB when idle,
  starts with the pane or the Control Center, or at login with Receive on, and
  does not end by itself before logout. Not checked: a real TV, phone or Mac,
  Miracast, the sound, the graphics card's path, and the service in a NixOS
  session, whose module was only evaluated.
- Now Playing's waveform was seen in the box with a test rhythm on a null
  sink, from the example player and from Firefox 162, with an orange, a blue,
  a grey and no artwork, in the menu bar, its panel and the lock screen. Only
  stills of the Mac's were measured (six bars 2 points wide, 1 apart, up to
  13 high, the middle ones taller, dots when paused): how fast its bars
  rise and fall, how much shorter the outer ones are and the lightness of
  its tint are estimates. Not tried: real hardware and an output that
  changes while a player plays. The bars still move under Reduce Motion.
- Now Playing's time was compared in the box with Firefox 162 playing a local
  page's audio and video elements and with the example player
  (`crates/shell/examples/mpris.rs`): play and pause, a seek, a rate
  of 2, a player that seeks without `Seeked`, two players and the play key.
  A track that loops in Firefox stays at its end in the panel, because
  Firefox reports the end and sends no signal until it is paused. Not tried:
  a streaming site, a stalled stream and a player with no length. The menu
  bar, the lock screen, the widget and the media keys each remember the
  followed player, so one started while two players are paused can follow
  the other.
- Haibara's Apps view as a grid and as a list, its Other section, and the
  Screenshot app opened from it: seen in the box only, nested at 1280x800, in
  light and dark. The sideways scroll of the categories with a wheel or a
  trackpad is not seen.
- Screenshot toolbar and recording: seen in the box only, nested at 1280x800
  on llvmpipe, in light and dark, with foot. Seen: the three captures, a
  capture saved in Documents, the window alone under another window with and
  without its shadow, the selection's handles, move and new drag, the timer
  and its cancel, the thumbnail and its drag into foot, both Control Center
  controls, the stop item and the privacy pill, a capture to the Clipboard
  pasted three times as one PNG, and recordings of the display
  and of a portion, stopped from the menu bar and from Control Center.
  AVFoundation plays their files with the length recorded (11.9 s of 11.9;
  24.0 s with the test tone of a stand-in `parec`). Not checked: a real microphone, Shift, Option and Space on a selection
  (unit tests only), Other Location, a click on the thumbnail (no portal in the
  box), the portal's `interactive` end to end and a request closed beside
  it, a lock or an unplugged display
  during a recording (they end it; read in the code only), and QuickTime Player's own reading of Opus in MP4.
  With the second nested display, of another size and scale, to the left of
  the main one and above it: the display, a window, a window across both and a
  portion of each saved as they are on the screen, pixel for pixel, a recording
  of each, the timer, Options, Escape, and the display unplugged with the
  toolbar closed and open. Not checked there: two real monitors, more than two
  displays, a mirrored one, and the display that was plugged in first unplugged.
- Screenshot toolbar's look: measured on macOS 27 in a virtual machine, in
  the light appearance only, to a point either way: the bar's height,
  corners, gaps, highlight and button, its three widths and fixed left edge, its
  gray over a dark rock and over light sand, the label over a tool,
  the dim, dashes and handles of a selection, the Options menu's sections
  and checkmarks, and the thumbnail's size, frame, place and fade. Not
  measured, and set by eye or from Apple's own description: all of it in the
  dark appearance; the menu while a record tool is chosen; how long each
  motion takes
  (the highlight's fade, the bar's resize, the thumbnail's fade and slide);
  how the bar opens and closes, which here has no motion; the countdown; the
  window mode's tint and pointer; the size readout; the thumbnail's shadow
  beyond a rough fit, a thumbnail taller than wide, and its way out, which
  was not seen; how long the pointer rests before a tool's label, here the one
  second of BarrierKit's help tags; and whether the close button and Options
  have a label, here they have none. The label and the gray
  were seen in the box, in light: the gray is 195 over the sand and 151 over the
  rock, where macOS has 192 and 147. The compositor's glass, the Dock's, still
  draws a light line of one point along the bar's top and bottom, about 20
  levels over the gray, and shows the screen in soft patches; macOS has neither.
  The symbols are Malaysia's own and the menu bar item is from memory of macOS. A recording that fails was seen with stand-ins for the
  recorder, one that writes and exits 28 and one that exits 1 with nothing
  written; a disk truly full was not tried.
- Recording cost: measured only in the box, on llvmpipe, in a debug build
  with a terminal printing without pause, two windows of 15 s each: 33.9 and
  47.2 frames a second without recording, 15.1 and 28.4 while recording at
  1280x800 (mean draw 19.1 and 12.2 ms against 52.1 and 24.0 ms). The
  recorder itself took 5 to 17 % of one core and 60 MB. So here a recording
  about halves the compositor's frames, because each recorded picture is
  drawn a second time and read back; on a real GPU it is not measured.
- Recording on the GPU: never run on a real graphics card. In the box, straight
  on its virtual card at 1024x768, with a terminal printing without pause, a
  lab build took dmabufs of that card and a stand-in VA-API driver that checks
  what it is given and writes real H.264: the display and a portion were
  recorded for 9 s each, AVFoundation read every picture and the portion was
  the right one. An encoder that refuses the trial picture went back to
  software and said why, and so did the normal build, which finds no GPU there.
  Software recording of the display costs about what it did, in windows of
  8 s: the compositor goes from 42 to 83 % of one core and the recorder takes
  12 to 15 % (two runs), against 40 to 75 % and 17 % before (one run). Not
  checked: Intel and AMD drivers, tiled
  modifiers, a display drawn by another card than the encoder's, a rotated
  display and the time the CPU gets back.
- The app switcher, the key above Tab, Super+H, Alt+Super+H and Super+Q: seen
  in the box only, nested at 1280x800 on llvmpipe, with foot, Mousepad,
  Galculator and Fushi. Not compared with a Mac: the panel's look and sizes, the 150 ms
  before it shows, and what macOS does when Command is released on an app just
  hidden with H. Not seen: a second display, a list long enough to shrink the
  icons, a real GPU, a layout where the key above Tab types another character,
  and a real session where logind locks.
- The polkit agent: seen nested only, against a fake polkit on a private
  system bus and a fake helper bound over `/run/polkit/agent-helper.socket`
  in a private mount namespace: it registers for the session, a wrong
  password shakes the alert and says so, a right one answers polkit, and
  Cancel, Escape and `CancelAuthentication` answer `Cancelled`. It has not
  yet registered with the real polkit nor talked to the real helper, nor
  registered again after a polkitd restart. Its dialog as the glass window
  of the assistant's alert was seen nested with a request written by hand,
  an agent's click on it refused; no password was typed in it and the fake
  polkit was not run again.
- `malaysia-accessibility`'s user unit, and Settings opened from the shell
  in a scope of its own, have not run under a systemd session.
- Agent input and App Control: seen nested on the laptop with `busctl` on
  gtk4-demo (GTK 4.24), KCalc (Qt 6, with the server-side title bar) and
  Settings (BarrierKit): the trees, pressing a button by its id, `set_text`,
  clicks on an element's centre, scrolling, `type_text` in GTK and
  `press_keys` everywhere, the accent halo, the menu bar symbol and its click,
  and taking control back by moving the mouse, pressing Esc twice and turning
  `agent-control` off. Not seen: the release on the lock screen and on a
  power alert, a second display, Chromium, Electron and
  LibreOffice, or the real session with the NixOS module's accessibility bus.
  One menu bar started at the beginning of a nested session did not show the
  symbol until it was started again.
- Greetings: seen in the box on Malaysia's compositor nested in a headless
  sway, at the demo's first start and with `--preview`, in light and dark, in
  Spanish and English and with a larger text size. Every screen was set next
  to its macOS 27 capture at 1920×1200: card, titles, columns, buttons and the
  Terms, Liquid Glass and Welcome layouts match to a few points. Joining a Wi‑Fi network
  and the start from `malaysia-session.target`, with the Dock and
  the notifications held back by `malaysia-desktop.path` until
  `greetings-done` exists, are not checked: the box has no NetworkManager and
  no systemd session. The time zone list and `SetTimezone`
  are not seen either: the box has no systemd-timedated, so the step shows
  that the time zone cannot be changed. Choose Your Colors was seen at
  1366×768 in light and dark, in both languages, and with a text size of 1.3,
  where its rows scroll; it was not seen on a real GPU.
- Greetings for each person: the four routes were walked in the box with
  `--preview --simulate --as=`, the computer with no account in light and dark,
  both languages and the largest text. Transfer Your Data was seen there with
  an invented Linux, NixOS and Windows disk and an invented iPhone, and the
  window that lists the NixOS lines and the apps with an invented file. The
  first account's service was booted on NixOS arm64 virtual machines, with GDM,
  SDDM, LightDM and greetd as the login screen, with a stand-in that makes
  Greetings' own calls to AccountsService and greetd. Not checked: Greetings
  itself in that boot, the network permission, x86_64, a real computer, another
  distribution, a real disk through UDisks2 and polkit, and a real iPhone.
- Menu bar (steps 61, 62, 65, 66, 70): keyboard in an open menu, hover between
  titles, light, headers, badges and the minimized mark, the 180 ms delay and
  slide timing, clicks through the hidden bar's place, a bar menu kept open in
  full screen, the slide between a Desktop and a Space, Chromium, Firefox and
  LibreOffice.
- Menu bar over full screen (step 74): Reduce Transparency off.
- Notification Center: seen in the box on Malaysia's compositor nested in a
  headless sway, with `notify-send` from three fake apps: banners, the clock's
  click, stacks, Clear All, the `default` action, Do Not Disturb and a click
  beside the panel. Persistent alerts: seen there with `examples/notify.rs` as
  the sender, in light and dark and with Reduce Transparency: banners with 0, 1
  and 3 actions, Options' menu, Reply and its field, a stack of four from one
  app, ×, Clear All and a click to the app, each kept or closed as above, and
  Settings switching an app to Temporary. One panel at a time: seen there with
  Control Center, Sound and a menu, by clicks and over D-Bus, not on two
  displays. Not seen with a real app, or on DRM.
- Settings' panes over real services: seen only in the box, most of them saying
  that their service is missing, or against stand-ins. Not run: sound,
  brightness, printers, a fingerprint reader, AccountsService, GeoClue's agent,
  the portal's permissions, GNOME Online Accounts and GameMode on real hardware.
- Sound Enhancements: seen only in the box, against a PipeWire 1.6.11 and a
  WirePlumber 0.5.19 of its own with a null output. Measured at that output
  with a tone of amplitude 0.1 at 100 Hz, 1 kHz and 10 kHz: off, and on and
  flat, −23.01 dB each; Bass at 6 dB, −17.38, −23.00 and −23.01 dB; Treble at
  6 dB, −23.00, −22.99 and −17.11 dB; off again, −23.01 dB each. With it off
  no engine process runs and the output is the only device. The engine came
  back within 5 s after its process was killed, and after PipeWire was killed
  and started again. On screen, in light and dark, in English and Spanish:
  the row in the Sound pane with its state, the switch, the presets Bass and
  Night with their preamp, a band, Bass and the preamp dragged, a double
  click, Reset, each value read back from the running engine, and the Sound
  pane listing only the real output while the engine ran. Not checked: the
  presets chosen with the arrow keys, real
  speakers or headphones and how it sounds, Bluetooth and a device plugged in
  or out while it runs, suspend and resume, a 5.1 stream or a surround
  output, PipeWire restarted by systemd, the user unit in a NixOS session,
  the page's notice on PulseAudio, its CPU use, and the level check on a
  machine with real audio devices. Its row and page in the Sound panel, from
  the menu bar's Sound item and from Control Center, in light Spanish and
  dark English, against the same engine: the row's state (Off, a preset,
  Custom), the slide to the larger page and back with the chevron and with
  Escape, no slide with Reduce Motion, the switch, a preset, Bass or Treble,
  the preamp and a band dragged and a double click, each read back from the
  engine, and the last row opening the page in Settings. With the keyboard:
  Tab reaches the rows, the chevron and every control, the arrow keys choose
  a preset and move a slider, and the focus goes to the chevron and comes
  back to the row. Not checked: over a wallpaper, and on a real display,
  where the panel's glass and its content may be a frame apart while it
  changes size, as seen in the box. The menu bar's Sound panel in its macOS
  27 layout: seen in the box with the measured positions, in light
  Spanish and dark English; the volume dragged and moved with the arrow keys
  and the left speaker's mute, each read back with `pactl`. Not checked: in
  light next to macOS, which was measured in dark, and the slide caught half
  way after this change. The effects, through the same PipeWire of its own:
  the chain loads `libmalaysia_effects.so`, and Boost, Ambience, Clarity,
  Night Mode, the Cinema and Night presets and a double click, in Settings
  and in the panel, each read back from the engine. Measured at the null
  output with a 1 kHz tone unless said: at rest 0.1 comes out 0.1; Boost at
  150 % raises 0.1 by 3.52 dB, holds 0.8 at 0.8913 (−1.00 dBFS) from its
  first 100 ms and holds 0.95 at 0.9503; with every control at rest 1.0
  leaves at 1.0000 and 0.95 at 0.9501; Boost at 0 % is silence; Night Mode raises 0.01 by 9.0 dB
  and 0.1 by 2.7 dB, lowers 0.8 by 9.4 dB and stops its first peak at
  0.8913; Clarity at 100 % adds nothing at 100 Hz, 0.9 dB at 1 kHz, 4.5 dB
  at 6 kHz and 4.9 dB at 12 kHz to a 0.1 tone; Ambience at 100 % adds
  0.16 dB to a steady 0.1 tone. Not checked: how any of it sounds, the tail
  of Ambience, the plugin's CPU use, and a built package, where crane's
  install step is what puts the plugin in `lib/` beside `bin/`. Volume per
  App, in light Spanish and dark English, with two `pw-play` under different
  names and a second null output: the list follows a player starting and
  stopping; a volume dragged and moved with the arrow keys, read back with
  `pactl`; an app sent to the second output plays there directly while the
  other goes through the engine, and sent back it goes through the engine
  again; Tab reaches each slider and menu and Space opens the menu. Not
  checked: an output chosen in the open menu with the keyboard, which did
  nothing in the box's sway; real apps, their names and icons; an app with
  several streams, which only the parsing test covers; and an app's volume
  and output coming back the next time it plays, which is WirePlumber's own
  stream restore. Its sliders start at the same place with outputs named
  Lab Speakers and Lab, and a long name is cut with an ellipsis. Import, in light Spanish, through the session's own
  FileChooser portal (xdg-desktop-portal with its GTK backend) on the lab's
  bus: a file with a low shelf, a peak and a high shelf was stored as
  written, the engine restarted with those three filters, and a 0.1 tone
  read +2.58, −0.07, −8.98, −3.52, −1.06 and +0.82 dB at 100, 200, 1000,
  2000, 5000 and 10000 Hz, each within 0.01 dB of the formulas in PipeWire's
  `biquad.c`; a file with a 14 dB gain was refused with its message and
  nothing changed; a band moved after an import kept the other filters;
  Reset returned to Flat; the note of a refused file went away when a band
  moved; and, in dark English, a ten-band file at 31, 62,
  125 … 16000 Hz showed on all ten faders while the engine kept 31 and
  62 Hz. Not checked: a file written by Equalizer APO or
  AutoEq themselves, only ones typed by hand in their layout; the same file
  played by Equalizer APO on Windows; and the portal's chooser of a real
  session. Surround Sound, first with made-up responses written in the lab,
  one impulse per ear and each with its own height: without the folder the
  row does not show and Cinema leaves the engine stereo; with it the row is
  the first of Effects, in light Spanish and dark English, and its switch
  restarts the engine with eight inputs and sixteen convolvers; a tone on
  each speaker of a 7.1 stream reached each ear at the height of that
  speaker's response, the two swapped for the speakers on the left, and the
  rear, centre and front right of a 5.1 stream did the same; a stereo stream
  played from the two front speakers alone; a player kept playing through
  the switch; Cinema turned it on and Night off; and the Sound pane still
  listed only the real output. With MIT's four responses in the lab's data
  folder, an impulse on each of the eight speakers of a 7.1 stream came out
  at each ear as that speaker's response in its file, 0.79 times, the louder
  and earlier one at the ear on the speaker's side and the same at both ears
  for the centre and the LFE; and an impulse on both channels of a stereo
  stream as the sum of the front pair, 0.787 at 1 kHz, 0.729 at 100 Hz and
  1.898 at 4 kHz. Not checked: how it sounds, since the lab plays to no one;
  its CPU use; steady tones, which a busy box cut; the row with the
  keyboard; and the package's install line, which no build ran.
- Control Center's corners: seen only in the box, nested at 1280x800 on
  llvmpipe, in dark and light Spanish over a photo: the grid with its 4×1
  sliders, the Sound card with its Sound Enhancements page, Escape back to the
  grid and a click outside closing the panel, Edit Controls with its gallery,
  and the grid and the card under Reduce Transparency. Not seen: the cards of
  Wi‑Fi, Bluetooth, Focus, Display, Battery, Now Playing and Fast User
  Switching, the menu bar's Display and Keyboard Brightness panels and a 2×2
  toggle (the session there had no backend or layout for them), a screen at
  2x and a real GPU.
- The menu bar panels' corner: seen only in the box, nested at 1280x800 on
  llvmpipe, in Spanish: the panels of Sound, Focus and Fast User Switching in
  dark and light, Sound's and the user's solid under Reduce Transparency, Now
  Playing's solid panel there with nothing playing, Control Center with its
  own corner and the system menu with a menu's. Not seen: the panels of
  Wi‑Fi, Bluetooth, Battery, VPN, Display and Keyboard Brightness (no backend
  in that session), Now Playing with a player, Activity's panel, a screen at
  2x and a real GPU.
- Menu bar status items: seen in the box against python-dbusmock's
  NetworkManager, BlueZ, UPower and power-profiles-daemon, a mock MPRIS player,
  a `pactl` stand-in and, in the tray, `malaysia-shell tray-item`: the
  order, 36-point spacing, template ink in dark and light beside a color SVG
  and a pixmap, both buttons, a menu with a checkbox, a disabled item and a
  submenu, `Activate` of an item with no menu, `NewStatus`, `NewIcon`, a quit
  from a menu or a signal, 19 items on a 1000-point bar, and `nm-applet` and
  `blueman` twins hidden beside Wi‑Fi and Bluetooth, and the battery at 5,
  15, 47 and 100 %, charging, in Low Power Mode and with and without its
  percentage, in dark and light. Not against the real
  services, a backlight or a light wallpaper behind the bar. BlueZ's mock
  does not report the connection a click asks for. The tray shows no tooltip,
  draws NeedsAttention as Active and sends `Activate` for the right button
  too.
- Dock icons: Apps, Expansion and Settings fill the icon and foot sits on a
  plate, seen in the box at 2× in light, dark and the dark icon style; the
  plate's rim light follows the continuous corner, checked at 48, 96 and 256
  pixels but not while magnifying on screen. The
  plate under an icon off macOS 27's grid takes its color from the icon
  (foot's is cream), not macOS 27's gray.
- Dark tint borrows dark's Dock and bar values, not measured. The light Dock
  reads #818184 where macOS gives #818181. The Dock's shadow, and whether
  macOS blurs under the plate, are not measured.
- The Dock's clear glass in light and dark is fitted to one 1× capture over
  Sonoma; its rim is shared by both. macOS's dark label is a lighter veil
  (about 40 % black) than Malaysia's, the light label was caught mid-animation,
  and macOS adds its dots and divider to the glass instead of painting them.
- Dock at rest (dots, divider, badge, edge gap, icons centred in the bar):
  measured at tile size 59 on one dark 1× macOS 27 capture and a light and
  dark pair; the divider's and dark dot's colors approximate macOS's
  plus-darker and plus-lighter blend, and a badge was not seen on screen. The
  magnified Dock keeping the icon under the pointer in place was seen with
  the pointer, not with Ctrl+F3's keyboard focus.
- Dock (steps 68, 80, 86): a minimized window's picture in the magnified Dock
  on DRM (seen nested only), light, more apps than fit the width, an `Exec`
  with a spaced file name on screen.
- Minimizing into a Dock on the left or right and the Suck effect: seen
  nested only, not compared with macOS captures.
- Dock magnification scales each tile's picture, drawn once at the magnified
  size, instead of drawing it again at every size; icons between the rest and
  the magnified size are that picture shrunk, not drawn at their own size.
  Measured nested only (10 s pointer sweeps): the Dock's CPU fell from 20–33 %
  to 9–11 % on a first sweep and from 14 % to 10 % with a 500 Hz pointer, the
  compositor's did not change. Not yet measured on the real display.
- Dock menu over a still-moving Dock (a right click while it magnifies or
  slides in): the owner's case was not reproduced in the box; the menu now
  anchors on the icon as drawn and freezes the Dock's motion until it closes.
- Dock menus and labels: a menu's tail and its gap are measured on one 1×
  macOS 27 capture with the Dock at the bottom; a Left Dock was seen in the
  box, not compared with macOS, and a Right Dock and scale 2 were not seen.
  The label's padding and text sizes come from two dark 1× captures (one and
  two lines); in the two-line label its text sits about 2 px lower than
  macOS's, and the light label is not compared with a Mac.
- Dock stacks: the fan's capsules (26 high, 64-point icon tiles, a 56-point
  Open in Fushi button, 64-point rows) are measured on one dark 1× macOS 27
  capture with two rows; its arc (a 3700-point circle, about 1.6° on the
  first row and 1° more per row) is measured on the owner's capture of two
  rows only. A tilted capsule takes pointer input over its whole upright
  surface, a little beyond the tilted glass.
  The fan does not fly out of the tile, the grid takes no arrow keys, the
  list's submenus go one folder deep, and the grid's sub-level and header are
  not compared with a macOS capture.
  Icons were seen with the Malaysia icon theme only; a launcher's icon is
  found by its file name as a desktop id. The grid's cell, icon and row
  sizes are not measured on macOS (no capture); a hovered name in the last
  visible row of a scrolling grid is clipped by the scroll view.
  The pile's three tilted icons and the bare folder tile are not measured on
  macOS. Haibara shows a thumbnail made while it is open from the next search
  on. Thumbnails were seen drawn with a stand-in for `bwrap`, which the box
  cannot run; with the real one the session check only sees the file made.
- The Dock animates on frame callbacks and the compositor arranges a layer
  only when its placement changes: seen nested at 60 Hz in a debug build, not
  at 120 or 144 Hz, not on DRM.
- Key repeat (step 71) on a real keyboard.
- Wallpaper (steps 45, 46, 85): a decode error mid-video, a wallpaper client
  that resizes, more than one display.
- Solar System: seen only in the box, on llvmpipe (software Vulkan) and slower
  than real time: chosen in Settings, its sheet with the preview dragged, a
  place and a palette of two inks in light, custom orbits, an Incursion with its
  notifications from Accept to the collision, the first half of MiH with its
  names, counter and three notifications, and three displays, one with a place
  of its own (on sway, not on Malaysia's compositor). Its drawing takes 4 to 6 ms
  a frame at 1920x1080 on an Apple M4 with Metal, 9 in an Incursion; not measured
  on a Linux GPU, at 4K or in watts. Not checked: real displays, a Desktop with
  its own, the names under the pointer, the arrow keys and VoiceOver in the
  preview, and the end of MiH and of the countdown of eight hours on screen; the
  tests run every event to its end. Its four tabs were used over three virtual
  displays: the natural events and all of them, an event with its own options,
  a display with its own place, colors of one's own and Restore Defaults. The
  lunar eclipse was seen on the desktop, from the Moon. The solar one started,
  but its shadow, and an Incursion and MiH from the Moon, were seen only as
  pictures of the engine on Metal. How often each event comes was not measured.
- Exploring the Solar System and the menu of the animated wallpaper: used nested
  in Malaysia's compositor with one display, and exploring on three of sway,
  with a pointer and keys sent over VNC. Tried: Explore from the menu and from
  the sheet, dragging, flying, scrolling, Esc, the windows and the keyboard back,
  Center, a place and an event from the menu, the ink's menu, the switch of the
  icon and no icon with a color. Not checked: a real mouse, touchpad or display,
  several displays on Malaysia's compositor, a display or a Desktop with its own
  wallpaper, + and −, Shift, the arrow keys, and the menu over Snow, Rain, the
  Black hole or an added shader. On a display with a Solar System of its own,
  nested, Explore and Esc were tried, also when its process starts already asked
  to explore; dragging and flying there were not.
- Fluid Ink: seen only in the box, nested at 1280x800 on llvmpipe (software
  Vulkan), in light and dark, beside captures of the BarrierKit demo: chosen
  in Settings, moving, the four palettes, Swirl at 0 and 1, Play off and
  Reduce Motion holding it still, a color taking its place and its options
  kept; Custom… opening its sheet, Edit… opening it again, its Background and
  Colors picked by clicks in the color panel, + up to six and − back, a light
  and a dark background, the preview going from dots to a still of the new
  colors, another palette and back, and a start with it stored. On a Ryzen 5
  PRO 5650U at 1920x1080 it draws 30 frames a second, two steps of the flow in
  each, and takes the same GPU time as 60 frames did, half
  their processor time and 116 MB of video memory where they took 206 (measured nested); every still looks the same
  as at 60. The glass of the menu bar and the Dock, blurred again
  on each of its frames, took a tenth of a percent more at 60. Seven to
  Three, the first palette, Nanami and Black Flash were seen there too, moving, on
  their warm paper and in their nights, with their stills in Settings. Not checked: its
  30 frames a second directly on DRM, at 120 Hz or with variable refresh, its power use in
  watts, how long a still takes on a real GPU, more than one real display, a
  Desktop with its own wallpaper, its pause under a full-screen window, its
  one frame a second under a zoomed window on DRM (seen only nested), a display much wider or taller than 16:10, a
  drag in the color panel, and Custom's texts in Spanish on screen.
- Store (steps 41, 42): the light scheme over Expansion.
- Appearance portal: seen live in the box with gnome-text-editor (libadwaita
  1.10); not with a Qt or KDE app, `wallpaper_accent` or a custom
  `accent_color`. The GNOME keys were read back nested with `busctl`, not yet
  with a GTK 3 or GTK 4 app.
- Settings › Appearance: seen nested with every shell element: the scheme
  cards, Liquid Glass at 0 and 1 (Dock and menus), the accent, text highlight
  and icon style, and Dark Tint kept through Control Center's Dark Mode. The
  automatic scheme flipped at 15:00 with no file change (the portal sent
  `color-scheme` 1 and `Adwaita-dark`); the screen itself was behind the
  nested idle lock. Not on DRM.
- Search (step 90): the systemd user unit and its limits (the box has no
  systemd user session), the battery rule, a removable or Btrfs volume, a
  real Flatpak app (a bubblewrap root with `/.flatpak-info` was refused).
- Contents (step 92): a document that really crashes the extractor (the
  quarantine was checked in tests only), a kernel without Landlock or
  seccomp, and real Office, OpenDocument and EPUB files (generated ones were
  read). The rule that reads nothing inside a repository, and a full index
  trying again every 15 minutes, are not seen in a running `haibarad`; a
  dependency tree outside any repository still gives the text of its
  documents.
- Idle cost: measured in the box (release build, llvmpipe, nested in a
  headless sway at 1280x800, every shell element, mocked services, no input
  for two minutes). The hidden Haibara drew no frames: before, its search
  field stayed mounted and focused and its caret blink redrew the whole
  screen-sized layer about 9 times a second (compositor 20 % CPU and 424
  wakeups a second, now 0.1 % and 11). `blocking` is held at 1.6.2: its
  1.7.0 keeps idle pool threads and wakes each twice a second (smol-rs/blocking
  issue 83, fixed on master, not released). Not measured on DRM or a real GPU.
- The menu bar's capsules: seen in the box only, nested at 1280x800 on
  llvmpipe, in light and dark, in English and Spanish, with stand-ins: an
  MPRIS player that plays nothing, a `pactl` that lists one recording app,
  `malaysia-record`, and two AI apps that call tools through `malaysia-mcp`.
  Seen: both capsules and their panels, playing and paused, a player with a
  wide artwork, a square one and none, the four kinds of row, each gear
  opening Settings at its page, both capsules leaving the bar when nothing is
  in use and no player is left, and both panels solid under Reduce
  Transparency. The Stop button was pressed by an AI app's own click, and the
  menu bar then called `Release`: a real pointer cannot press it, because
  moving it already takes the control back. Not checked: a real player,
  microphone or AI app, a bar full enough to hide items, and DRM. The sizes,
  gaps and texts were measured on the owner's pictures of macOS 27 in dark;
  the capsule's fills and the dark panel in light come from the Timer capsule
  of a macOS 27 virtual machine. Over a light wallpaper the panel keeps less
  of the color behind it than the Mac's.
- The Timer's capsule and panel, Activity's symbol and the large picture of Fast
  User Switching were seen in the box, in light and dark, the picture as an
  initial only. The timer was measured on two pictures of
  an ended one in a macOS 27 virtual machine, so the orange time while it runs,
  and the time in place of the name in its open panel, are not. There is no pause.
- Recording one window and pausing: seen in the box only, nested at 1280x800
  on llvmpipe, encoded in software, with stand-in windows and a tone in place
  of the microphone. Seen in the frames of the videos: a window moved, covered,
  behind a full screen app, minimized, made larger and smaller, and closed, and
  a translucent one (Settings). With three pauses the video lasts only what was
  recorded and the tone keeps its place against the picture. Not checked: the
  graphics card's path, a window on a second display or moved between two of
  different scale, menus inside the video, X11 apps, a real
  microphone. A window with a sheet was seen pressed on either, in a picture, with
  the key and the toolbar, and in a video, and a GTK dialog larger than its
  window in a picture; not at scale 2, nor a sheet of a sheet.
- The capsules' rim and the wallpaper's shade: the opacities (white 5 % and
  16.5 %, blue 33 %) and the 50 % shade were measured on macOS 27.3 at 1x. Estimated:
  the bar luminance where the rim turns strong (.05, between a weak rim at
  .057 and a strong one at .041), that covering the whole width is what brings
  the shade, and its fade. Only the first display's wallpaper darkens.

## macOS measurements

The measured values are in BarrierKit's
[measurements](https://github.com/ES-MRT/barrierkit/blob/main/docs/research/macos-measurements-2026-11-26.md)
and [Mission Control research](https://github.com/ES-MRT/barrierkit/blob/main/docs/research/macos-mission-control-2026-11-26.md).
