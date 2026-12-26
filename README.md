# Malaysia

Malaysia is a Wayland compositor and desktop written in Rust on
[Smithay](https://github.com/Smithay/smithay), with macOS as its model. It is
being rebuilt from its foundation, one dependency at a time.
[ROADMAP.md](ROADMAP.md) says which step is in progress, what is missing and
what is not verified.

## How Malaysia is put together

Malaysia is a set of separate processes. The compositor keeps the display,
input, capture, the lock and the window effects; every other part is a Wayland
client.

Names follow one rule, after macOS. A generic name carries the `malaysia-`
prefix so it cannot collide in `/usr/bin` (`malaysia-compositor`,
`malaysia-shell`, `malaysia-wallpaper`, `malaysia-settings`,
`malaysia-expansion`); a product name stands alone, as Finder and Spotlight
do (Fushi, Haibara, with its helper `haibara-extract`). A background daemon
that D-Bus or systemd starts ends in `d`, as `cfprefsd` and `mds` do
(`haibarad`, `malaysia-prefsd`). Desktop entries, icons and D-Bus names are
`org.malaysia.<Name>`, such as `org.malaysia.Expansion.desktop`.

| Program | Role |
|---|---|
| `malaysia-compositor` | Runs directly on DRM/KMS (libseat, udev, libinput) or nested in another Wayland session. Serves Desktops, full screen, Split View, Expansion, the window effects, screen capture, the screen lock and the color picking and Screenshot portals. Starts `xwayland-satellite` when the first X11 app connects and, when the session locks, `malaysia-shell lock`. |
| `malaysia-expansion` | Opens or closes Expansion, Malaysia's Mission Control, through `limitless_expansion_v1`. Installed with the desktop entry and icon `org.malaysia.Expansion`. |
| `malaysia-shell menubar` | The [menu bar](#menu-bar), Control Center and the system menu. |
| `malaysia-shell dock` | The [Dock](#dock). |
| `malaysia-shell haibara` | [Haibara](#haibara), Malaysia's Spotlight window. `malaysia-shell haibara --apps` opens its Apps view; the desktop entry `org.malaysia.Apps` runs it. |
| `malaysia-shell switcher` | The [app switcher](#app-switcher). |
| `malaysia-shell media-keys` | Acts on the [volume, brightness and track keys](#keys-and-gestures) and shows their indicator. |
| `malaysia-shell screenshot` | The [Screenshot toolbar](#screenshot-toolbar) and the floating thumbnail. `malaysia-shell screenshot --open` opens the toolbar. |
| `malaysia-record` | The screen recorder the Screenshot toolbar starts: it records a display, or a part of it, into an MP4 file until its capture is stopped. |
| `malaysia-shell notifications` | The [notification server and Notification Center](#notifications). |
| `malaysia-shell widgets` | The [desktop widgets](#widgets). `malaysia-shell widgets --edit` opens their gallery. |
| `malaysia-shell lock` | The [lock screen](#lock-screen). |
| `malaysia-shell about`, `about-app <app-id>`, `force-quit`, `power` | [About, Force Quit and the power alerts](#about-force-quit-and-power). |
| `malaysia-shell print <file> <title>`, `print-center [queue]` | [Printing](#printing): the print dialog and the window with the print jobs. |
| `malaysia-shell auth` | The [authentication agent](#authentication): polkit's agent for the session, which asks for an administrator's password. |
| `malaysia-shell greetings [--preview [--simulate]]` | [Greetings](#greetings), the setup assistant of a user's first login. |
| `malaysia-shell tray-item <case>` | A StatusNotifierItem that tests the menu bar's tray; it runs only when called. |
| `malaysia-settings` | [Settings](#settings). |
| `malaysia-wallpaper` | The [wallpaper](#wallpaper-and-portals) of every Desktop, drawn with `wgpu` on Vulkan, and the Wallpaper portal backend. |
| `malaysia-sound` | The engine of Settings › Sound › Sound Enhancements. While they are on it runs PipeWire's own `filter-chain`, in a `pipewire` process of its own, as a WirePlumber smart filter in front of the selected output, starts it again when it or PipeWire ends, and sends each change with `pw-cli`. The chain is PipeWire's own filters for each channel and then `malaysia-effects`. With Surround Sound on, and its responses, the four files of `data/surround`, installed in `malaysia/surround` of a data folder, the chain takes 7.1 and starts with PipeWire's own `convolver`, twice for each speaker, once to each ear. While they are off it runs nothing. A user unit starts it with the session. |
| `malaysia-effects` | The effects of Sound Enhancements, as the LADSPA plugin `libmalaysia_effects.so` that the engine's `filter-chain` loads from beside `malaysia-sound` or from `../lib`: Clarity, Ambience, Night Mode, Boost and a limiter, in that order, on both channels together. No sample leaves it above −1 dBFS, or above the level it came in with when that was higher, up to 0 dBFS. It adds no delay and allocates nothing while it plays. |
| `malaysia-prefsd` | The [preferences service](#preferences): the one writer of the `.domain` files, the resolved appearance and the Settings portal backend. D-Bus starts it on the first call. With arguments it is the `defaults`-style command line. |
| `malaysia-mcp` | A [Model Context Protocol](https://modelcontextprotocol.io) server on stdin and stdout that an AI app starts. It gathers the tools every app offers over the [tools protocol](#tools-protocol) into one list, adds `list_apps` and `describe_desktop`, and tells the AI app what Malaysia is. |
| `tools` | The crate behind every [tool provider](#tools-for-agents): the `org.malaysia.Tools1` D-Bus object, its tool tables and the MCP results. |
| `malaysia-accessibility` | The [tool provider](#tools-for-agents) that reads and uses other apps through AT-SPI and the compositor's [agent input](#agent-input). D-Bus starts it on the first call, as a user unit that ends with the session. |
| `malaysia-darling` | The bridge to [Darling](https://www.darlinghq.org), which runs [macOS apps](#macos-apps): it reads `.app` bundles, writes their desktop entries and icons, and starts them with `darling open`. |
| `haibarad` | The [search service](#search) behind Haibara. D-Bus starts it on the first call. |
| `haibara-extract` | The sandboxed content extractor that `haibarad` starts. |
| `config` | The crate that holds the desktop's settings, their defaults and how they are read. |
| `design` | The desktop's own design tokens (`tokens.json`): menu bar, Dock, Haibara, notifications, Spaces, Control Center and the window manager's motion. App values stay in `ctdesign`. |
| `shaders` | The crate of every [shader](#shaders): Fluid Ink, the snow, the black hole, the `.frag` files and what they read of the windows, the Dock and the pointer. `malaysia-wallpaper` draws them with its `gpu` feature; Settings draws the preview of the black hole with it too, and that of the snow from the simulation alone. |
| `services` | Hand-written `zbus` proxies to NetworkManager, BlueZ, UPower, power-profiles-daemon and GeoClue, each following its service's signals on a thread of its own, and the equalizer's gain slider and fader; Settings and the menu bar use it. |
| [BarrierKit](https://github.com/ES-MRT/barrierkit) | `ctdesign` (design tokens), `ctappearance` (appearance store), `bk` (client toolkit) and `limitless` (the private protocols between apps and the compositor). |
| Fushi | The file manager, Malaysia's Finder. Its desktop is the only surface allowed on the Bottom layer. |

The code lives in `crates/`, one folder per crate. `settings`
also builds `malaysia-prefsd`, `malaysia-sound` and `malaysia-effects`, and
`tools` also builds `malaysia-mcp` and `malaysia-accessibility`. Inside the compositor each
area has a folder: `backend/`, `config/`, `effects/` (blur in
`effects/blur/`), `protocols/`, `wallpaper/`, `windows/` and `workspaces/`.

### What the compositor does for apps

- **Frames.** Every window gets the macOS corner, outline, inner line and
  shadow, shaded only around the window. Apps that ask for a server-side
  title bar (`xdg-decoration`, or `org_kde_kwin_server_decoration` for GTK 3
  apps with no header bar) get macOS's 32-point bar from `ctdesign`, with
  its buttons in the order and on the side of `button_layout`. GTK 4,
  libadwaita and BarrierKit apps keep their own bar. An app that states no
  decoration mode at all, such as WezTerm without `TITLE` in its
  `window_decorations`, gets the bar too, unless it is a GTK app.
- **Popups.** The compositor draws the outline and shadow of menus and
  popovers, and a popover's arrow. A popover grows from its button with
  macOS's spring. A dismissed menu stays drawn while its app fades it out,
  and a menu its app destroys fades out from its last look over 250 ms, its
  glass still live, unless another menu of its parent replaces it (none with
  Reduce Motion); a popover still closes in one frame.
- **Materials and glass.** A BarrierKit app can ask through
  `limitless_effects_v1` for a material or Liquid Glass behind part of a
  window, a bar, a popup or a Bottom layer surface such as Fushi's desktop;
  each rect of a glass may take its own style (`set_styles`), as Control
  Center's clear modules over its regular gallery.
  An alert's panel is the regular Liquid Glass without the app asking for it,
  live while the alert grows in and fades out, and an opaque fill while its
  app is not in front; a sheet's is always opaque and takes the wallpaper's
  tint as a window does, where macOS leaves it neutral. An alert has a window's
  outer line and a bright inner one, also over a surface that is no window, such as
  Greetings, where it is a popup.
  With Reduce Transparency each region is an opaque fill instead, which keeps
  the wallpaper tint while Tint window background with wallpaper color is on.
  Under a
  menu or a glass popup the compositor reads how light its blurred glass is,
  at most four times a second and without waiting on the GPU, and tells the
  app through `limitless_focus_surface_v1.glass` whenever the ink that suits
  it turns from dark to light or back. With Reduce Transparency it reports
  the opaque fill it draws there instead, a menu's reduced fill or a glass's
  constant color with its wallpaper tint, never what that fill hides. When a
  window gains or loses main, its
  regions fade between
  their two looks over 250 ms (at once with Reduce Motion). A shell
  surface's plates fade with the surface through
  `set_opacity`. A popup's material, frame lines and shadow turn with
  `set_rotation`, as the Dock's fan tilts its names. A held switch or slider
  knob, in a window, a popup or a shell surface, is a clear lens drawn over
  the track with a soft shadow below it (`set_knobs`); a slider's lens is the
  Dock's and a switch's its own.
- **Wallpaper tint.** Through `limitless_focus_manager_v1` the compositor tells
  a BarrierKit app the average color of the wallpaper behind its window,
  following the window as it moves. With `wallpaper_tinting` and Sidebars
  checked, the sidebar material takes that color at the chosen strength, by
  the rule the kit's own sidebar and GTK's follow, and the app shifts its window, toolbar,
  content and form cards one step towards it, as macOS's desktop tinting does.
  Under a wallpaper that keeps moving, Fluid Ink or a shader, the color is the
  wallpaper's stored dominant one for every window, so the windows are not
  redrawn several times a second; three seconds of change in a row count as
  moving, and a second of rest brings the color under each window back.
  The compositor's own title bar on other apps (Qt, foot) takes the same
  toolbar color from the wallpaper behind its window.
- **Sheets, alerts and panels.** A modal child window (`xdg_wm_dialog_v1`) is
  a sheet: it animates in and out and stays centered on its window when its
  size changes. Opened from a menu, it takes the keyboard when the menu
  closes. A BarrierKit panel behaves as `NSPanel`.
- **Minimize.** A minimized window goes into the Dock with the Genie effect,
  bending toward the edge the Dock sits on; `mineffect = "suck"` (not in the
  Dock's menu, as macOS hides it) pours it through a point instead.
- **Appearance changes.** When light or dark, the accent or the wallpaper
  changes, the compositor keeps a picture of every display as it was, its
  materials and glass included, until
  each window and shell surface on screen draws the new look (at most
  `THEME_FADE_WAIT_MS`), then fades the picture out over `DURATION_SLOW_MS`.
  There is no fade with Reduce Motion or while the screen is locked.
- **Display filters.** Settings › Accessibility › Display's Invert colors,
  Display contrast and Color Filters (Grayscale, Red/Green, Green/Red,
  Blue/Yellow and Color Tint, with an Intensity) change every display: the
  compositor draws the frame into a texture of the display's size and then
  through one color matrix in linear light (AOSP's daltonizer for the three
  color-blindness filters), invert and contrast. Invert and a filter that
  shifts hues turn each other off. With every filter off it draws as before.
  Screenshots and screen sharing get the frame without the filters.
- **Zoom.** Settings › Accessibility › Zoom's shortcuts, or Control and the
  wheel, enlarge every display around the pointer, which stays where it is:
  the texture of the display filters is drawn enlarged from the part near the
  pointer. A step is 1.25 times, between the minimum and the maximum zoom,
  and Alt+Super+8 goes back to the last zoom, twice at first. It also works
  while the screen is locked. Screenshots and screen sharing get the frame
  without the zoom, and at a zoom of 1 nothing more is drawn than before.
- **Assisted keys.** Settings › Accessibility › Keyboard's Slow Keys and
  Sticky Keys act on the keys typed by hand, before the shortcuts and the
  apps, never on a virtual keyboard or an agent. A slow key counts once it is
  held for the delay. With Sticky Keys a tapped Shift, Control, Option or
  Command stays down through the next key or click, two taps lock it and a
  third lets it go; held with another key it works as usual. Tiles at the top
  right show the keys held down, inverted when locked, and are hidden while the
  screen is locked and left out of screenshots.
- **Mouse Keys.** Settings › Accessibility › Pointer Control's Mouse Keys move
  the pointer from the number pad, or from 7 8 9, U O and J K L, which then do
  not type: a first step at once and, after the initial delay, steadily up to
  the maximum speed. 5 or I clicks, with Control the secondary button, 0 or M
  holds the button down and the period lets it go. Keys held with Command or
  Option, or with Control other than the click, stay shortcuts, and while the
  screen is locked every key types.
- **Accessibility shortcut.** Alt+Super+F5 and Control Center's Accessibility
  Shortcuts open `malaysia-shell accessibility-shortcuts`, a window with a
  switch for each feature chosen in Settings › Accessibility › Shortcut; with
  one chosen they turn it on or off without the window, and with none they open
  that page. Zoom is the switch of its keyboard shortcuts. The shortcut does
  nothing while the screen is locked.
- **Window motion.** Zoom moves the frame along macOS 27's sine, a tile along
  its overdamped spring, and a closing window fades and shrinks to 98 %; the
  traffic lights' glyphs fade and a pressed light relaxes as AppKit's.
- **Green button.** It enters and leaves full screen in every app, also in the
  ones that draw their own title bar (GTK, libadwaita). There, Option with the
  green button or a double click on the bar zooms the window instead, as on
  macOS, and a window of fixed width, such as Settings, always zooms and never
  enters full screen or Split View. In full screen those windows
  move down with the menu bar, or draw their own bar under it and tell the
  compositor in each frame where it is (`limitless_focus_v1` version 8). The
  menu bar's lower edge stays there, so both move as one piece. GTK 3 and plain
  GTK 4 hide their bar in full screen; while the menu bar is shown Malaysia
  tells them they are maximized, so the bar comes back with its lights. The
  same happens in Split View.
- **Browsers in full screen.** Firefox and the Chromium family keep their tabs
  and address bar, as on macOS, without lights at rest. With the menu bar comes
  Malaysia's own title bar, with the lights, and the tabs move down under it.
  In full screen and Split View that bar never shows the window's title.
  The browser's own lights go because `malaysia-prefsd` publishes an empty
  `button-layout` while a browser fills the screen (`ShowWindowButtons` on
  `org.malaysia.Preferences1`); a GTK app beside it in Split View gets
  Malaysia's title bar too. A video or F11 hides everything, and leaving it
  brings the tabs back.
- **Red button.** Closing an app's last window leaves the app running, as on
  macOS: the window goes off the screen, the Dock keeps its dot, and a click
  there or opening the app in Haibara brings the window back as it was. Quit
  ends the app, which can still ask to save. It holds for apps with an entry
  the Dock can show; a dialog, or one window of several, closes for good. A
  libadwaita app asks the compositor with `close_window` (`limitless_focus_v1`
  version 9); BarrierKit apps follow their own
  `should_terminate_after_last_window_closed`.
- **A dialog blocks only the red button.** While a modal dialog is open over a
  window its red light is grey and does nothing; yellow and green stay lit and
  work, and the dialog minimizes, goes full screen and comes back with its
  window. The compositor does it on its own title bars, the libadwaita fork in
  its header bars, above the dimming, and BarrierKit in its own.
- **Hidden apps nap.** An app whose windows are all closed this way or hidden
  gets the `suspended` state and stops drawing. As App Nap does, it is slowed
  down, never frozen: its systemd unit gets the idle share of the processor,
  what is left when nobody else wants it, and after 30 seconds the kernel takes
  back the memory it does not use, into swap when there is one. An app that is
  playing (MPRIS) is left alone, and showing a window ends the nap at once.
- **Work area.** Windows open, zoom and tile inside the area the menu bar and
  the Dock leave free, as macOS's `visibleFrame`: a Dock keeps its resting
  size (magnification does not count), an auto-hidden Dock keeps only its
  2-point reveal strip. When that area changes, every window gets new
  `configure_bounds`, a zoomed or tiled window refits, and a window that was
  inside it moves or shrinks to stay inside.
- **Tiling by drag.** While a window is dragged with the pointer at the left or
  right edge, a corner or the menu bar, a white outline shows the half, the
  quarter or the whole work area it takes when it is dropped there. With Alt
  held the outline shows a quarter of the display before the edge. Settings ›
  Desktop & Dock turns each of the three off. A tiled window dragged away
  returns to the size it had before. Where two tiles meet, a small handle
  shows under the pointer at the middle of the edge they share: dragging it
  resizes both, and with them every tile on that edge, down to the smallest
  size each allows; anywhere else on the edge only one window is resized.

### Menu bar

The global menu bar shows the focused app's menus, read with
`com.canonical.dbusmenu` from the address the app gives through
`org_kde_kwin_appmenu`, the status items and the clock, which reads as macOS
27's («Mon Dec 14  4:20 PM», «Lun 14 de dic  4:20 pm»). It
starts Fushi through D-Bus and restarts it when it ends. It follows each
service's signals through `services`. It serves
`com.canonical.AppMenu.Registrar`, which Qt's KDE platform theme and Chromium
need before they publish a menu; a window whose app gives no address shows the
menu its process registered there, as Electron does on Wayland (VS Code with
`window.titleBarStyle` set to `native`) when it can load `libdbusmenu-glib`; the chord Electron writes at the end
of a label, as «Open Folder... [Ctrl+K Ctrl+O]», becomes the item's shortcut,
⌃K ⌃O. Menu calls
give up after 500 ms, and a burst of changes is read once, 50 ms after it
starts. A title or submenu sends `AboutToShow` as it opens, so a menu that an
app such as Kate fills only then, marked `children-display` `submenu`, keeps
its title while empty, and an open menu follows the app's changes, GTK's included. When the focus moves to another app,
the bar keeps the last app's titles until the new ones arrive, for at most
400 ms. Left and Right move between the titles, the system
menu included, and the pointer moved along the bar with a menu open opens the
title or status item under it. Holding Alt underlines the letter an item's
label marks with `_`, in GTK and D-Bus menus alike. A GTK app's menus come from its `org.gtk.Menus`
and `org.gtk.Actions` through `gtk_shell1`: its `app.`, `win.` and `unity.`
actions, sections as separators under their label when they have one, checks
and radios from the actions' states,
accelerators as shortcuts, and a click activates the action with an
xdg-activation token; an item hidden
when its action is missing or disabled, or on a macOS menu bar, stays hidden.
When an app's menubar holds two menus with one title, as when
`appmenu-gtk-module` adds a window's `GtkMenuBar` built from the app's own
model, the bar keeps the first. A window that also gives a D-Bus menu address
of its own shows that menu and not the GTK one: `appmenu-gtk-module` gives
Firefox's window an empty GTK menubar, and Firefox publishes its real menus
through `org_kde_kwin_appmenu`. A libadwaita app's ☰ menu, which the fork
publishes, is split as on a Mac:
About, Preferences and Quit go to the app-name menu, help and keyboard
shortcuts to Help, full screen is left to the window, and the rest becomes File
when it opens or saves, else Options; widgets inside it, such as Text Editor's
style switcher, are left out. Actions the window installs on its widgets, such
as Text Editor's `page.save` and `win.show-preferences`, are exported by no
GTK action group, so the fork mirrors each one under its full name in a group
at the menubar path, enabled as the window's own menu shows it; the bar reads
an action there before its `app.` or `win.` group.
The first menu, in bold, is named after the
app, from its `.desktop` file or else from the last part of its app id
(`org.xfce.mousepad` is Mousepad). A window that sends no app id, or an
empty one, as a Qt 6 app started through a nix wrapper does, takes its
program's name, without the wrapper's `.` and `-wrapped`, which KWin keeps
for every Wayland window as its resource name. The menu holds macOS's items: About, Settings…, Services, Hide, Hide Others,
Show All and Quit. The app's own About, Settings or Preferences and Quit (or
Exit), labelled in the session's language or in English, move into it under
those names, and Settings… is greyed when the app has none. An app's own
Services, Hide, Hide Others and Show All in its first menu are left out, so
they are not there twice. The
Window menu, the app's or one the bar adds, ends with the app's windows, the
focused one checked; the added one also has Close and Bring All to Front. The
Help menu, the app's or one the bar adds, starts with a search field that
lists every menu item whose title holds the text, under Menu Items, or Help
Topics for the Help menu's own items, each with its menu path, disabled ones
greyed. The first letter typed sends `AboutToShow` to every D-Bus submenu not
yet filled, so items of menus never opened are found too. Up and Down light a
result while the field keeps the caret, Return chooses it, Escape clears the
text and a second Escape closes the menu; ⇧⌘? opens Help with the field
focused. Each Desktop carries the bar, the widgets and Fushi's icons:
switching Desktops slides them with their Desktop, and a full-screen Space
slides in without them, while the Dock stays in place.

The status items sit right of the menus, 36 points apart. `menubar.domain`
shows or hides each one live; by default, as on macOS 27, Wi‑Fi, Battery and
Haibara show, Focus, Display, Sound, Now Playing and Timer show only while
active, and the rest are off. A click toggles an item's menu; moving along
the bar with a menu open opens the next one; each Settings… row opens
Settings at that pane. In an open menu Tab moves along the rows and Return
or Space presses the one in focus. A row's label that does not fit ends in an
ellipsis, a menu taller than the screen stays under the bar and scrolls with
the wheel or the arrow keys, and a change of the screen's
size closes the open menu. Each item's panel has the 16-point corner macOS
27.3 draws at 1x; a tray app's menu keeps a menu's corner.

- **Tray:** StatusNotifierItem apps (it serves `org.kde.StatusNotifierWatcher`)
  with their dbusmenu menus, or `Activate` when they have none. The newest
  sits left of the older ones and hides first when the bar is full. An icon's
  `-symbolic` or `-panel` variant is drawn in the bar's ink before its colored
  one. nm-applet and blueman hide while Wi‑Fi or Bluetooth shows.
- **Wi‑Fi:** the switch, the known networks in range, Other Networks and
  Wi‑Fi Settings….
- **Bluetooth:** BarrierKit's mark, fitted to the one macOS draws; the
  switch, the paired devices (a click connects) with the battery of
  connected ones, and Bluetooth Settings….
- **Battery,** only when UPower has one: the level, yellow in Low Power Mode
  and red at 20 % or less on battery, a bolt while charging and, with Show
  Percentage, the percentage inside it. Its menu has the power source, Low
  Power Mode (power-profiles-daemon) and Battery Settings….
- **VPN:** a switch per NetworkManager VPN or WireGuard profile.
- **Display and Keyboard Brightness:** a slider (logind's `SetBrightness`),
  flat on a menu like the other items'. Display's item is macOS's
  `display`, Keyboard Brightness's the keyboard light's symbol
  (`light.max`), and a slider's ends macOS's `sun.min.fill` and
  `sun.max.fill`, both at one size and where macOS 27.3 draws them at 1x:
  the small sun 15 points across and the large one 17, each 15 points from
  the edge, with the track 6 points from them. Display's panel is laid out as macOS
  27.3 draws it, measured at 1x: under the slider two round toggles, Dark
  Mode and Night Shift (on or off until its schedule's next end, as in
  Settings), each with its name and its state below it, then Displays
  Settings….
- **Sound:** a sheet like the other status menus, laid out as macOS 27.3
  draws it, measured at 1x: the title, the volume slider with a filled
  speaker at each end and no card around it (the left one mutes), a hairline,
  Output with the output devices (a click selects one), each with the symbol
  of its kind (a laptop or a desktop computer for the built-in speakers, a
  display over HDMI, a speaker for the rest), Sound Enhancements and,
  under a wider hairline, Sound Settings… (`pactl`). On PipeWire the Sound
  Enhancements row shows the preset in use, or Off, and slides the panel to a
  second, larger page: the switch with the output's name, the presets, Bass,
  Treble and Boost, Night Mode, the preamp and the ten bands, and Sound
  Enhancements Settings….
  The chevron at its top left, or Escape, slides back.
- **Focus:** macOS's filled moon (`moon.fill`), at half its ink while no
  Focus is on, or the glyph of the Focus that is on; its menu, laid out
  as macOS 27.3's (a bold title over a rule, then each Focus with its round
  glyph), turns each Focus on, for an hour, until this evening or until
  turned off.
- **Game Mode,** only while it is on.
- **Timer** (the time left; a click starts or stops it).
- **Fast User Switching:** the full name, account name or an icon; its menu
  lists the accounts that can sign in, with their pictures, and Login
  Window…, which locks the session.
- **Haibara** (its `Toggle`) and **Control Center** (macOS 27's two
  switches, `switch.2`). A BarrierKit symbol in the bar is 14 pt, the size
  macOS 27.3 draws its own at, measured at 1x; Bluetooth's mark is 13.4.

While windows cover the whole width under the bar (tiled side by side, or one
that fills the screen), the compositor darkens the whole wallpaper by half, as
macOS 27.3 does, and a clear bar shows it.

Three items are macOS 27's capsules: 24 points tall on a black veil, left of
the other status items and never hidden when the bar is full. A 1-point rim
runs inside each: almost invisible white over most bars, and stronger over a
nearly black one, where Activity's turns blue and the others stay neutral.
The rim never takes the artwork's color. While its
panel is open a capsule shows an up chevron and no rim; the panel is dark
glass in Light and Dark, centred under the capsule.

- **Activity,** only while there is something to list: the icon of the first
  app and the number of apps. Its panel has a row per app, the AI apps first,
  with its icon, its name and what it uses: the microphone (`pactl` source
  outputs), the screen (the programs with an `ext-image-copy-capture` session,
  which the compositor names in `Capturing`), the pointer and keyboard held by
  an AI app, with a button that stops it, or the apps whose tools an AI app
  called, the latest by name and the rest as a count, for as long as the AI
  app stays connected. The gear of a row opens Settings at its page: Screen
  Recording, Assistant or the Assistant's apps, and Privacy & Security for the
  microphone, which has no page. Malaysia cannot tell who uses the camera or
  the location, who reads the keyboard or the pointer on its own, or which app
  automates another, so the panel lists none of them.
- **Print jobs,** while a job waits or prints: see [Printing](#printing).
- **Now Playing,** while an MPRIS player plays or is paused: its artwork and
  a waveform of six bars in the artwork's most vivid color, white without an
  artwork. The bars move with the sound the default output plays, the low
  pitches in the middle, and are six dots when paused or silent. They are
  BarrierKit's `simple::sound` spectrum of `parec` on the output's monitor,
  heard only while a player plays; that stream does not count as an app
  that uses the microphone. The panel has the artwork, the
  title over the artist, the elapsed and the remaining time around the track,
  and previous, play or pause and next. Set to always show, it is a plain
  symbol while nothing plays. The time follows the player: it runs at the
  player's rate, starts from the exact position a `Seeked` signal carries,
  changes its second when the track does, and takes a position re-read each
  second once that is 1.5 seconds away. Of two players the playing one is
  followed, and a paused one stays followed until another plays; the lock
  screen, the widget and the media keys follow the same way.

**Control Center** is macOS 27's panel: a grid of four 64-point columns laid
out from `control-center.domain`, where each module is 1×1, 2×1, 2×2 or 4×1
and packs first-fit in reading order. The apps recording from the microphone
(`pactl` source outputs) show in a pill on top, and so does Screen Recording
while a client captures the screen. With transparency on each
module floats as its own clear Liquid Glass, the same in Light and Dark, and
its labels turn white or black by the brightness behind it, as the menu bar's
do; under Reduce Transparency the panel is solid. Each shape has the corner
macOS 27.3 draws at 1x: a 1×1 module is a circle, a 2×1 a capsule, a 2×2 has
a 32-point corner, a 4×1 a 24-point one and an expanded card a 16-point one.
Its 34 controls follow macOS 27's categories; those with a backend
work (NetworkManager, BlueZ, MPRIS, `SetBrightness`, `pactl`,
power-profiles-daemon, UPower, Do Not Disturb, the Dock's autohide, an
in-shell Timer and Stopwatch, Haibara's Apps view, the Screenshot toolbar) and the rest are dimmed.
A click on a module's label expands it in place into a card as wide as the
panel, where a slider is drawn flat over its rows: Wi‑Fi's networks,
Bluetooth's devices, Focus, Display (brightness and the same Dark Mode and
Night Shift toggles as the menu bar's Display item), Sound (the menu bar
Sound item's panel, row for row, as macOS 27.3's card is: the title, the
volume slider (filled with the ink here, with the accent in the menu bar),
Output with the devices, `pactl set-default-sink`, and the same
Sound Enhancements row and page; Output and its devices sit in a scroll area
as tall as the Mac's, 187 points, so five devices show and a sixth scrolls,
the rows under them stay in place, and on a screen shorter than the panel the
area gives up the difference and the panel ends 5 points above the screen's
bottom), Now Playing, Battery or Fast
User Switching. Escape goes back, one page at a time. A card takes the status
menus' 5-point padding on every side, so it is laid out as the module's menu
bar panel, as macOS 27.3's are at 1x, with 6 points under its slider or
toggles. A status menu is 308 points wide, as a card and the Mac's panels
are. In a card and in a status menu, a row, its rule and a title start 9
points inside that padding, so a rule runs from 14 to 293 as the Mac's
does, the wide rule over Sound Settings… fills the padding's width, from 5
to 302, and a slider's row keeps the kit's 11. In a status menu a lit circle is macOS's
system blue under a white symbol, and the accent once one is chosen. While nothing plays, Now Playing's card is macOS 27.3's: 76 points
tall, with an empty artwork, Not Playing and dimmed play and next buttons. Tab reaches each module that a press acts on, Sound's output button and Edit Controls, with
the kit's focus ring around it, and Space or Return presses it. Sizes follow macOS
27.2.1 measured at 1x: a 17-point symbol in a 36-point circle (white at 25% while
off, white under an accent symbol while on, in light and in dark), a 22-point one
in a 1×1 module (Dark Mode's swaps its halves with the state, Stage Manager's
and Screenshot's dim their frame), a title over a subtitle of up to two lines (the network,
On or Off; Off also when the backend is missing), Display and Sound as
sliders (dimmed without a backlight or `pactl`), Sound's output button that
opens its devices, and an idle Now Playing with an empty artwork, Not Playing
and dimmed transport buttons, 30 points each and 10 apart, play at the size macOS 27.3 draws it. A playing
one shows its title and its artist on one line each, ending in an ellipsis
when they do not fit, and both artworks take the Mac's corner, 10 points.

Edit Controls in Control Center (`EditControls` on
`org.malaysia.SystemMenu`), enters an edit space until Done or Escape: the
compositor fades out every app window and ignores Expansion, Desktop
switches, Haibara and the global gestures (`limitless_expansion_v1`
`edit_controls`). The Controls Gallery (search, categories, each
control at its size, Now Playing at its large one) shows between the menu bar and
the Dock, with a quarter of the free height above it, centered or, on a screen too narrow
for that, left of the modules, and nothing else on the desktop,
at the Mac's sizes on regular Liquid Glass, its previews clear glass on it. Modules get a − badge,
free cells show as placeholders, and a module or a gallery control is dragged
into place while the others reflow. A module's right-click menu picks its
size, as on macOS 27, which has no resize handle; the menu also adds it to or
removes it from the menu bar. Without a pointer, Tab reaches each module (its
focus ring shows), the arrow keys move it one cell, Space or the Menu key
opens that menu, Delete removes it, and assistive technology reads its name,
size, row and column and opens the menu with its press action.

While editing, a "+" button left of the Control Center item adds a page: its
own menu bar item and its own four-column grid, opened in edit mode for the
gallery to fill. Pages are kept as `pages` in `control-center.domain`; a page
left empty loses its item when editing ends and is dropped when the next one
is added.

The **system menu** is macOS 27's Apple menu without the logo and the App
Store: About This Computer, System Settings…, Recent Items, Force Quit…,
Sleep, Restart…, Shut Down…, Lock Screen and Log Out «name»…. Their
[keys](#keys-and-gestures) are the compositor's, sent to
`org.malaysia.SystemMenu`. Recent Items lists the last apps that opened a
window (`~/.local/share/malaysia/recent-items`), the last documents of
`recently-used.xbel` as GTK lists them (30 days, no private ones) and Fushi's last servers, ten of each unless Settings ›
Menu Bar chooses None, 5, 15, 20, 30 or 50, then Clear Menu. The power
items go through systemd-logind (`Suspend`, `Reboot`, `PowerOff`,
`LockSession`, `TerminateSession`); what logind refuses is greyed. With
Option held the action runs at once; otherwise
`malaysia-shell power restart|shut-down|log-out` shows an alert that acts by
itself after a 60-second countdown.

### Dock

The Dock follows `dock.domain` live: kept apps, then open and recent apps,
minimized windows (a picture of each) and the Trash, on clear Liquid Glass
whose blur grows with `NSGlassTintAmount` while its tone stays, as macOS 27's
does. Size, magnification, position, auto-hide,
the launch bounce and the open-app dots come from those settings. While it
magnifies, each icon is drawn once at the magnified size and only scaled as
it grows and shrinks, as macOS's Dock scales its icon layers. Hovering an
icon shows its name in a popover (and Running in Background under Fushi when
it has no window).

- **Menus.** A right click opens a menu beside the icon, as macOS 27's. An
  app's menu lists its windows, its desktop entry's `Actions` while it runs,
  its last 10 files from `recently-used.xbel` (for Fushi, its last 10 folders
  by name), Options ▸ Keep in Dock or
  Remove from Dock, Open at Login and Show in Fushi, then Show All Windows,
  Hide and Quit
  (Hide Others and Force Quit under Alt), or Open when it is not running.
  Apps has only Remove from Dock and Show Apps. The separator's menu turns
  hiding and magnification on or off, sets the position and the minimize
  effect, and opens Desktop & Dock in Settings. Empty Trash is done by Fushi,
  which asks first. A click on the Dock while a menu is open only closes it.
- **Icons.** An open app without an icon shows a generic one, here and in
  Apps. The "?" is for a kept app or folder that is gone.
- **Dragging.** Dragging an icon reorders the kept apps, or the kept folders
  among themselves; an open app dropped among the kept ones is kept, and an
  app or folder dragged off is removed. An app dragged out of Haibara's Apps
  is kept where it is dropped; Haibara closes as the drag leaves it. While
  files are dragged over the Dock, the icons part where a drop would keep an
  app or a folder, and an app, a folder or the Trash that would take them
  darkens and shows its name. Files dropped on an app open with it, and on the
  Trash go to the Trash.
- **Folders.** A kept folder (`persistent-others`, a folder dropped on the
  Dock's right side, or one sent to `org.malaysia.Dock.AddFolder`) shows its
  newest items piled, or its own icon with Display as ▸ Folder, and a "?"
  when the folder is gone. It opens as a fan, a grid or a list. A file shows
  its thumbnail, which the shell makes in a `bwrap` sandbox and keeps in the
  freedesktop cache; without `bwrap` only cached ones show. Its menu lists
  Sort by, Display as and View content as in sections, and each folder has its
  own. A folder renamed or moved within the home folder's disk while the Dock
  runs is followed. Files dropped on it move into it (copied across volumes,
  never replacing a file of the same name).
- **Several displays.** The Dock shows on one display at a time. Holding the
  pointer against the Dock's edge (the bottom, or the side it sits on) of
  another display moves it there, as macOS moves it; an edge that leads into
  another display does not. A minimized window's picture follows the Dock.
  When its display is unplugged, the Dock returns to the main display. On the
  display it reaches it slides up from below the edge into its place.
- **Keyboard.** Ctrl+F3 (`org.malaysia.Dock.Focus`) gives it the keyboard:
  the arrow keys choose an icon, Return opens it and Escape leaves, as do a
  press on the Dock and another window becoming active.
- **Badges.** An app's `com.canonical.Unity.LauncherEntry` count shows as a
  red badge.
- **Launching.** An entry with `DBusActivatable=true` opens through
  `org.freedesktop.Application`; any other, or one D-Bus cannot start,
  runs its `Exec` argv in its `Path` without a shell and moves into a scope of
  its own
  (`app-malaysia-<app id>-<pid>.scope`), so a shell restart does not take it
  down, and what it prints goes to the journal under its app id
  (`journalctl --user -t <app id>`). Both get an xdg-activation token, good for
  ten seconds or until the next click. Haibara and Fushi open apps the same way, through BarrierKit's
  `simple::launch`. A failed launch is logged and stops the bounce.
- **Icons.** An app's Icon Composer document
  (`icons/hicolor/scalable/apps/<Icon>.icon`) is drawn per icon style, or its
  themed icon. An icon drawn on macOS 27's grid fills the tile; any other sits
  on a plate.

### Haibara

Haibara is Malaysia's Spotlight: a glass bar on the Overlay layer that
Super+Space opens and closes (the compositor calls `Toggle` on
`org.malaysia.Haibara`). The first call of a session starts it, and it then
stays running. It finds apps by name and files by name and content through
`haibarad`, each word of the query on its own, and answers sums and unit
conversions.

- ↑ ↓ choose, Return opens, Super+Return or Super+R shows a file in Fushi,
  Super+I opens its Info window, Super+C copies a file or an answer, Escape
  clears then closes, ↑ in an empty field recalls the last search, and the
  last row searches in Fushi.
- Space after an arrow key shows a file in Quick Look, a panel beside the bar
  with its thumbnail, kind, size and age.
- `/pdf`, `/images` and the other kind words narrow the search to that kind;
  Tab on an app or a folder narrows it to that app's file kinds or that
  folder.
- Super+1 to Super+4, or the four buttons that show beside the empty field,
  open Apps (the grid that replaces Launchpad), Files (kind filters over
  Suggestions and Recents), Actions and Clipboard.
- Apps shows a row with the recent apps, then the installed ones and, under
  the title Other, Malaysia's own tools: the apps whose id starts with
  `org.malaysia.`, but not Fushi and System Settings.
  The categories above narrow the apps, with no Other section, and scroll
  sideways. The «…» button at the end of the field shows the apps as a grid or
  as a list.
- Actions lists, grouped by app, what Haibara can run: Shortcuts (Dark Mode,
  Wi‑Fi and Bluetooth on or off, Lock Screen, Sleep, Restart, Shut Down, Log
  Out, the last three with their alert), each Settings pane and sub-pane and
  every app's `[Desktop Action]`. Typing filters it; a search lists the same actions with
  «— Run». Each action has an id (`wifi`, `lock`,
  `org.malaysia.Settings/displays`, `<app-id>/<action-id>`).
- Haibara offers AI apps `search` and `run_action` (see
  [Tools for agents](#tools-for-agents)). `malaysia-shell haibara --toggle`
  shows or hides it; `org.malaysia.Haibara.desktop`, hidden from the apps,
  gives it its name and icon in Settings.
- The bar drags from its magnifier and rim and keeps its place in
  `~/.config/malaysia/haibara-position`; the last 64 opened items and 16
  searches live in `~/.local/share/malaysia/haibara-history`.

### App switcher

Super+Tab opens a glass panel in the middle of the main display with the
running apps, the most recently used first, and the previous one selected with
its name under it. A press shorter than 150 ms switches without showing it.
While Super stays down:

- Tab and Right go on; Shift+Tab, Left and the key above Tab go back; both
  ends join. Moving the pointer selects, and a click chooses.
- Q quits the selected app and H hides it. Fushi is always listed, as in the
  Dock, and Q does nothing on it.
- Escape cancels, and releasing Super chooses the selected app.

The chosen app comes to the front with all its windows on one Desktop, the
current one if it has any there. An app that is hidden, minimized or running
without windows comes back, and one on another Desktop or in full screen is
slid to. Fushi opens a window when it has none. An app just hidden with H
stays hidden if Super is released on it.

The compositor reads the keys and calls `org.malaysia.Switcher` on the session
bus; the panel holds no keyboard. It opens over full screen and closes Haibara
or an open menu. It does nothing while locked, in Expansion, or while another
panel or alert holds the keyboard.

### Screenshot toolbar

`malaysia-shell screenshot` is macOS's Screenshot toolbar: a glass bar near
the bottom of the display that holds the pointer. Shift+Super+5 and Print,
`malaysia-shell screenshot --open`, the Screenshot app, Control Center's
Screenshot and Screen Recording controls and a portal screenshot that asks open
it, through `Open` on `org.malaysia.Screenshot`. From the left
it holds close; Capture Entire Screen, Capture Selected Window and Capture
Selected Portion; Record Entire Screen and Record Selected Portion; Options;
and Capture or Record. It starts in the mode used last. Its sizes are the
ones measured on macOS 27: a bar 50 high with corners of 16, tools of 44 by
36 whose highlight fades from one to the next, and a filled button that the
window mode leaves out, the bar keeping its left edge while its right edge
follows.

- **Entire screen:** a click anywhere, the button or Return takes the display
  that holds the pointer; the other displays are dimmed by half.
  Shift+Super+3 takes every display, one file each.
- **Window:** the window under the pointer is tinted with the accent color
  and a click takes it alone, with its shadow on a transparent background,
  whatever covers it; with Option held, without the shadow.
- **Portion:** the rest of the display dims by half around a selection
  drawn with white and dark dashes and eight grey handles ringed in white,
  and a drag shows its size. A drag outside it draws a new one, a
  drag inside moves it and a handle resizes it. Shift on a corner keeps the
  shape, Option resizes around the middle and Space moves the selection
  while it is resized. A selection stays on one display: the others are
  dimmed whole, and a drag on one of them starts a new selection there.
- **Options:** Save to Desktop, Documents, Clipboard or a folder chosen in
  the file dialog; a timer of 5 or 10 seconds, counted on the button, which a
  click or Escape cancels; Show Floating Thumbnail; Remember Last Selection;
  Show Mouse Pointer; and, for a recording, the microphone. They are the
  `screenshot` domain of [Preferences](#preferences), and the screenshot
  keys follow them too. AI apps' tools cannot turn the microphone on, and they
  can set Save to only to Desktop, Documents or Clipboard, never to a folder
  by its path.
- Escape closes the toolbar, and so does unplugging a display.

When a screenshot or a recording is saved, by the toolbar or by the keys, its
thumbnail, 192 wide in a white frame, fades in at the bottom right of the
display that holds the pointer, above the Dock's line, stays five seconds and
slides out to the right. A click opens the file, a sideways scroll over it
sends it away at once, and a drag takes it into an app: a smaller picture of it
follows the pointer and the thumbnail leaves its corner.

The compositor takes the pictures. The toolbar calls `org.malaysia.Capture1`
on the session bus (`TakeScreen`, `TakeArea`, `TakeWindow`, `Windows`,
`NewRecording`, `Cancel`, `Stop`, the `Capturing` property, which names the
programs that capture, and the `Saved` signal), which answers only Malaysia's own programs and does nothing while
the screen is locked. `TakeScreen`, `TakeArea` and `Windows` name their
display and refuse one that is not plugged in; `Windows` with an empty name
answers for the display that holds the pointer. A window is taken at the
scale of the display that holds its centre. The toolbar and the thumbnail are
left out of every picture.

Record starts `malaysia-record`, a client of `ext-image-copy-capture` that
writes H.264 in an MP4 file named as macOS names it, «Screen Recording
2026-12-23 at 9.04.50 PM.mp4». Where the compositor offers dmabuf buffers, it
allocates two on the same graphics card, the compositor draws the pictures
straight into them and ferricast's VA-API encoder reads them there, cropped to
the recorded part, so no picture goes through the CPU. It first encodes one
trial picture; if there is no such encoder or the trial fails, as in a virtual
machine, it says why on standard error, takes the pictures through `wl_shm` and
encodes in software with OpenH264. It asks for at most 30 pictures a second
and gets one only when the screen changed, so a still screen costs nothing.
With the microphone on, `parec` gives the sound, written as an Opus track.
SIGTERM, SIGINT and the end of its capture all finish the file.

A recording that fails is told in a notification with its reason: the disk
is full, read from the recorder's exit status, which is the errno of the
error that stopped it, or the recorder ended with an error. A file that
holds pictures is kept and the notification names it, as GNOME keeps a
screencast that ended in an error; a file with none is removed.

While any client captures the screen, the menu bar shows a stop item that
ends every capture, and Control Center shows Screen Recording in its privacy
pill and lights the Screen Recording control. Locking the screen ends every
capture, so a recording is finished there, and so does unplugging the display
a capture shows.

### Notifications

`malaysia-shell notifications` serves `org.freedesktop.Notifications` (spec
1.3) and draws Notification Center, on the Overlay layer with Liquid Glass.

- A notification shows as a banner at the top right, under the menu bar, at
  most three at a time, and stays in Notification Center. A Temporary banner
  lasts 5 seconds (longer under the pointer, or its `expire_timeout`); a
  Persistent one, a critical one or one with an `expire_timeout` of 0 stays
  until acted on.
- The menu bar's clock opens and closes the panel
  (`org.malaysia.Notifications.Toggle`); a click beside it or Escape closes
  it. Only one is open at a time: it closes Control Center and the menu bar's
  other panels and menus as it opens, and any of them closes it. Each app's
  notifications stack; a click expands a stack. Under the list sit its own
  [widgets](#widgets), two small ones side by side, and Edit Widgets, which
  opens their gallery. While the panel is open, the windows behind its column
  are blurred softly, as behind Control Center's modules.
- A click invokes the `default` action or opens the app. The pointer on a
  card shows its clear button (Clear All on a stack or with Option) and its
  actions: one as a button, more under Options, and Reply for `inline-reply`
  (`NotificationReplied`). An action sends `ActionInvoked` and removes the
  notification unless it is `resident`.
- While a [Focus](#settings) is on, only its apps and, unless it says
  otherwise, urgent notifications (`urgency` 2) show a banner; the rest go
  straight to Notification Center. Each app's places, alert style, badge,
  sound, previews and grouping come from `notifications.domain`; an app's
  first notification adds it to Settings.
- A new notification plays the alert sound of Settings › Sound, unless its app
  has the sound off, a Focus holds it or it carries `suppress-sound`; an update
  is silent.
- A card shows the notification's picture (`image-data`, `image-path` or
  `app_icon`) at its end and the word Urgent over a critical one. It is
  the Regular glass of a large panel whatever its height, so what lies behind
  is always blurred.
- `cargo run -p shell --example notify -- <app> <title> <body>
  [--actions N] [--reply] [--critical] [--resident] [--timeout ms]
  [--no-default] [--picture] [--app <id>]` sends one and prints what comes back.

### Widgets

`malaysia-shell widgets` draws the desktop's widgets on a layer surface of its
own per display, above the wallpaper and Fushi's icons and under every window.
A click beside a widget goes to what lies under it. Switching Desktops draws
them once on each Desktop in view, so they travel with it as the menu bar does.

- The kinds are those of macOS whose data Malaysia has:

  | Widget | Sizes | Shows |
  | --- | --- | --- |
  | Batteries | small, medium, large | the computer and its accessories, from UPower: up to four, and six in large |
  | Month | small, medium | the month, with today marked |
  | Date | small | the weekday and the day |
  | Clock | small | this computer's time |
  | City, City Digital | small | a city's time; the dial is dark from 18:00 to 6:00 |
  | World Clock | small, medium | the time of four cities |
  | Featured | small, medium, large, extra large | a photo of the Pictures folder and its subfolders, another each hour |
  | Album | small, medium, large, extra large | the same, from one folder of Pictures |
  | Forecast | small, medium, large, extra large | a city's weather now and today's extremes; the next hours from medium, the next days from large |
  | Daily Forecast | small | the weather now and the next three days |
  | Details | small | the chance of rain, the wind, the UV index and what it feels like |
  | Sunrise and Sunset | small | the next one and the sun's place in the day |
  | UV Index | small | the index now, on its scale |
  | Next-Hour Rain | small | the rain of the next hour, each quarter |
  | Air Quality | small | the European index in Europe and the United States' elsewhere |
  | Symbol | small, medium | the last daily close of an index or a currency pair, its change and its last weeks |
  | Watchlist | medium, large, extra large | the same for those checked in its menu |
  | News | small, medium, large, extra large | the headlines of one site: BBC News, DW, El País, NPR or The Guardian |
  | Podcasts, Top Albums, Top Movies | medium, large, extra large | Apple's charts of the locale's country |
  | Now Playing | small, medium | what plays over MPRIS, with its buttons |
  | Up Next | small, medium, large | the events of the next week |
  | List | medium, large, extra large | the events of the next month |
  | Reminders | small, medium, large, extra large | one list or all; a click checks a reminder off |
  | Note | small, medium, large | the latest note or a chosen one |
  | Notes | medium, large, extra large | the notes, the latest first |
  | Quick Note | small | opens a new note |
  | Contact | small, medium, large | one person, three or six, the chosen one first; a click calls, or writes to who has no telephone |
  | Journal | small, medium | a question for the day, another with a click, a button that opens today's entry and the days in a row |
  | Reading List | medium, large, extra large | the saved links |
  | Shortcuts | small, medium, large | the scripts, each run with a click |
  | Screen Time | small, medium, large | the last seven days, and how long each app was in front today |
  | Tips | small, medium | one tip about Malaysia a day |

  Each card has macOS 27's light along its top and bottom edges, which fades
  inward and around the corners, and in the dark appearance its app's
  background: Calendar, Reminders and Stocks go from dark gray to black, Clock's
  cities, Reading List and Screen Time are a lighter gray, Batteries, Contacts
  and Shortcuts are flat. Notes have a yellow band and Tips a yellow card.

  Up Next and List show today's date in large and each event in its calendar's
  color, those of the whole day in a rounded row with a star; the large Up Next
  is a timetable of the next four hours and of tomorrow, with a red line at the
  current time. Month writes Saturday and Sunday in gray. Notes writes each
  note's day and first words under its title, Reminders how many are left, and
  Podcasts, Top Albums and Top Movies show the first of the chart in large.
  Stocks draws the last weeks' closes filled down to a dotted line, and the
  large Weather lists the five days after today, their bars colored by warmth.
  Featured and Album write the folder and the year of the photo's file over it,
  and their button opens the photo. Shortcuts are colored tiles, one that fills
  the small card when it is the only one, and Contacts round initials.

  They redraw when what they show changes, and look again every minute. Clock,
  City and World Clock move their second hand once a second, in full color only.
  City writes the hours of difference inside the dial, and City Digital has the
  seconds as marks around its edge, darkest at the current one.
- Malaysia has no accounts, so the personal widgets read plain files, in folders
  of Documents that any app or synchronizer can fill. Each one's menu opens its
  folder and creates it.

  | Folder | Files |
  | --- | --- |
  | `Calendars` | `.ics`; daily, weekly, monthly and yearly repetitions are followed |
  | `Reminders` | text files with lines like `- [ ] Buy milk`; each file is a list |
  | `Notes` | text files |
  | `Journal` | one text file a day, `2026-12-31.md` |
  | `Contacts` | `.vcf` |
  | `Reading List` | links: `.desktop`, `.url` or `.webloc` |
  | `Shortcuts` | executable files, started through systemd |

- Screen Time counts only while Settings › Screen Time's App & Website Activity
  is on and the session is not locked, nor idle for two minutes. It keeps the seconds of each app for seven days in
  `~/.local/share/malaysia/screen-time.toml`, readable by its owner only.
- The weather, Stocks, News, Podcasts, Top Albums and Top Movies widgets use the
  network, through `curl`, at most every half hour and only while one is placed
  or in the open gallery. They send the city's coordinates and time zone, the
  names of the symbols or the locale's country, nothing about the person. The
  weather and the air come from [Open-Meteo](https://open-meteo.com/), the
  indexes from [FRED](https://fred.stlouisfed.org/), the currencies from the
  European Central Bank through [Frankfurter](https://frankfurter.dev/) and the
  charts from [Apple](https://rss.marketingtools.apple.com/); a widget's menu
  links to its source. What was downloaded stays in `~/.cache/malaysia` and is
  shown without a network, a forecast for up to five days. A new weather widget
  shows the city of the computer's time zone when it is in the list, and New
  York otherwise. Temperatures are in Fahrenheit and the wind in miles where
  the locale's country uses them.
- A display that was never edited shows the three widgets a new Mac shows, the
  small Calendar and Weather over a medium Photos; Notification Center starts
  with none. So a first session already asks for the forecast below.
- `malaysia-shell widgets --edit` hides the windows and opens the gallery on
  every display, against the bottom edge of the screen and over the Dock. It
  calls `Edit` of `org.malaysia.Widgets` and returns at once. The gallery has
  a search field, All Widgets and a page for each app. A click on a widget
  adds it at the top left, going down; a drag places it. Done, Escape or a
  click on the desktop leaves.
- Edit Widgets in Notification Center (`EditNotificationCenter`) opens the
  same gallery beside the panel's column, which has its own Done at the foot.
  There a click adds the widget to the column, and a drag takes it to the
  column or the desktop, or from one to the other; the column makes room where
  it would land. An extra large widget is wider than the column and only goes
  on the desktop.
- A widget is dragged at any time. It lines up with its neighbors and the
  screen's edges within 12 points and never lies on another; an outline shows
  where it lands. Its context menu changes the size, the city and what it
  shows, removes it and opens the gallery; the
  gallery's edit mode also shows a minus button, and there the arrow keys move
  the focused widget, Delete removes it and Space opens the menu.
- `widgets.domain` keeps Notification Center's widgets, and those of each
  display by the display's identity, so they come back with it. On a smaller
  display they are drawn inside it and apart, without changing what is stored.
- They show full color on the bare desktop and one color on Liquid Glass while
  a window is focused, or always, or never. The Clear and Tinted icon styles
  always show one color; Dark draws them dark. In the dark appearance a dimmed
  card darkens its glass with a veil and draws its ink at three quarters of
  white, the labels of a plain card fainter than a sky's or a dial's, as
  macOS 27 does. Notification Center shows the
  same cards, always in full color but for those two styles. In full color a
  card has the light of the Dock's icons along its top and bottom edges; on
  glass, the glass has its own.

### Lock screen

The lock screen is macOS 26's: the desktop's own wallpaper, which the
compositor keeps drawing under the lock surface (pictures, HEIC and video
alike), the short date and the large time at the top, and the account's
symbol, full name and a Liquid Glass password field at the bottom. The field
shows Password until a key is typed, then a dot per character and a round
arrow button that unlocks; it dims while the password is checked and shakes
at a wrong one. The field, banners and Now Playing are the
compositor's limitless glass, shaped by the lock client with per-shape radii.
It locks through `ext-session-lock-v1` and checks the password with PAM (the
`malaysia-lock` service) for the user of its uid.

While locked, notifications the daemon lets reach the lock screen (Show on
lock screen, and not held by a Focus) arrive through its `Alerted`
signal and show as 344-point banners at the top right, one card per app:
with previews off, the app's name and «Notification», and later ones stack
on that card as «N notifications» with an edge peeking under it and move it
to the top. A playing MPRIS player shows a Now Playing pill at the top right
(artwork and the menu bar's waveform); a click opens the menu
bar's Now Playing panel under it.

Locking fails closed: the compositor holds input at once, before the lock
client draws, and starts `malaysia-shell lock` again every second until a
lock client holds the lock. The wallpaper fades in over the desktop for
`LOCK_FADE_MS` (over `DURATION_BASE` with Reduce Motion, at once when locking
before sleep); from the first frame it fully covers, the desktop is no longer
drawn and the lock client hears that the session is locked, and
`LOCK_SETTLE_MS` later the lock screen shows over it, on every display:
each display holds its own lock surface at its size, and the keys go to the
one under the pointer. Unlocking fades the
wallpaper out over `DURATION_BASE`. While locked, popup grabs end, no key
reaches an app, Ctrl+Alt+Backspace does not quit (only the VT switch works), and color picks and portal screenshots are refused.

Directly on DRM the compositor answers logind's `Lock` and `Unlock` for its
session (`loginctl lock-session`, the menu bar's Lock Screen), keeps the
session's `LockedHint`, and holds a logind delay inhibitor so that the
screen is locked before the system sleeps. After `lock-screen.domain`'s idle
times it locks the screen and turns the display off (DPMS through KMS); any
input turns it back on, and the idle inhibitor of a window in view, or a cookie from
`Inhibit` on `org.freedesktop.ScreenSaver`, holds both off. The compositor
owns that name at `/org/freedesktop/ScreenSaver` and `/ScreenSaver`; a cookie
ends with `UnInhibit` from the client that took it or when that client leaves
the bus. The gtk Inhibit portal uses it.

### About, Force Quit and power

- `malaysia-shell about` is About This Computer
  (`org.malaysia.About.desktop`): the model from DMI or the device tree, the
  screen size from the built-in panel's EDID, the processor, the memory, the
  startup disk, the serial number when DMI, hostnamed or the device tree give
  one, the system from `os-release` and Malaysia's version. The compositor
  keeps it out of the Dock, Expansion and the menu bar. With the window
  already open, choosing it again in the system menu brings it forward.
- `malaysia-shell about-app <app-id>` is the standard About panel, as
  macOS's `orderFrontStandardAboutPanel`. The menu bar puts About «App» first
  in every app menu, using the app's own About when it exports one. It shows
  the app icon, name, the desktop entry's `Comment`, the latest AppStream
  release, developer, licence and homepage (from `metainfo`, a Flatpak's own
  `share` or a Snap's `snap.yaml`).
- `malaysia-shell force-quit` is Force Quit Applications
  (`org.malaysia.ForceQuit.desktop`): the running apps by name; Force Quit or
  Return kills the chosen app's processes in this session, those that run
  the entry's `Exec` and those whose program is named as the entry, which is
  how an app a launcher left running is found; for Fushi the button reads
  Relaunch. With the window already open, Alt+Super+Escape
  brings it forward.
- `malaysia-shell power restart|shut-down|log-out` is the alert of the
  system menu's power items, in the window the
  [authentication agent](#authentication) uses: an alert's glass, layout and
  width, centred with a quarter of the free height above it, moved by
  dragging, the desktop behind it not dimmed, and no pointer or keys for
  agents while it shows. Each shows its symbol in white on a grey disc, the
  same in light and dark: a triangle, the power symbol and a person.

### Printing

An app that prints through the desktop portal gets Malaysia's own dialog. The
menu bar's process serves it as `org.freedesktop.impl.portal.desktop.malaysia.print`,
only to the owner of `org.freedesktop.portal.Desktop`. `PreparePrint` answers
at once with the default paper; the dialog opens at `Print`, when the app has
handed over the document, so its preview is the real one for every app.
`malaysia-shell print <file> <title>` opens the same dialog for a file.

The left side shows the pages, drawn as they will come out: the paper, its
orientation, the pages per sheet and their border, the flip, and gray without
color. With Selection each page has a check mark. The right side has the
printer, the presets and the options. A row exists only when the printer
offers it, asked with IPP `Get-Printer-Attributes`: copies, pages, color,
two sides, paper size and orientation; then Media & Quality (tray, paper
type, quality), Layout (pages per sheet, direction, border, reversed
orientation, flip), Paper Handling (collate, odd or even sheets, order, fit to
the paper), the cover page, Finishing Options (staples, punch, output bin) and
Printer Info with the supply levels. The PDF button opens, saves or mails the
document instead of printing it. The last settings and the saved presets are
in the `printing` domain.

While a job waits or prints, the menu bar shows a capsule, as macOS 27.3 does
with Print Center's Live Activity: a printer, and beside it a ring that fills
with the printed pages. A yellow exclamation mark takes the ring's place when
the printer needs attention or the job fails, a pause sign when the job or the
printer is paused, and a green check mark for five seconds when it ends. Its
panel lists each job with its printer and page and a button that cancels it;
a click on the job opens Print Center, `malaysia-shell print-center [queue]`:
the waiting and the completed jobs, with buttons to pause the printer, pause or
resume a job and remove it.

Malaysia speaks IPP to CUPS itself (`services::ipp`), over the socket or
the host and port of `CUPS_SERVER`, and otherwise CUPS's own socket. To try it
without a printer, `cargo run -p services --example printers -- <socket>
<folder>` serves two simulated printers whose jobs advance by themselves;
start the shell with `CUPS_SERVER=<socket>`. While they are in the
folder, the file `jam-Studio_Color` jams that printer, `fail` makes the jobs
fail and `refuse` rejects new ones; each document stays there as `job-N` beside
its options.

### Authentication

`malaysia-shell auth` is the session's polkit authentication agent, started by
`malaysia-session.target` as `malaysia-shell@auth.service`. It registers with
polkit for the session that logind gives the name `auto` (the caller's
session, or the user's graphical one), or `XDG_SESSION_ID` when that is set.
Without it, whatever needs an administrator (`systemctl` on system units,
UDisks mounts, `pkexec`, a time zone or a hostname) fails with «interactive
authentication required».

For each request polkit sends, it starts `malaysia-shell authenticate`, the
window of macOS's SecurityAgent: a black padlock in a white circle, badged
with the action's icon when polkit names one, polkit's message as the title,
«Enter your password to allow this.» (or an administrator's name and
password, when the person's own account cannot answer), a pop-up of the
accounts polkit allows (the person's own first, then `root`), the password
field, Allow and Don't Allow, one above the other. It is the window the
[assistant's alert](#assistant) uses: glass and corner of an alert, shadow
and lines of a window, as wide as an alert and as tall as its content, no
title bar, moved by dragging, above the other windows and not listed among
them, the desktop behind it not dimmed, and no pointer or keys for agents
while it shows. The password field has the keys when the window opens, with
its focus ring and insertion point, and the pointer over a field is the
text one. The
password goes only to polkit's helper, through
`/run/polkit/agent-helper.socket` (polkit 127 and later), and is zeroed after
use; a wrong one clears the field, shakes the window and tells why, and the
next try starts a new helper. Don't Allow, Escape or polkit's
`CancelAuthentication` close it and answer `Cancelled`.

### Greetings

`malaysia-shell greetings` is Greetings, Malaysia's setup assistant, as the
first screens of macOS's Setup Assistant. `malaysia-session.target` starts it
at every login; it shows only while
`$XDG_STATE_HOME/malaysia/greetings-done` (`~/.local/state/…`) is missing and
writes that empty file when the user presses Get Started. Until then the
session runs only Greetings, the menu bar, the wallpaper and the
authentication agent; the Dock and the notifications start when the
file appears. While Greetings restarts itself in the chosen language, the
compositor keeps the last picture of it, blur and card included, and fades to
the next step once that is drawn. When Greetings ends, the compositor
keeps the wallpaper and the menu bar until the Dock is on screen, at most
`duration.greetings-desktop-wait-max`, and then fades into the desktop over
`duration.greetings-fade` (330 ms, as macOS 27 does it). It covers one
display above the menu bar:

1. Hello, handwritten in glass in several languages over the wallpaper, one
   joined stroke per word, as macOS writes it;
   Continue or Return goes on.
2. Language: Español or English in a bordered list, kept as `language` in
   `language.domain`; the arrow at the bottom right (or Return) goes on, as on
   macOS, and Greetings starts again in that language.
3. Accessibility: four tiles, as on macOS, and Not Now goes on. Vision
   holds text size, Increase Contrast and Reduce Transparency
   (`appearance.domain`) and pointer size (`accessibility.domain`);
   Cognitive holds Reduce Motion; Motor and Hearing have no setting yet.
4. Wi‑Fi, only when NetworkManager has a Wi‑Fi device and no connection: a
   network is joined on a click, or with its password.
5. Terms and Conditions: Malaysia's `LICENSE` (MIT) in a scrolling box;
   Agree asks again in an alert, Disagree goes back.
6. Personalize Your Look: Light, Dark or Auto, each a small desktop with the
   wallpaper, a window with its sidebar and a Dock; Auto is both halves. As
   on macOS, a choice applies to the whole system at once, so the card and
   the compositor's glass buttons change together.
7. Location Services: one checkbox, kept as `location-services` in
   `privacy.domain`; Continue without it asks again in an alert. Under it,
   a note says when GeoClue is not running.
8. Select Your Time Zone: systemd-timedated's zones in a list and an
   automatic switch; a new zone is set through `SetTimezone`, which asks
   polkit for an administrator.
9. Assistant, where macOS has Siri: one checkbox, Allow AI Apps to Control
   Malaysia, kept as `agent-control` in `privacy.domain` as Settings ›
   Assistant keeps it; each app is allowed there. Set Up Later writes
   nothing.
10. Liquid Glass: a slider from clear to tinted over a live preview, kept as
   `NSGlassTintAmount` in `appearance.domain` as Settings keeps it;
   Accessibility goes back to step 3.
11. Welcome, written over the wallpaper; Get Started closes it.

From step 3 on, as on macOS, the step is a left-aligned column on a white
card over the blurred wallpaper, a round back button sits at its top left
(not on Terms), and Liquid Glass capsules at its bottom go on.

The accepted license and the automatic time zone are kept in
`greetings.domain` (`license_accepted`, `automatic_time_zone`); nothing
reads them yet.

Each step is written through `malaysia-prefsd` when Continue is pressed, as
Settings writes it, and Greetings itself is drawn with the choices as they are
made. Apple Account, iCloud, Siri, Analytics, Updates, Screen Time, Age
Range, FileVault and the account creation have no step: Greetings runs
after login, when the account exists.

`malaysia-shell greetings --preview` shows every step, Wi‑Fi included, and
can be run again and again: it joins no network, leaves no mark and writes no
setting but the look, which it puts back when it ends. Choosing an open network, or a locked one and its password, goes on
to the next step. With `--simulate` too, it lists made-up networks, finds
Location Services available and offers a short list of time zones, so those
steps can be seen and used where NetworkManager, GeoClue or timedated are
missing. In tests, the wallpaper behind it is passed with `MALAYSIA_WALLPAPER`.

### Settings

`malaysia-settings` is Settings (`org.malaysia.Settings.desktop`, named System
Settings), opened from the system menu. `malaysia-settings x-malaysia-settings:<pane>`
opens it or brings it to a pane: `wifi`, `bluetooth`, `network`, `vpn`,
`energy`, `general`, `accessibility`, `appearance`, `menubar`, `desktop-dock`,
`wallpaper`, `displays`, `assistant`, `haibara`, `notifications`, `sound`,
`focus`, `screen-time`, `lock-screen`, `privacy`, `password`, `users`,
`internet-accounts`, `game-mode`, `keyboard`, `mouse`, `trackpad` or
`printers`. The local
account sits at the top. Its View menu is System Settings': Back and Forward,
enabled while there is a page to go to, Search, and one item per pane sorted by
title, the shown pane's checked; a choice opens that pane. Each pane's sidebar tile has malaysia-main's color
(blue, green for Energy, black for Appearance, cyan for Wallpaper, red for
Notifications, pink for Sound, indigo for Assistant; Menu Bar keeps macOS's grey), its symbol centred to the pixel
in every icon style. A tile is drawn as macOS 27 draws it: lighter at the top than
at the bottom, a light on its top and bottom rows, a soft shadow under it and
a ring on a black one, with its symbol at the size System Settings gives that
symbol. Notifications, Screen Time, Privacy & Security, Network, VPN, Lock
Screen and Appearance draw the glyph System Settings draws: a bell with a
badge, an hourglass, a raised hand, the network globe, that globe on a line, a
lock over four dots and a half-filled circle with an inner disc; Language &
Region keeps the plain globe. Each pane starts its service the first time it shows
and follows its signals. The pane's title bar has the pane's color at rest;
once the form scrolls under it, or while the window is inactive, it is an even
blurred band that ends sharp at its bottom, as macOS 27's.

- **Wi‑Fi, Bluetooth, Network and VPN** on NetworkManager and BlueZ; VPN
  imports WireGuard and OpenVPN files through `nmcli`. Without
  NetworkManager, Wi‑Fi keeps its header with the switch dimmed and Wi‑Fi
  Off, and says why under it.
- **Assistant** (a robot), laid out as macOS's Siri pane: a header, and
  a warning only when `malaysia-mcp` is missing or Haibara is not running.
  While `agent-control` is off the pane offers Turn On Assistant…, whose alert
  turns it on and connects every AI app found in `PATH`. While it is on: the
  Assistant switch; Ask Before Changing Anything, kept inverted as
  `agent-changes-without-asking`, for every AI app; Click and Type in Other
  Apps, which names App Control in `input-control-apps`; and two pages. Apps
  They Can Use lists every app that has offered tools to an AI app, with its
  icon and one switch that starts off, as macOS's Privacy & Security ›
  Automation. AI Apps lists the AI apps found, each with one switch that
  connects or disconnects it: Claude Code, Gemini CLI and Codex through their
  own `mcp add` and `mcp remove`; opencode by adding or removing
  `mcp.servers.malaysia` in its `opencode.json(c)`, after it saves the
  file's first state as `opencode.malaysia-backup`. Any other app gets its
  configuration on the clipboard. An app shows as connected when its own
  configuration file names `malaysia-mcp`.
- **Energy** or **Battery** on UPower and power-profiles-daemon: Low Power
  Mode, never, always, only on battery or only on power adapter.
- **Accessibility:** Vision › Zoom holds Use keyboard shortcuts to zoom, which
  turns its three shortcuts on together, Use scroll gesture with modifier keys
  to zoom, and the maximum and minimum zoom. Physical and Motor › Keyboard
  holds Sticky Keys, Press the Shift key five times to toggle Sticky Keys,
  Display pressed keys on screen, Slow Keys and its Acceptance delay; Pointer
  Control holds Mouse Keys, Press the Option key five times to toggle Mouse
  Keys, Initial delay and Maximum speed. General › Shortcut chooses what the
  accessibility shortcut turns on and off. Vision › Display holds Invert
  colors, Increase contrast, Reduce transparency, Differentiate without color,
  Show toolbar button shapes and Display contrast; Text size; Pointer (Shake
  mouse pointer to locate, Pointer size); and Color Filters (a row of colored
  pencils that shows what each filter does, the switch, Filter type, a Tint
  for Color Tint, and Intensity). Vision › Motion holds Reduce motion and
  Prefer non-blinking cursor. Every control applies at once, and the pane
  follows the files when they change.
- **Appearance,** in macOS 27's order: Light, Dark and Auto, each pictured by a
  menu and a window over the wallpaper in use (its light or dark picture when
  it has both), and Auto by the light one beside the dark one, and the Liquid
  Glass slider from clear to tinted; Theme with Color (Multicolor first) and
  Text highlight color, then Icon & widget style (a weather icon in each style;
  Dark always draws dark icons) and Folder color; Windows with Sidebar icon
  size (Small, Medium, Large), Tint window background with wallpaper color and
  Window controls (Standard, Accent, Wallpaper, each with its lights); Show
  scroll bars and Click in the scroll bar to; and More in Accessibility
  Settings…, which opens Accessibility. A Malaysia section at the end keeps
  Color from wallpaper, the icon tone, Dark Tint and how windows are tinted.
  Every control applies at once, and the pane follows changes made elsewhere.
- **Wallpaper,** laid out as macOS 27's: the chosen wallpaper's picture and
  name (Only on Desktop N under it when that Desktop has its own), with
  Automatic, Light (Still) and Dark (Still) for one with light and dark
  pictures, and Scale to Screen for every picture: Fill Screen, Fit to Screen
  (black bands), Stretch to Fill Screen, Center (one picture pixel per
  display pixel) or Custom…, which opens the Custom Framing window
  (Edit… opens it again): the picture with a 16:10 frame to drag, its
  corners to pull, thirds guides, Zoom up to 4×, Review in Now, Light and
  Dark for a dynamic one, a desktop preview with menu bar and Dock, Reset,
  Cancel and Apply. A video, an animated wallpaper or one under a shader has Play, which holds it
  still on that Desktop as Reduce Motion does; a shuffle shows its pool's
  name "at Random". Under them Screen Saver… (opens Energy, as there is no
  screen saver yet) and Clock Appearance… (opens Menu Bar's clock), then
  rows of tiles, five to a row at 108:70 with 10 between them: Dynamic
  Wallpapers, Animated (led by Fluid Ink, ink that flows in water: a fluid
  simulation the daemon runs in WGSL shaders on Vulkan, as the Fluid Ink of
  the BarrierKit and SwiftUI demos, on paper in light and glowing in dark,
  where four brushes draw by themselves; while it is chosen the header has
  Palette, its three inks (Lagoon, Ember, Orchard or Dusk) or Custom…, and
  Swirl, how much its small whirls spin up, above Play; Custom… starts from
  the palette shown before it and opens a sheet, which Edit… beside the menu
  opens again, with a preview over Background, a color well, and Colors, one
  to six color wells with + and − to add or remove the last one, each well
  opening the color panel and changing the desktop as it changes; the
  preview, the header and the tile show the inks as dots over the background
  until the daemon has made a still of the ink in those colors, which the
  pane looks for every half second; then Shadertoy-style
  GLSL `.frag` files, which the daemon draws every frame with `iResolution`
  and `iTime`, as malaysia-main's Tide), [Shaders](#shaders), drawn over any
  wallpaper (led by Add Shader…, which copies `.frag` files into the shaders
  folder; then None, Snow, Black Hole and each file, whose right-click offers Move to
  Trash; while Snow is chosen, Options… opens a sheet with a live preview
  that the pointer stirs, Weather, Amount, Wind, Settle on windows and the
  Dock, Draw the snow with each window, and React to the pointer; while Black
  Hole is chosen, it opens one with a live preview where the hole is placed by
  dragging it or with the arrow keys, Behind the hole, Color of the light, five
  swatches and a color well, Size, Bend, Tilt, Size of the disc, Brightness,
  and One side brighter, as in reality), Your
  Photos (led by Add Photo…, which opens the FileChooser portal and whose
  right-click offers Add Folder… and Empty Collection…),
  a row for each added folder with its Remove button, Pictures,
  Videos and Colors, round swatches led by Shuffle and a + that opens the
  color panel and adds one color before the others, the one the panel holds
  when it closes, while the desktop follows each change (a right-click
  on a color added that way offers Remove Color), each with Show All when it
  has more than fits. Your Photos and Colors start with Shuffle, which
  changes the wallpaper when logging in, every hour or every day, never to
  the one shown; so does each folder's row and each collection's. A
  collection is a named set of folders and single images, made and changed
  in a sheet (Name, Contents with a remove button per source, Add Folder…,
  Add Images…, Delete Collection), with its own row and Edit… button; a
  right-click on a tile of Your Photos offers Remove; under the rows, the
  number of folders and collections. A click shows the
  wallpaper at once; a dynamic tile has a half-circle badge, a video a
  play badge and an animated one a code badge. Show on all Spaces, under the name, is on while the Desktop
  showing Settings uses the shared wallpaper; turned off, that Desktop keeps
  its own, and every choice made there applies to it alone.
- **Displays,** laid out as macOS 27's: a monitor for each display with a
  live miniature of its wallpaper and its name in bold, where a click picks
  the display the pane shows, then Use as, Resolution with Show
  all resolutions, Refresh rate, Rotation, Advanced… and Night Shift….
  Resolution lists the sizes the display looks like at each scale it
  supports, the automatic one marked Default; Refresh rate lists Variable
  when the display has adaptive sync and the rates of its native mode,
  fastest first. A new resolution, refresh rate, scale or rotation applies
  at once and an alert asks “Keep this display setting?”: Revert, Escape or
  15 seconds without an answer bring the previous one back, as macOS, GNOME
  and KDE do. A display with a kernel backlight also has Brightness, set
  through logind.
- **Menu Bar:** Recent documents, applications and servers, then under Menu
  Bar Options Clock Options… (day of the week, date, 24-hour time, AM/PM) and
  a row per status item with Show When Active or Always Show.
- **Desktop & Dock:** the Dock's Size and Magnification sliders, Position on
  screen, Minimize windows using (Genie or Scale), Double-click a window's
  title bar to (Zoom, Minimize or Do Nothing; GTK's own title bars follow it
  through the settings portal), Minimize windows into
  application icon, Automatically hide and show the Dock, Animate opening
  applications, Show indicators for open applications and Show suggested and
  recent apps in Dock, all in `dock.domain`; under Widgets, Show widgets on
  desktop and Dim widgets on desktop, in `widgets.domain`; under Mission Control,
  Automatically rearrange Spaces based on most recent use and When switching
  to an application, switch to a Space with open windows for the application
  and Drag windows to top of screen to enter Mission Control.
- **Notifications:** Show previews, Show notifications when the screen is
  locked, and per app Allow notifications, the pictured
  Desktop, Notification Center and Lock Screen places, the Temporary or
  Persistent style, urgent notifications, badges, sound, previews and grouping.
- **Focus:** Do Not Disturb and, from Add Focus…, Sleep, Work and
  Personal. Each has the apps it allows or silences, whether urgent
  notifications come through, and schedules by time and weekday.
- **Sound** on PipeWire or PulseAudio (`pactl`, `paplay`, `parec`): the alert
  sound, from the installed freedesktop sound themes, its volume and its
  device; interface sounds (the screenshot shutter, and GTK 3's event sounds
  through the settings portal); volume feedback; and the output and input
  devices with volume, mute, balance and the input's level. The row at the
  bottom of the pane says whether Sound Enhancements are on, and with which
  preset, and opens their page: an equalizer for everything that plays on the
  selected output. It has a switch, off at first, with the output's name; the
  presets Flat, Bass, Voice, Cinema and Night, each a curve with its own
  preamp; Bass and Treble (shelves at 200 Hz and 4 kHz); and a preamp and ten
  bands from 32 Hz to 16 kHz. Each goes from −12 to 12 dB in whole steps, a
  double click returns it to 0 and Reset returns the preamp and the bands.
  Moving the preamp or a band leaves no preset chosen (`custom` in the
  settings). Import… reads the parametric text of Equalizer APO and AutoEq
  (`Preamp: -6.4 dB`, `Filter 1: ON PK Fc 105 Hz Gain 6.5 dB Q 0.70`, with
  PK, LSC and HSC) and plays its filters as written, up to 64; the ones on a
  band show on its fader and the page says how many do not. A file with
  anything else, or with a gain beyond 12 dB, is refused whole. Boost goes from 0 to 150 % in steps of 5; a limiter keeps what
  Boost or an effect raised under −1 dBFS, or at the level the sound had
  before them when that was higher, and what the equalizer raised under
  0 dBFS, so with every control at rest the sound leaves as it came. The Effects
  are Ambience, a small room's reverberation, and Clarity, the treble above
  3 kHz added back softly saturated, both from 0 to 100 %, and Night Mode,
  which lowers loud sounds and raises quiet ones. Choosing the Night preset
  turns Night Mode on and choosing another preset turns it off. Surround
  Sound, for headphones, takes up to 7.1 and plays each speaker to both ears
  as heard from its place around the head, with MIT's KEMAR measurements,
  which the package installs; choosing Cinema turns it on and another preset
  off. Its row shows only where they are installed. Volume per
  App lists each app that is playing with its volume and its output; an app
  sent to an output other than the selected one plays there without the
  enhancements. Apps keep playing to the real output and no new device shows in
  any list. It needs PipeWire with WirePlumber 0.5 or later; on PulseAudio
  the page says so. The same controls are a page of the menu bar's Sound
  panel and of Control Center's Sound.
- **General:** About, Storage, Date & Time, Language & Region and Login Items,
  over hostnamed, timedated and localed.
- **Haibara:** which results it shows, Clear Search
  History…, Index files and the folders it leaves out.
- **Screen Time:** App & Website Activity (off until turned on), usage by app,
  app limits, downtime and the apps always allowed. A limit or downtime only
  sends a notification.
- **Lock Screen:** when the display turns off on battery and on the power
  adapter, when the password is asked for, the user's name and photo, a message
  and the Sleep, Restart and Shut Down buttons. AI apps' tools cannot change the
  times or the buttons.
- **Privacy & Security:** Location Services, for which `malaysia-prefsd` is
  GeoClue's agent; the permissions apps got through the desktop portal; AI
  apps; and whether the disk is encrypted and a firewall runs. Outside NixOS,
  add `org.malaysia.Preferences` to the agent whitelist in `geoclue.conf`.
- **Password** changes the login password through the system's `passwd`. With a
  reader that fprintd knows, it is Touch ID & Password and adds or removes
  fingerprints.
- **Users & Groups** on AccountsService: names, administrators, new and deleted
  users, another user's password, the login shell in Advanced Options
  (right-click the user), and automatic login where the login screen is GDM or
  LightDM. Groups are created, given members and deleted with the system's
  `groupadd`, `gpasswd` and `groupdel` through `pkexec`. A press on a picture
  opens macOS's picker: one of 27 characters, with its Pose tab of 12 faces and
  its Style tab of macOS's 18 gradients, the initials in any installed font on
  one of 26 colors, an emoji on a color, a photo taken with the camera, the
  pictures of the Pictures folder or any file, chosen or dropped on the
  preview, and Suggestions, moved and zoomed in a circle.
  The characters are Google's Noto Emoji in 3D with their eyes and mouth drawn
  again for each pose, installed in `malaysia/characters` of a data folder.
  Suggestions has twenty-four pictures drawn for Malaysia, installed in
  `share/pixmaps/faces`, where GNOME's Settings looks too, and those of the
  system in `pixmaps/faces` and `plasma/avatars`. The camera is read through
  V4L2, only while its section is open, and shown as a mirror. The picture is
  saved as the account's icon, which GNOME, Plasma and the login screens also
  read and write, so a picture set there shows here too. Your own is also
  copied to `~/.face`, for the programs that read only that file, and an older
  `~/.face` or `~/.face.icon` is set aside as `.bak`, since SDDM shows the
  second before the account's icon. System Settings' sidebar, the lock screen
  and Fast User Switching show the picture; without one, the initials.
- **Internet Accounts** on GNOME Online Accounts: the accounts it holds, what
  each is used for, and new Microsoft 365, mail, Nextcloud and WebDAV
  accounts. Microsoft 365 is signed in to in the browser: Settings opens
  Microsoft's page with the app id of GNOME Online Accounts, takes the answer
  on the `org.gnome.OnlineAccounts.OAuth2` name GNOME's own handler calls, and
  stores the account there. The files of a OneDrive, Nextcloud or WebDAV
  account show in Fushi's sidebar, mounted by GVfs. Google Drive does not:
  GNOME Online Accounts and GVfs dropped it.
- **Game Mode** turns on while a game fills the screen in front. It holds the
  performance power profile, registers the game with
  [GameMode](https://github.com/FeralInteractive/gamemode) (the user must be in
  the `gamemode` group), gives it more processor time, turns on Do Not Disturb
  and pauses Haibara's indexing. Each game can be left out.
- **Keyboard:** Key repeat rate, Delay until repeat, Modifier Keys…,
  Keyboard Shortcuts… (the [shortcuts](#keys-and-gestures) by group, each with
  a checkbox and keys to change), which keyboard the shortcuts are shown for,
  and up to four input sources. With an Apple keyboard on the `hid_apple`
  driver, also «Use F1, F2, etc. keys as standard function keys».
- **Mouse** and **Trackpad,** each shown while such a device is connected:
  tracking and scrolling speed, natural scrolling, secondary click, and
  pointer acceleration for a mouse or the gestures for a trackpad.
- **Game Controllers,** shown while a controller is connected: each
  controller's name, its battery level when it reports one, and a drawing
  whose buttons, sticks, triggers and D-pad follow what you press. If the
  session has no permission to read the controller, the pane says so.
- **Printers & Scanners** on CUPS: printers with their model, supply levels and
  queue, and the ones nearby. Printer Queue… opens [Print Center](#printing).

Its search field lists pane, row and section titles; focused and empty it
shows Suggestions (the panes visited most) and Recents (the last ten). The
rows that scroll past the field end in a straight line at its foot, as macOS's.

### macOS apps

[Darling](https://www.darlinghq.org) runs macOS apps on Linux. Malaysia does
not ship it; `malaysia-darling` makes those apps known to the desktop and
starts them.

- `malaysia-darling sync [folder…]` reads every `.app` bundle in the folders
  and writes one desktop entry per app into `$XDG_DATA_HOME/applications`
  and its icon, as a PNG file, into `$XDG_DATA_HOME/malaysia-darling`, so
  the Dock and Haibara list the app as any other. With no folder it reads
  `~/Applications` and `Applications` in the Darling prefix (`$DPREFIX`,
  else `~/.darling`). It removes the entry of a bundle that is gone, and
  never replaces an entry it did not write or hides one of a system folder:
  such an app is reported and skipped.
- `malaysia-darling open <app> [file…]` starts the app with `darling open`,
  taking `darling` from `PATH` and then from `/opt/darling/bin`. When
  Darling is missing, or the program has no part this computer runs (an
  Apple silicon app on an x86_64 computer), it starts nothing and says why
  on the terminal and in a notification.
- `malaysia-darling info <app>` prints what the other two read and the
  command `open` would run.

The bundle's `Info.plist`, XML or binary, gives the name
(`CFBundleDisplayName`, then `CFBundleName`), the program
(`CFBundleExecutable`, else the bundle's own name), the identifier, the
version, the document kinds and the icon (`CFBundleIconFile`, else the only
`.icns` file in `Resources`); the first bytes of the program give the
processors it is built for. The icon is the widest PNG picture of the
`.icns` file. The entry is `<program>.desktop` and carries the name above,
because a Darling window's `app_id` is its process name and Darling titles
the app's own first menu with that name: the Dock then matches the windows
to the entry, Force Quit finds the process, and the menu bar joins that menu
with its own.

### Design decisions

These decisions were made on 2026-11-25 and 2026-12-10;
[ROADMAP.md](ROADMAP.md#not-built-yet) lists the parts not built yet.

| Part | Decision |
|---|---|
| System services | Hand-written `zbus` proxies to NetworkManager, BlueZ, UPower, power-profiles-daemon, GeoClue, logind, localed and accountsservice, in the crate `services`; UDisks2 through BarrierKit's `simple::disks`, as Fushi. |
| Start | systemd user units for the shell components and the wallpaper; Haibara, `haibarad`, `malaysia-prefsd` and `malaysia-accessibility` are D-Bus activated; the compositor starts `lock` and `xwayland-satellite`. |
| Agents | An `auth` component: polkit agent (built), NetworkManager secret agent, BlueZ agent and keyring prompter. |
| Notifications | Own `org.freedesktop.Notifications` server (spec 1.3). |
| Secrets | `oo7-daemon` with `pam_oo7`; `gnome-keyring` as fallback. |
| Audio | The `pipewire` crate; `pipewire-pulse` as fallback. |
| Portal | Own backend. Its picker is the permission to capture. |
| Screenshots | The compositor takes the pictures and serves `ext-image-copy-capture` and the Screenshot portal; the toolbar is a shell component and the recorder, `malaysia-record`, a client of its own. |
| Lock screen | The `lock` client on `ext-session-lock`, with PAM. If it dies, the screen stays locked. |
| Clipboard | Data control in the compositor, not served yet; history lives in Haibara, off by default. |
| Privileged protocols | Hidden from clients that come through the security context, such as Flatpak. |
| X11 apps | `xwayland-satellite` with `nix/xwayland-satellite-window-geometry.patch`, so that apps that draw their own shadow, such as OnlyOffice, get the border and the shadow at their edge, GTK apps such as Firefox draw no second border inside it, and WPS Office opens in a window instead of full screen. |
| Displays | Hand-written output management; night light through the gamma table. |
| Idle | `ext-idle-notify`, idle inhibit, logind's idle hint, `org.freedesktop.ScreenSaver`. |
| Keyboard | The compositor applies the xkb layout, defaulting to localed's. |
| Settings | One process owns the settings files and announces changes on D-Bus. |

## Build

1. Enter the development shell: `nix develop`.
2. Build: `cargo build`.

The compositor needs Linux. To build the package, run `nix build`. The flake
builds it with [crane](https://crane.dev) in two derivations: the
dependencies, rebuilt only when `Cargo.lock`, the toolchain or nixpkgs change,
and the workspace on top of them, so a change to Malaysia's code rebuilds only
the workspace. The package does not run the tests; the [check](#check) does.

## Run

### Run nested

1. In a Wayland session, run `nix develop -c ./dev.sh demo`, or
   `nix develop -c ./dev.sh demo ~/Pictures/wallpaper.heic` to show a
   wallpaper.
2. Start more clients with the socket that `dev.sh` prints, for example
   `WAYLAND_DISPLAY=wayland-1 foot`.
3. To quit, close the window or press Ctrl+C.

`dev.sh` builds and starts, on a session bus of its own, the compositor, the
menu bar, [Greetings](#greetings) until it is done and then the Dock, Haibara,
the notifications and the widgets, `malaysia-sound`, `foot` and, when given a
picture, the wallpaper, with the built binaries on `PATH`. It serves
`haibarad` and `malaysia-prefsd` by D-Bus activation, the desktop entries and the Malaysia icons,
and Fushi when its D-Bus service file is installed. Its bus starts without
the host's `WAYLAND_DISPLAY` and `DISPLAY` and gets the nested ones, and its
document portal mounts in `$XDG_RUNTIME_DIR/malaysia/demo`, not over the
host's. It works on copies of the configuration and data folders, made in
that folder at each start unless `MALAYSIA_CONFIG_DIR` or `MALAYSIA_DATA_DIR`
is set, and keeps its display files there (`MALAYSIA_RUNTIME_DIR`), so a
running Malaysia session keeps its own. When it ends it stops every process
on its bus. The log is
`$XDG_RUNTIME_DIR/malaysia/demo.log`.

On NixOS it draws with the system's graphics drivers, from
`/run/opengl-driver`; elsewhere with the development shell's Mesa.

`MALAYSIA_NESTED_SECOND_OUTPUT=1600x900` adds a second display of that size
to the right of the window. It is not shown, but clients see it, the pointer
and windows cross onto it, and `grim -o unseen` captures it. Each `SIGUSR1`
to the compositor unplugs it or plugs it back in.

`cargo run` runs the compositor alone. It logs the backend it chose, its
socket name and why it stops.

### Run directly on a display

1. Check the [requirements](#requirements-on-a-real-machine).
2. Switch to a free TTY and log in.
3. Start a terminal after the compositor, keep the log and stop after two
   minutes in case the keyboard does not answer:

   ```sh
   (sleep 3; WAYLAND_DISPLAY=wayland-1 foot) &
   timeout 120 malaysia-compositor >~/malaysia.log 2>&1
   ```

The compositor runs on one GPU: the boot GPU, or the first one with a
connected display when the boot GPU has none. To pick another, pass it:
`cargo run -- /dev/dri/card0`, or `malaysia-session /dev/dri/card0` for the
whole session. AMD, Intel and nouveau share one path; the proprietary NVIDIA
driver has its own, in testing: it has run on one RTX 3060. The compositor
lights every connected display as one extended desktop, as GNOME does
without a saved layout. The built-in panel (eDP, LVDS or DSI), or else the
first display by name, is the main display, at the top left. The others
follow to its right, aligned at the top, each with its own scale, refresh
rate and frame clock. Desktops span every display, as KWin's do. Every
display has its own menu bar, which slides down from above the top edge
when the display lights; the bars share one `pactl subscribe`, one watch of
each D-Bus service and one Fushi restart loop. Expansion opens on every display at once, each
showing its own windows, with the Spaces bar on the main display. The active display is the one with the
keyboard focus, or else the pointer, as macOS's active menu bar: new
windows open on it, centred or cascaded from the app's last window there and
cut to its work area when they open larger than it, a
dialog opens over its parent, and Haibara and the other shell panels that
asked for no display open on it. Tiling and popups keep to the work area of
their own window's display. Full screen, from the green button or
Ctrl+Alt+F, fills the window's own display and leaves the others blank, as
macOS does when displays do not have separate Spaces; Split View stays on the
main display. The Dock starts
there and moves to another display when the pointer pushes against its
edge. The
wallpaper and Fushi's desktop show on each display. A display plugged in
while Malaysia runs lights up at the right end, on any connector (HDMI,
DisplayPort, USB-C, DVI, VGA or MST). One that finds no free CRTC is logged
and lit once another display frees one. When one is unplugged, the
windows on it move to the main display, keeping their relative place, as
mutter moves them.

A monitor is known by its EDID's vendor, name and serial
(`AUS VG27WQ3B T6LMTF141794`), so its scale and refresh rate follow it to any
port; one without a serial, or with the same serial as another lit display, adds
its connector (`BOE 0x0a2b @eDP-1`), and one
without an EDID is its connector (`DP-1`, nested `winit` and `unseen`).
Settings stores the scale, the mode and the refresh rate under that name.
Settings › Displays › Resolution is a list of the sizes the display looks
like, largest first, on a display whose automatic scale is 1 or with
Advanced… › Show resolutions as list, and otherwise a row of up to five
thumbnails from Larger Text to More Space; both start with up to five
choices that include the default. Show all resolutions lists every scale and
the display's modes, and the chosen mode's size sets the scales and refresh
rates offered. A setup is its
monitors' names, sorted and joined by `+`; a `[layout."<setup>"]` table in
`displays.domain` places those monitors and picks the main one, as GNOME's
`monitors.xml` keeps one configuration per set of monitors. The main display
always sits at the origin and the others keep their place around it. A
setup with no layout takes the layout that places the most of its monitors,
at least two, keeps their places and adds the rest at the right, as KWin
reuses what it knows of each output; with none it gets the default
arrangement. Edits apply live:

```toml
[layout."AUS VG27WQ3B T6LMTF141794+BOE 0x0a2b @eDP-1"]
main = "AUS VG27WQ3B T6LMTF141794"
at = { "AUS VG27WQ3B T6LMTF141794" = [0, 0], "BOE 0x0a2b @eDP-1" = [2560, 400] }
```

Settings › Displays draws the displays where they are, each with its size and
rotation, the main one with a white menu bar. A built-in panel (`eDP-`,
`LVDS-` or `DSI-`) is named Built-in Display and has the outline of a laptop,
any other its connector and the outline of a monitor, upright or on its side.
A monitor that rests on another display has no stand, and a display that is
rotated turns on its stand, unless Reduce Motion is on. A click chooses the display that
the rest of the pane changes, as does the Display pop-up, which also lists the
mirrors. A drag moves a display and writes that table when it is dropped, as
in GNOME and KDE, with no sheet to confirm: it lands touching the nearest edge
of another along at least a quarter of it, lining up with its top, bottom or
centre (or its left, right or centre above and below) when dropped near it.
The white menu bar dragged to another display makes it the main one. The
compositor joins displays that a layout, a rotation or a scale leaves apart or
on top of each other, so the pointer reaches them all, and publishes each
display's place and the main one in `$XDG_RUNTIME_DIR/malaysia/displays.toml`
for the pane; when the arrangement changes the windows move with their
display.

Each display's Rotation pop-up (Standard, 90°, 180° or 270°) stores
`[rotation]` in `displays.domain` and the compositor turns that display's
output at once, its places, layers and windows following. Night Shift… opens
a sheet with macOS's note, a Schedule that is Off or Custom (from and to, in
time fields with arrows, shown while Custom), Turn on until tomorrow, which holds until the schedule's next end, and Colour temperature,
from Less Warm (6000 K) to More Warm (2700 K); it is stored in
`[night-shift]` and the compositor multiplies that tint into the display
filter, checking the clock once a minute. Advanced… holds Show resolutions as
list, which opens each display's resolutions as the full list.

Each display's Use as pop-up, shown when more than one display is plugged
in, makes it the main display, an extended one or a mirror of another, as
macOS's does, and writes the layout's `mirror` table (`mirror = { "<mirror>"
= "<source>" }`). A mirror sits on its source's place at the scale that fits
the source into its panel, draws the source's menu bar, Dock, wallpaper and
windows, and is skipped when the pointer or a new window looks for a display,
so it never holds a window of its own: the windows it had move to its source.
Mirroring a display that is itself a mirror mirrors that one's source, and
mirroring the main display makes its source the main one; making a source
an extended display ends the mirrors of it. A mirror is
named on its source in Settings and left out of Shift+Super+3.

Closing the lid works as macOS's closed-display mode. On power and with an
external display lit, the built-in panel turns off and its windows, the
menu bar and the Dock move to the external display, which becomes the main
one. Without power or an external display, the laptop sleeps, locked
first. Unplugging the power or the last external display while the lid is
closed puts it to sleep after 8 seconds, and so does waking it with the lid
still closed and nothing to show on. Opening the lid lights the panel again
as an extended display to the right; the external display stays the main
one. Malaysia holds logind's `handle-lid-switch` lock to do this, follows
the lid through libinput and the power source through UPower.

### Run as a login session on NixOS

1. Add the flake's module to the system and enable it:

   ```nix
   {
     inputs.malaysia.url = "github:ES-MRT/malaysia/the-culling-branch";
     outputs = { nixpkgs, malaysia, ... }: {
       nixosConfigurations.host = nixpkgs.lib.nixosSystem {
         modules = [
           malaysia.nixosModules.default
           {
             programs.malaysia.enable = true;
             services.displayManager.gdm.enable = true;
           }
         ];
       };
     };
   }
   ```

2. Rebuild the system, then choose Malaysia in the display manager's session
   menu and log in.

The module adds the Malaysia session, `xwayland-satellite` with Malaysia's patch,
`NIXOS_OZONE_WL=1` so that Chromium and Electron apps run on Wayland, `foot`,
the D-Bus services and user units of `haibarad` and `malaysia-prefsd`, Malaysia's and GTK's portals,
polkit (127 or later, whose helper socket the authentication agent uses), the `malaysia-lock` PAM service, graphics drivers and Adwaita Sans as
the default sans font. Through `system.replaceDependencies` it swaps the
system's libadwaita for the fork at
[`github.com/ES-MRT/libadwaita`](https://github.com/ES-MRT/libadwaita),
built as `nix build .#libadwaita`, which publishes an app's ☰ menu to the menu
bar without rebuilding the apps. It also loads `appmenu-gtk-module`
(`nix build .#appmenu-gtk-module`) into GTK 3 apps through `GTK_MODULES`, with
its settings schema on `XDG_DATA_DIRS`, so a GTK 3 window's `GtkMenuBar` reaches
the menu bar too, puts `libdbusmenu-glib` on `LD_LIBRARY_PATH`, which Electron
loads to publish its menu, and installs Malaysia's Qt platform theme for Qt 5 and 6
(`nix build .#qt6-platformtheme`, `.#qt5-platformtheme`), which
`malaysia-session` loads with `QT_QPA_PLATFORMTHEME=malaysia` and whose base,
Qt's generic Unix theme, publishes a Qt app's menus over D-Bus, with Breeze's
icons installed; QGnomePlatform's `gnome` theme publishes none; the patch in `nix/` makes it hand its menus to `gtk_shell1`
after the window is realized, when GDK has the Wayland surface. It installs [Fushi](https://github.com/ES-MRT/fushi), linked as `bin/fushi` in Malaysia's package so that the compositor lets it draw the desktop, and
the [Malaysia icon theme](https://github.com/ES-MRT/malaysia-icon-theme)
(`nix build .#icon-theme`) with the Adwaita one it inherits, both at the
revisions `flake.nix` pins. `programs.malaysia.fushi.package` and
`programs.malaysia.iconTheme.package` take another package, or `null` for none.
Until a wallpaper is chosen in Settings, `environment.sessionVariables.MALAYSIA_WALLPAPER`
names the picture or video shown.

The session runs `malaysia-session`. It refuses to start while another
graphical session of the same user is running, as `niri-session` does. It
sets `XDG_CURRENT_DESKTOP`, `XDG_SESSION_DESKTOP` and `XDG_SESSION_TYPE`,
takes localed's X11 layout when it has one, and picks the Malaysia icon theme
for GTK 4 through a `settings.ini` of its own in `XDG_CONFIG_DIRS`. It starts
the compositor on DRM with `WAYLAND_DISPLAY` and `DISPLAY` unset, hands the
compositor's values to D-Bus activation and the systemd user manager, and
starts `malaysia-session.target`, which brings up `graphical-session.target`
`malaysia-wallpaper.service`, `malaysia-sound.service` and one `malaysia-shell@<component>.service` for
the menu bar, Greetings and the authentication agent; `malaysia-desktop.path` starts
`malaysia-desktop.target`, with the Dock, the notifications and the widgets, once
`greetings-done` exists. Its `malaysia-login-items.service` opens once the apps with an entry
in `~/.config/autostart`, where Open at Login links them, unless `Hidden`,
`X-GNOME-Autostart-enabled=false`, `OnlyShowIn` or `NotShowIn` leaves them out; those of
`/etc/xdg/autostart` are not opened. The wallpaper gets `MALAYSIA_WALLPAPER` when set; one
that fails to start does not end the login. systemd restarts a component that crashes, after one second at first and
up to thirty between tries. When the
compositor ends, the script stops the target and puts back the user manager's
values. The log is `$XDG_RUNTIME_DIR/malaysia/session.log`, and the previous
session's `session.log.old`.

### Run in the vm.sh box

On a Mac, use the Linux box of `vm.sh`: aarch64 Linux with Nix, a virtual KMS
display at `/dev/dri/card0` and a headless sway with VNC on
`vnc://127.0.0.1:5901`.

1. Start the box: `./vm.sh up`.
2. Run the compositor directly on vkms:
   `./vm.sh run nix develop -c cargo run -- /dev/dri/card0`, or nested in sway:
   `./vm.sh run nix develop -c cargo run`.
3. Capture the vkms screen: `./vm.sh shot /tmp/screen.png`.
4. Stop the box: `./vm.sh down`.

The box has 1 GB of shared memory; a box made before that keeps 64 MB until it
is created again. `./vm.sh up` also installs the XDG user folders,
`xdg-desktop-portal-gtk`, an icon theme that falls back from Adwaita to
AdwaitaLegacy to hicolor, and Noto and DejaVu fonts.

## Check

1. Run the static checks and tests:

   ```sh
   nix develop -c cargo fmt --check
   nix develop -c cargo clippy -- -D warnings
   nix develop -c cargo test
   ```

   `nix develop -c cargo test -p settings --bin malaysia-sound -- --ignored` also checks
   Sound Enhancements for real: it starts a PipeWire and a WirePlumber of its
   own with a null output, plays tones into it and measures them at that
   output, with them off, with Bass or Treble at 6 dB, with Boost at 150 %
   and off again. Its
   WirePlumber has the audio hardware turned off, so it makes no sound and
   leaves the session's audio alone.

2. Run the NixOS machine check: `nix build .#checks.<system>.vm`. On a Mac,
   run `./vm.sh test /tmp/shots` to get its screenshots.
3. Run the session check: `nix build .#checks.<system>.session`.

The machine check boots NixOS, logs a user in on a TTY and runs the
compositor on the virtual GPU. It types into a terminal, moves the cursor,
switches VT and back, uses a text editor's menu, full screen and Split View,
opens Expansion by request and by a three-finger swipe on a virtual touchpad,
adds a Desktop and goes to it. A second machine with a 1600x900 panel checks
that the compositor picks scale 5/3.

The session check boots NixOS with the module and GDM, which logs a user in
to Malaysia. It checks that `malaysia-session` starts the compositor and the
shell with `XDG_CURRENT_DESKTOP=malaysia:X-Malaysia`, that the Dock, Haibara,
the notifications and the widgets wait for Greetings' mark and start once it exists, that
`graphical-session.target` is active with the compositor's
`WAYLAND_DISPLAY`, that an X11 client connects to `DISPLAY`, that the input,
selection and security context globals are served on DRM, that a second
`malaysia-session` refuses to start, that a crashed Dock is restarted, that
`loginctl lock-session` locks the screen and sets `LockedHint`, that a wrong
password leaves it locked and the right one unlocks it, that
`loginctl unlock-session` unlocks it, that the sleep inhibitor is held, that
short idle times lock the screen and turn the display off and a key turns it
back on, and that ending the session takes `WAYLAND_DISPLAY` out of the user
manager.

The menu bar's tray is tested with `malaysia-shell tray-item`, never with
third-party apps. `malaysia-shell tray-item <case>` registers on the session
bus and prints each call it gets. The cases are `symbolic`, `colour` (a color
SVG), `pixmap`, `no-menu` (only `Activate`, `SecondaryActivate`,
`ContextMenu` and `Scroll`), `status` (`NewStatus` every 4 s), `blink`
(`NewIcon`, `NewTitle` and `NewToolTip` every 4 s) and `twin` (Category
`Hardware`, Id `nm-applet`). All but `no-menu` serve a dbusmenu whose Quit
ends the process. `--id`, `--title` and `--category` override them.

## Reference

### Configuration files

The settings are TOML files named `<domain>.domain` in `~/.config/malaysia/`,
BarrierKit's store; `MALAYSIA_CONFIG_DIR` moves the folder. Settings and the
shell write them through `malaysia-prefsd`, and they can be edited by hand. A missing file or key takes
its default, and a value that does not parse falls back alone to its key's
default. Every key is read live unless the table says otherwise.

| File | Key | Values | Default |
|---|---|---|---|
| `appearance` | `color_scheme` | `light`, `dark`; `dark_tint` reads as `dark` with `dark_tint` on | `light` |
| | `dark_tint` | `true`, `false`: dark is Dark Tint, kept while light is shown | `false` |
| | `automatic_scheme`, `automatic_dark_from`, `automatic_dark_until` | `true`, `false`; hours, followed within a minute | `false`, `19`, `7` |
| | `accent_color` | `[r, g, b]` | unset: Multicolor |
| | `highlight_color` | `[r, g, b]` | unset: the accent's |
| | `wallpaper_accent` | `true`, `false` | `false` |
| | `reduced_motion` | `true`, `false`: springs land at once and a wallpaper video pauses | `false` |
| | `contrast` | `true`, `false`: Increase Contrast | `false` |
| | `reduce_transparency` | `true`, `false` | `false` |
| | `differentiate_without_color`, `show_borders`, `prefer_non_blinking_cursor` | `true`, `false` | `false` |
| | `text_size` | a value of `ctdesign::TEXT_SIZES` | `1.0` |
| | `wallpaper_tinting` | `true`, `false` | `true` |
| | `traffic_lights` | `standard`, `accent`, `wallpaper` | `standard` |
| | `button_layout` | GNOME's `button-layout`: which window buttons show and on which side, for the compositor's title bar and for GTK, libadwaita and Qt | `close,minimize,maximize:` |
| | `icon_style` | `default`, `dark`, `clear`, `tinted` | `default` |
| | `NSGlassTintAmount` | `0` clear to `1` tinted: app glass, alerts, the Dock, menus and popovers; `liquid_glass_tint` is read while it is missing | `0.5` |
| `dock` | `persistent-apps` | desktop entry ids, in order | `["org.malaysia.Fushi", "org.malaysia.Apps", "foot", "org.malaysia.Settings"]` |
| | `persistent-others` | folders shown before the Trash, in order: `path` (`~/` for home), `sort` (`added`, `name`, `modified`, `created`, `kind`), `display-as` (`stack`, `folder`), `view` (`automatic`, `fan`, `grid`, `list`) | `~/Downloads`, `added`, `stack`, `automatic` |
| | `recent-apps` | desktop entry ids; the Dock writes it | `[]` |
| | `switch-on-activate` | `true`, `false`: activating an app shows the Desktop that holds its window | `true` |
| | `mru-spaces` | `true`, `false`: that Desktop first moves beside the current one | `true` |
| | `top-window-drag` | `true`, `false`: a window held at the top edge opens Expansion | `true` |
| | `tile-by-edge-drag`, `tile-by-menu-bar-drag` | `true`, `false`: a window dragged to a side edge or a corner tiles, one dragged to the menu bar fills the screen | `true` |
| | `tile-by-option-drag` | `true`, `false`: with Alt held, a window tiles before it reaches the edge | `true` |
| | `tilesize` | 16 to 128 points | `64` |
| | `magnification`, `largesize` | `true`, `false`; 16 to 128 points | `false`, `128` |
| | `orientation` | `left`, `bottom`, `right` | `bottom` |
| | `mineffect` | `genie`, `scale`, `suck` | `genie` |
| | `action-on-double-click` | `zoom`, `minimize`, `none`: what a double click on a title bar does | `zoom` |
| | `minimize-to-application` | `true`, `false` | `false` |
| | `autohide`, `autohide-delay`, `autohide-time-modifier` | `true`, `false`; seconds; seconds of the slide, 0.5 is 280 ms | `false`, `0.2`, `0.5` |
| | `launchanim`, `show-process-indicators`, `show-recents` | `true`, `false` | `true` |
| `menubar` | `wifi`; `battery`, `haibara` | `true`, `false` | `false`; `true` |
| | `bluetooth`, `vpn`, `keyboard-brightness`, `fast-user-switching`, `battery-percentage` | `true`, `false` | `false` |
| | `focus`, `display`, `sound`, `now-playing`, `timer` | `when-active`, `always`, `never` | `when-active` |
| | `fast-user-switching-shows` | `full-name`, `account-name`, `icon` | `full-name` |
| | `clock-day-of-week`, `clock-date`, `clock-am-pm`, `clock-24-hour` | `true`, `false` | `true`, `true`, `true`, `false` |
| | `recent-items` | 0 to 50: the apps, documents and servers each part of Recent Items shows | `10` |
| | `large-text` | `true`, `false`: the menus' titles and the clock at 15 points (Settings › Accessibility › Display › Menu bar size) | `false` |
| `control-center` | `modules` | tables of `control`, `size` (`small`, `medium`, `large`, `wide`) and an optional `cell` | macOS 27's: Wi‑Fi, Now Playing, Bluetooth, AirDrop, Stage Manager, Screen Mirroring, Dark Mode, Dock hiding, Focus, Display, Sound |
| | `pages` | Control Center's further pages, each a list shaped as `modules` | `[]` |
| `notifications` | `previews` | `always`, `when-unlocked`, `never` | `when-unlocked` |
| | `lock-screen` | `true`, `false`: notifications show while the screen is locked | `true` |
| | `apps.<id>` | `allow`, `desktop`, `center`, `lock-screen`, `urgent`, `badge`, `sound`; `style` (`temporary`, `persistent`); `previews` (`default` or as above); `grouping` (`automatic`, `off`) | `true`, `temporary`, `default`, `automatic` |
| `focus` | `manual`, `manual-until` | the Focus turned on by hand and when it ends, in seconds since 1970; the desktop keeps them | none |
| | `modes.<focus>` | `apps`; `silences` (`apps` are the silenced ones instead of the allowed ones); `urgent`; `schedules`, tables of `on`, `from` and `to` (minutes of the day) and `days` from Sunday | none, `false`, `true`, one that is off |
| `sound` | `alert-sound` | a sound of an installed sound theme | `bell` |
| | `effects-output` | the device alerts play on | the selected output |
| | `alert-volume` | 0 to 1 | `1` |
| | `interface-sounds`, `volume-feedback` | `true`, `false` | `true`, `false` |
| | `enhancements.enabled` | `true`, `false` | `false` |
| | `enhancements.preset` | `flat`, `bass`, `voice`, `cinema`, `night`, `custom` | `flat` |
| | `enhancements.bass`, `enhancements.treble` | −12 to 12, in dB | `0` |
| | `enhancements.preamp` | the preamp of the `custom` preset, −12 to 12, in dB | `0` |
| | `enhancements.equalizer` | the filters of the `custom` preset, at most 64: tables of `type` (`peaking`, `low-shelf`, `high-shelf`), `frequency` (20 to 20000 Hz), `gain` (−12 to 12 dB) and `q` (0.1 to 10) | ten flat `peaking` bands |
| | `enhancements.boost`, `enhancements.clarity`, `enhancements.ambience` | 0 to 150, 0 to 100 and 0 to 100, in percent | `100`, `0`, `0` |
| | `enhancements.night`, `enhancements.surround` | `true`, `false` | `false` |
| `screen-time` | `app-activity` | `true`, `false`; the domain also keeps the limits, the downtime and the apps always allowed | `false` |
| `game-mode` | `mode` | `automatic`, `on`, `off` | `automatic` |
| | `performance-profile`, `silence-notifications`, `pause-indexing` | `true`, `false` | `true` |
| | `games.<id>` | `name`, `icon`, `on`; the desktop adds each game | `on` `true` |
| `widgets` | `on-desktop` | `true`, `false` | `true` |
| | `dim` | `automatically`, `always`, `never` | `automatically` |
| | `notification-center` | a list of `kind` (`battery`, `calendar`, `date`, `clock`, `city`, `city-digital`, `world-clock`, `photos`, `album`, `forecast`, `daily-forecast`, `weather-details`, `sunrise-and-sunset`, `uv-index`, `next-hour-rain`, `air-quality`, `symbol`, `watchlist`, `news`, `podcasts`, `now-playing`, `top-albums`, `movies`, `up-next`, `events`, `reminders`, `note`, `notes`, `quick-note`, `contact`, `journal`, `reading-list`, `shortcuts`, `screen-time`, `tips`), `size` (`small`, `medium`, `large`, `extra-large`) and, for a city's clock or a forecast, `cities`, four time zones of which a single city is the first; `source`, what it shows: a folder in Pictures, a file's name, a news site, or symbols joined by commas | none |
| | `displays` | tables by display identity, each such a list with `at` | none |
| `energy` | `low-power-mode` | `never`, `always`, `on-battery`, `on-adapter` | `never` |
| `wifi` | `ask-to-join-networks`, `ask-to-join-hotspots` | `off`, `notify`, `ask`; `never`, `ask`, `automatic` | `notify`, `ask` (stored only) |
| `keyboard` | `repeat-delay`, `repeat-rate` | milliseconds; keys per second, `0` off | `200`, `25` |
| | `caps-lock-key`, `control-key`, `option-key`, `command-key` | the modifier each key acts as | itself |
| | `input-sources`, `switch-input-source` | up to four XKB layouts; `control-space`, `option-shift`, `caps-lock` | the system's, `control-space` |
| | `shortcuts`, `shortcuts-off` | a table from a shortcut's name to its keys, such as `minimize = "Super+m"`, holding only the changed ones; the names turned off | the [defaults](#keys-and-gestures), none |
| | `standard-function-keys` | `true`: an Apple keyboard's F1 to F12 are function keys and fn gives their printed features | `false` |
| | `key-labels` | `automatic`, `mac`, `generic`: show shortcuts as ⌃ ⌥ ⇧ ⌘ or as Ctrl, Alt, Shift, Super | `automatic` |
| `mouse`, `trackpad` | `tracking-speed`, `scroll-speed` | -1 to 1; 0.25 to 1.75 | `0`, `1` |
| `mouse` | `natural-scrolling`, `acceleration` | `true`, `false` | `false`, `true` |
| | `secondary-click` | `right`, `left`: the button that opens menus | `right` |
| `trackpad` | `swipe-between-desktops`, `mission-control` | `off`, `three`, `four` fingers | `three` |
| | `tap-to-click`, `natural-scrolling` | `true`, `false`; directly on a display | `true` |
| | `secondary-click` | `two-fingers`, `bottom-right-corner` | `two-fingers` |
| `accessibility` | `shake-to-locate` | `true`, `false`: the pointer grows while shaken | `true` |
| | `pointer-size` | 1 to 4 | `1` |
| | `invert-colors`, `color-filters` | `true`, `false` | `false` |
| | `color-filter` | `grayscale`, `red-green`, `green-red`, `blue-yellow`, `color-tint` | `grayscale` |
| | `color-tint` | `[r, g, b]` | `[1, 0, 0]` |
| | `color-filter-intensity`, `display-contrast` | 0.15 to 1; 1 to 2 | `1`, `1` |
| | `zoom-scroll` | `true`, `false`: Control and the wheel zoom the screen | `false` |
| | `zoom-minimum`, `zoom-maximum` | 1 to 20 times | `1`, `10` |
| | `sticky-keys` | `true`, `false`: a tapped modifier stays down until the next key | `false` |
| | `sticky-keys-shortcut` | `true`, `false`: five presses of Shift turn `sticky-keys` on or off, never while locked | `false` |
| | `sticky-keys-display` | `true`, `false`: show the keys held down | `true` |
| | `slow-keys`, `slow-keys-delay` | `true`, `false`; 0.1 to 2 seconds | `false`, `0.25` |
| | `mouse-keys` | `true`, `false`: the number pad and some letters move the pointer | `false` |
| | `mouse-keys-shortcut` | `true`, `false`: five presses of Option turn `mouse-keys` on or off, never while locked | `false` |
| | `mouse-keys-delay`, `mouse-keys-speed` | 0.1 to 2 seconds; 100 to 3000 points a second | `0.5`, `1000` |
| | `shortcut-features` | a list of `zoom`, `invert-colors`, `color-filters`, `increase-contrast`, `reduce-transparency`, `reduce-motion`, `sticky-keys`, `slow-keys` and `mouse-keys`: what the accessibility shortcut turns on and off | all |
| | | a key missing here is read from its old snake_case name in `appearance` | |
| `displays` | `refresh` | a table of monitor to `variable` or a rate in millihertz | `variable` when offered, else the fastest rate |
| | `mode`, `rotation` | tables of monitor to `[width, height]` in pixels, and to `0`, `90`, `180` or `270` degrees | the monitor's own, `0` |
| | `resolutions-as-list` | `true`, `false`: Settings lists every resolution instead of a few sizes | `false` |
| | `scale` | a table of monitor to a scale such as `1.25` | mutter's rule with KWin's floor at 1.2; nested, the host's |
| | `layout` | a table of setup to `main` (a monitor) and `at` (a table of monitor to `[x, y]` in logical pixels) | the main display at the top left, the others to its right |
| `lock-screen` | `idle-timeout-seconds` | seconds without input before the screen locks, `0` never; read while `password-delay-seconds` is unset or the display never turns off | `600` |
| | `password-delay-seconds` | seconds from the display turning off to the lock, `-1` never | unset |
| | `display-sleep-battery-seconds` | `display-sleep-seconds` on battery | the same |
| | `show-user`, `show-message`, `message`, `show-power-buttons` | what the lock screen shows | `true`, `false`, empty, `false` |
| | `display-sleep-seconds` | seconds without input before the display turns off, `0` never; directly on a display | `600` |
| `screenshot` | `location` | `desktop`, `documents`, `clipboard` (screenshots only) or the path of a folder | `desktop` |
| | `timer` | `0`, `5` or `10` seconds before a capture or a recording | `0` |
| | `floating-thumbnail`, `remember-selection` | `true`, `false` | `true` |
| | `show-pointer`, `microphone` | `true`, `false` | `false` |
| | `mode`, `selection` | what the toolbar did last and the portion selected, `[x, y, width, height]`; the toolbar keeps them | `screen`, none |
| `printing` | `last-printer`, `last-used`, `presets` | the print dialog writes them: the queue used last, its settings and the saved presets by name | empty |
| `privacy` | `location-services` | `true`, `false` | `false` |
| | `agent-control` | `true`, `false`: AI apps may use the apps' tools | `false` |
| | `agent-changes-without-asking` | `true`, `false`: tools that may destroy run without the alert | `false` |
| | `agent-apps.<id>` | `name`, `icon`, `comment` (its `.desktop` entry's); `allowed`. `malaysia-mcp` adds an app the first time it lists its tools | `allowed` `false` |
| `haibara` | `excluded` | absolute folders never indexed; a change rebuilds the index | `[]` |
| | `paused` | `true`, `false`: no crawl, live changes still apply | `false` |
| | `apps`, `calculator`, `files`, `folders`, `actions`, `system-settings` | `true`, `false`: the results Haibara shows | `true` |
| | `apps-view` | `grid`, `list`: how the Apps view shows the apps | `grid` |
| `other-desktops` | `firefox-traffic-lights` | `true`, `false`: prefsd adds the traffic lights to each Firefox profile, and takes away what it added when it is `false` | `false` |
| `other-desktops` | `firefox-global-menu` | `true`, `false`: prefsd turns on Firefox's global menu in each Firefox profile, and takes away what it added when it is `false` | `false` |
| | `own-themes` | `true`, `false`: GTK and Qt apps take the themes below instead of Malaysia's tinted ones, and GTK 3 apps lose the traffic lights, which only Malaysia-Live-A/B draw | `false` |
| | `icon-pack` | an icon theme GTK and Qt share; empty gives GTK Adwaita and Qt Breeze | empty |
| | `gtk3-theme`, `qt-style`, `qt-palette`, `qt-icons` | with `own-themes`: the GTK 3 theme, the Qt style, a Qt color scheme file (`[ColorScheme]` with `active_colors`, `inactive_colors` and `disabled_colors`) and Qt's icon theme; empty is Adwaita, Fusion, the style's palette and Breeze | empty |

The compositor publishes what each display offers in
`$XDG_RUNTIME_DIR/malaysia/displays.toml`.

### Keys and gestures

Window keys put Super where macOS has fn and Alt where it has Command.
Super+Space, Super+Tab, Super+M, the app menu keys, the system menu keys and
the screenshot keys follow the key's place instead: on a Mac keyboard Super is
the Command key. The screenshot keys go by the key, not the symbol, so Shift+3
works on layouts where it types another character. The Mission Control key is
`XF86LaunchA`, what Linux reads from a Mac keyboard's F3.

The shortcuts are one table with defaults. Settings › Keyboard › Keyboard
Shortcuts… shows it by group: a checkbox turns a shortcut off, a click on its
keys and a press of the new ones changes it, a warning marks two actions with
the same keys and their groups, and Restore Defaults returns the group shown.
Show Apps, Notification Center, Do Not Disturb, Zoom, the four quarters,
Arrange in Quarters and the three shortcuts of the screen's zoom have no keys
at first, and stay off until they get some; Settings › Accessibility › Zoom
gives the last three theirs.
The compositor follows a change at once and every menu shows the keys in use.
A stored shortcut needs Control, Alt or Super, unless its key is a function
key or Print; any other binds nothing. While that
sheet records, the desktop's own shortcuts reach it as keys
(`zwp_keyboard_shortcuts_inhibit_manager_v1`), all but Lock Screen and
Force Quit. The rows from «Volume keys» to
the end of the table are fixed.

Menus, the sheet and Modifier Keys show ⌃ ⌥ ⇧ ⌘ while the keyboard used last
is Apple's and Ctrl, Alt, Shift and Super on any other. A keyboard counts as
Apple's when the kernel lists it as a full keyboard with Apple's Bluetooth
vendor, with Apple's USB vendor over Bluetooth, or with a name that starts
with «Apple»; a USB keyboard that only borrows Apple's vendor number does
not. Settings › Keyboard forces one of the two.

The volume, brightness and keyboard light keys move in sixteen steps, the
display never below its lowest lit step, and show a glass capsule at the top
right, under the menu bar, with the key's symbol and one segment per step, for
1.5 seconds after the last press. While Sound is not in the menu bar, the
Control Center icon turns into the speaker with its level for as long as the
volume's capsule shows. They, mute and the track keys are the only keys that
work while the screen is locked, as in GNOME and KDE. With «Use F1, F2, etc.
keys as standard function keys» the compositor swaps an Apple keyboard's
function row itself, each key with its printed feature; it never writes
`/sys`.

| Input | Action |
|---|---|
| Ctrl+Left, Ctrl+Right | Slide to the previous or next Desktop or Space. While a window is held by its bar, take it along. |
| Super+Space | Open or close Haibara, also over Expansion. |
| Super+Tab, Shift+Super+Tab | Open the [app switcher](#app-switcher) and go on, or back. |
| Super+key above Tab, with Shift | The next or previous window of the front app on this Desktop. |
| Ctrl+Up, Mission Control key | Open or close Expansion. |
| Ctrl+Down, Ctrl+Mission Control key | App Exposé: the front app's windows. In Expansion, close it. |
| Escape | Close Expansion or App Exposé; cancel a drag. |
| Ctrl+digit, Alt+click a thumbnail | In Expansion, go to that Desktop and stay. |
| Space | In Expansion, enlarge the window under the pointer, or return it. |
| Ctrl+Super+F, C, R | Fill the display, centre, return to the previous frame. |
| Ctrl+Super+arrow | Tile the focused window to that half. |
| Ctrl+Shift+Super+arrow | Tile the window to that half and the one below to the other. |
| Ctrl+Alt+F | Enter or leave full screen. |
| Ctrl+Alt+Left, Ctrl+Alt+Right | Make a Split View with the window below. |
| Ctrl+Super+drag inside a window | Move the window from any point of it. With the secondary or the middle button, resize it toward the third of the window the pointer is in: a corner, an edge, or nothing from the middle. Not in full screen or Split View, and not a sheet. |
| Super+M | Minimize into the Dock. |
| Shift+Super+3 | Screenshot of every display, one file each, without the pointer unless the [Screenshot toolbar](#screenshot-toolbar)'s Options show it, saved where they say, the Desktop (`XDG_DESKTOP_DIR`) at first, as macOS names it: «Screenshot 2026-12-15 at 9.04.50 PM.png», «Captura de pantalla 2026-12-15 a las 9.04.50 pm.png». |
| Ctrl+Shift+Super+3 | A screenshot of the display under the pointer, copied to the clipboard as `image/png`. |
| Shift+Super+4, Ctrl+Shift+Super+4 | Every display dims; drag over an area to save it on the Desktop, or with Ctrl copy it, while all but the area stays dim. Space before the drag picks the window under the pointer instead, and a click takes it alone with its shadow, or without the shadow with Alt held. Escape cancels. |
| Shift+Super+5, Print | Open the [Screenshot toolbar](#screenshot-toolbar). |
| Shift+Print, Ctrl+Shift+Print | As Shift+Super+3 and Ctrl+Shift+Super+3. |
| Alt+Print, Ctrl+Alt+Print | Pick a window, as Space does after Shift+Super+4, to save or to copy it. |
| Super+F11, Alt+Mission Control key, a click on the wallpaper | Show Desktop: move every window off the display, or bring them back. |
| Ctrl+F3 | Give the keyboard to the Dock. |
| Alt+Super+D | Turn the Dock's hiding on or off. |
| Alt+Super+F5 | Open Accessibility Shortcuts, or turn the only chosen feature on or off. |
| Alt+Super+8, Alt+Super+=, Alt+Super+- | Zoom the screen, or go back; zoom in; zoom out. Off until Settings › Accessibility › Zoom turns them on; + zooms in too where it has its own key. Also while locked. |
| Ctrl+wheel up, down | Zoom the screen in or out, once Settings › Accessibility › Zoom turns it on. |
| Super+H, Alt+Super+H | Hide the front app, or the others. |
| Super+Q | Quit the front app, through its own Quit item when it has one. |
| Alt+Super+Escape | Force Quit. |
| Ctrl+Super+Q | Lock Screen. |
| Shift+Super+Q, Alt+Shift+Super+Q | Log Out, with or without the alert. |
| Volume keys, mute | A sixteenth louder or quieter, which also ends a mute; mute and back. |
| Brightness keys, keyboard light keys | A sixteenth brighter or dimmer; nothing without a backlight. |
| Previous, play or pause, next | The player Now Playing follows. |
| Search key (`XF86Search`, `XF86LaunchB`) | Open or close Haibara. |
| Sleep key | On an Apple keyboard, where it is F6, turn Do Not Disturb on or off; on any other, suspend. Also while locked. |
| Three fingers up, down, sideways | Open Expansion, close it, slide the row. Only directly on a display. |
| Pointer held at the top edge | In full screen, show the menu bar, with the window's title bar right under it as one piece. Holding a window there for 180 ms opens Expansion. |
| Ctrl+Alt+Backspace | Quit the compositor, except while locked. |
| Ctrl+Alt+F1 to F12 | Switch VT, also while locked. Only directly on a display. |

In Expansion you can also drag a window onto a thumbnail or "+", drag
thumbnails to reorder them, and drop a window on a full-screen thumbnail to
make a Split View. "+" adds a Desktop at the right end of the row, after any
full-screen Space. The menu bar's Window menu adds Minimize, Zoom, Fill,
Center, Move & Resize (halves, quarters, the pairs, In Quarters and Return to
Previous Size) and Full Screen Tile.

### Protocols served

| Protocol | Notes |
|---|---|
| `wl_compositor`, `wl_shm`, `wl_output`, `wl_seat`, `wl_data_device_manager` | |
| `xdg_shell`, `xdg_activation_v1`, `xdg_wm_dialog_v1` | Modal dialogs are sheets. |
| `zxdg_exporter_v2`, `zxdg_importer_v2` | A dialog of another process, such as the portal's Save As, takes the window of the app that asked for it as its parent and opens over it, also in full screen. |
| `xdg-decoration`, `org_kde_kwin_server_decoration` | Server-side title bars. |
| `wp_fractional_scale_v1`, `wp_viewporter` | A window's preferred scale is that of the display that shows most of it. |
| `wp_cursor_shape_v1` | Directly on a display the compositor draws the shape from the Xcursor theme; nested, the host does. |
| `zxdg_output_manager_v1` (3) | The logical size of each display; `grim` and `slurp` need it. |
| `wp_presentation` | Hardware vblank times on a display, with a variable refresh under adaptive sync; nested, the time of the swap. |
| `wp_fifo_manager_v1`, `wp_commit_timing_manager_v1` | One frame for each refresh, and frames held until the time they ask for. A surface out of view (minimized, hidden, on another Space, or with the display asleep) moves on once a second, so its app never waits forever. |
| `zwp_linux_dmabuf_v1` (6) | Only with a hardware GPU. A commit waits until its buffer's GPU work is done. Directly on a display, a full-screen window is told the formats that the display shows without composing. |
| `wp_single_pixel_buffer_manager_v1`, `wl_fixes` | |
| `wp_linux_drm_syncobj_manager_v1` | Explicit sync, only directly on a display whose driver has syncobj eventfds. |
| wlr-layer-shell | Background: `malaysia-wallpaper`. Bottom: `fushi`. Top and Overlay: `malaysia-shell`. Others are closed. A surface goes on the display it asks for, else on the main display. The menu bar takes its place before the Dock, whichever opens first, so it keeps the display's full width. |
| `zwlr_foreign_toplevel_manager_v1` | Only `malaysia-shell`. |
| `org_kde_kwin_appmenu` | |
| `gtk_shell1` (4) | A GTK window's `set_dbus_properties` gives the menu bar its `org.gtk.Menus` and `org.gtk.Actions`; of two `gtk_surface1` for one surface the newest wins. The app menu and menu bar capabilities go only to a client that binds it while the menu bar runs. |
| `ext_idle_notifier_v1` (2), `zwp_idle_inhibit_manager_v1` | Idle times for `swayidle` and the like; an inhibitor holds them, the screen lock and the display sleep off while its window or layer is on a Space in view and the screen is not locked. |
| `ext_session_lock_manager_v1` | While locked only the lock surface and the pointer are drawn and keys go only to it. `locked` is sent after the first frame drawn without the desktop. A second lock is refused while the first lock client lives. |
| `ext_image_copy_capture_manager_v1`, `ext_output_image_capture_source_manager_v1` | Screen capture for `grim` and xdg-desktop-portal-wlr: the whole display into a `wl_shm` XRGB8888 or ARGB8888 buffer or, with a hardware GPU, into a dmabuf of those formats that the compositor draws straight into, with the damage since the session's last frame. The pointer is drawn in when asked, only directly on a display. |
| `zwp_primary_selection_device_manager_v1` | Middle-click paste. |
| `zwp_pointer_constraints_v1`, `zwp_relative_pointer_manager_v1` | Pointer lock and confinement for games and remote desktops; relative motion, accelerated and raw. |
| `zwp_pointer_gestures_v1` (3) | Pinches, holds, and the swipes with a number of fingers that no desktop gesture uses go to the app under the pointer. Only directly on a display. |
| `zwp_text_input_manager_v3`, `zwp_input_method_manager_v2` | An input method types into the focused text field; its popup is placed against the field. |
| `zwp_virtual_keyboard_manager_v1` | `wtype` and on-screen keyboards. The device's keymap holds until a physical key brings back the seat's own. |
| `zwp_keyboard_shortcuts_inhibit_manager_v1` | While an app that is not sandboxed inhibits them, the desktop's shortcuts reach its focused surface as keys; Lock Screen, Force Quit, VT switching and Ctrl+Alt+Backspace still work. |
| `zwlr_virtual_pointer_manager_v1` (2) | `wlrctl` and remote desktops move the pointer, click and scroll. |
| `wp_security_context_manager_v1` | Flatpak marks its sandboxed apps; they do not see layer shell, the screen lock, capture, input method, virtual keyboard or virtual pointer, and the shell-only requests of the private protocols are refused to them. |
| `limitless_window_style_v1` (9), `limitless_focus_manager_v1` (10), `limitless_effects_v1` (9) | BarrierKit's private protocols. |
| `limitless_arrange_v1` (1) | Only from `malaysia-shell`. |
| `limitless_backdrop_manager_v1` (2) | The frames of the windows and the Dock, and where the pointer is, only to `malaysia-wallpaper` and only while it draws a shader; back from it, the snow that lies on each one, which the compositor draws. |
| `limitless_expansion_v1` (3) | `toggle` only from `malaysia-expansion`; `show_app_windows`, `hide_app` and `edit_controls` only from `malaysia-shell`. |

A client is identified by the file behind `/proc/<pid>/exe`, which must be the
one installed beside the compositor.

### Environment

| Variable | Effect |
|---|---|
| `WAYLAND_DISPLAY` | When set and no device is given, the compositor runs nested. |
| `DISPLAY` | Set by the compositor for X11 apps: it claims the first free display (`/tmp/.X<n>-lock`), listens on `/tmp/.X11-unix/X<n>` and its abstract twin, and starts `xwayland-satellite :<n>` on those sockets when the first X11 client connects; `malaysia-session` exports it. Without `xwayland-satellite` in `PATH` there are no X11 apps. |
| `MALAYSIA_CONFIG_DIR` | Moves the configuration folder. |
| `MALAYSIA_DATA_DIR` | Moves the data folder, `~/.local/share/malaysia` when unset. |
| `MALAYSIA_RUNTIME_DIR` | Moves `displays.toml`, `desktop` and `wallpaper.png`, the files the compositor and the wallpaper write for the shell, from `$XDG_RUNTIME_DIR/malaysia`. |
| `XKB_DEFAULT_LAYOUT` | Keyboard layout, for example `es`. When it is unset, `malaysia-session` and `dev.sh` take localed's X11 layout. |
| `MALAYSIA_DISABLE_TRIPLE_BUFFERING` | When set, a display keeps one frame in flight even when rendering takes longer than a refresh. |
| `MALAYSIA_GPU_DRIVER` | The name of a DRM driver to treat the GPU as, for example `nvidia-drm` to try the NVIDIA path on another GPU. Not read when nested. |
| `XCURSOR_THEME`, `XCURSOR_SIZE` | The cursor theme, then Adwaita for the shapes it lacks, and the cursor size in points (24 when unset), drawn at the display's scale. |
| `RUST_LOG` | Log level per module, for example `smithay=debug`. `malaysia_compositor::frames=debug` logs, once a second while frames are drawn, how many were drawn, their mean and longest render time and how many took a whole refresh or more. |
| `XDG_CURRENT_DESKTOP=malaysia:X-Malaysia` | Set by `malaysia-session`. `malaysia` makes xdg-desktop-portal read `malaysia-portals.conf`; `X-Malaysia` shows the entries marked `OnlyShowIn=X-Malaysia`. |
| `MALAYSIA_WALLPAPER` | The picture or video `malaysia-wallpaper` shows while no wallpaper is chosen in Settings. Unset, Fluid Ink shows with its first palette. |

### Preferences

`malaysia-prefsd` is the one writer of the [configuration
files](#configuration-files), as `cfprefsd` is on macOS. It owns
`org.malaysia.Preferences1` on the session bus, at
`/org/malaysia/Preferences1`:

- `Read(domain) → s`: the domain's TOML text; `Domains() → as`.
- `Write(domain, key, value)`: `key` is a TOML key, dotted for a nested
  table (`'"night-shift".schedule'`), and `value` a TOML value literal.
  `Delete(domain, key)` removes it. Writes are serialized and atomic
  (a lock, a temporary file, `fsync`, `rename`).
- `ShowWindowButtons(shown)`: the compositor publishes an empty `button-layout`
  with it while a browser fills the screen; nothing is written to a file.
- `Changed(domain, keys)`: the top-level keys whose values changed, after a
  write or a hand edit, which it reads from inotify on the folder.
- The `Appearance` property (`a{sv}`, with `PropertiesChanged`): `dark`,
  `accent` (`#rrggbb`), `tint_neutral`, `reduce_transparency`,
  `increase_contrast`, `reduce_motion`, `domain` (the text of
  `appearance.domain`), and `dominant` and `bar_luma` from the wallpaper,
  evaluated once with `ctappearance`'s rules; it changes when the automatic
  scheme's hour turns.

Every Malaysia process reads, writes and follows the preferences through
`ctappearance::preferences`, BarrierKit's client, and none watches the
folder itself. Where `org.malaysia.Preferences1` cannot be activated (another
desktop, macOS, tests), the client reads and writes the files itself, with a
lock and its own inotify, through the same calls. Each write is one key; a
Settings control whose write fails goes back to the stored value, and the
wallpaper's shuffle pick is written only while the shuffle it came from is
still chosen, so a manual choice made meanwhile is kept.

The command line follows `defaults`:

```sh
malaysia-prefsd domains
malaysia-prefsd read [domain [key]]
malaysia-prefsd write dock autohide true
malaysia-prefsd delete dock autohide
```

### Tools for agents

Parts of Malaysia offer tools an AI agent can call without a screenshot.
Each is a provider of the [tools protocol](#tools-protocol) built on
`tools`, which serves `org.malaysia.Tools1` from a table of tools
and answers only unsandboxed callers, as `org.malaysia.Preferences1` does.
A caller that is not one of Malaysia's own programs, whose executables sit
beside the provider's, is answered only while `agent-control` is on and the
provider's app is allowed in `agent-apps`, and never for a tool that
destroys while Ask Before Changing Anything is on: only `malaysia-mcp` shows
that alert.
`malaysia-mcp` hands their tools to AI apps.

| Provider | Bus name | Tools |
|---|---|---|
| The compositor (`org.malaysia.Expansion.provider`) | `org.malaysia.Compositor.Tools` | `list_windows`, `focus_window`, `close_window` (asks the app, as the close button does), `minimize_window`, `zoom_window`, `fullscreen_window`, `tile_window`, `move_window` (to a display or a Space), `list_displays`, `list_spaces`, `switch_space`, `show_expansion`, `show_desktop` and `take_screenshot` (a PNG of a window or a display, described as the last resort). While the screen is locked it answers every call with an error. |
| App Control (`org.malaysia.Accessibility.provider`) | `org.malaysia.Accessibility` | Through the AT-SPI accessibility bus: `ui_tree` (one window's elements, one line each with role, name, states, actions, place and id), `find_element`, `do_action` (presses a button by its id, without the pointer), `set_text`, `get_text` and `focus_element`. Through [agent input](#agent-input): `pointer_move`, `click`, `scroll`, `type_text` and `press_keys`. GTK, Qt and BarrierKit apps are read; places are in desktop pixels, from `list_windows`. |
| Haibara (`org.malaysia.Haibara.provider`) | `org.malaysia.Haibara`, at `/org/malaysia/Haibara` | `search` (apps, files, Settings panes, actions and the calculator's answer, as structured results) and `run_action` (an action by its id from `search`). It answers neither while `agent-control` is off or Haibara is not allowed. |
| Settings (`org.malaysia.Settings.provider`), served by `malaysia-prefsd`, which D-Bus starts | `org.malaysia.Settings.Tools` | `list_settings` (every key of each domain with its type, range or choices, default, current value, whether it is writable and a one-line description), `get_setting`, `set_setting` (checked against the key's type and range and the domain's own types, then saved, and every part of the desktop applies it at once; `null` restores the default) and `open_settings_pane` (a pane or sub-pane by its id; any other id is an error). `privacy.domain` is left out, so no agent can turn `agent-control` on for itself, and the keys the desktop keeps for itself (the displays' modes, the Dock's recent apps, the last wallpaper shuffle, the power profile to restore, the lock screen's idle timeout, the Screenshot toolbar's last mode and selection) are listed but not writable. |
| The shell (`org.malaysia.Shell.provider`), `malaysia-shell tools`, which D-Bus starts as `malaysia-shell@tools.service` | `org.malaysia.Shell.Tools` | `list_apps` (each app's id, name, description, keywords, categories, the file types it opens and whether it is running), `launch_app` (with files to open), `quit_app` (asks every window to close), `get_modes` and `set_mode` (appearance, accent, Do Not Disturb, Low Power Mode, Night Shift, Reduce motion and Reduce transparency), `get_services` and `set_service` (Wi-Fi, Bluetooth, volume, mute and brightness, with the code Control Center uses), `list_notifications`, `dismiss_notification`, `post_notification` (from «AI App»), `open_control_center` and `open_notification_center`. Each set tool answers with the new state. |
| System (`org.malaysia.System.provider`), served by the same `malaysia-shell tools` process | `org.malaysia.System.Tools` | `list_backlights` and `set_backlight` (each display's and the keyboard's, through logind), `list_audio_devices` and `set_audio_device` (each output's and input's volume and mute, and the default one, through `pactl`), `list_media_players` and `control_media_player` (MPRIS: play, pause, stop, next, previous and seek), `get_power` (battery, time left, AC and the power profile) and `set_power_profile`, `list_networks`, `connect_wifi` (a network joined before) and `set_vpn` (NetworkManager), `list_bluetooth_devices` and `set_bluetooth_device` (connects a paired device), `list_disks`, `mount_disk`, `unmount_disk` and `eject_disk` (UDisks2, removable disks only), `list_printers` (CUPS, read only), and `list_services`, `service_status` (with the last lines of its log), `start_service`, `stop_service`, `restart_service`, `enable_service` and `disable_service` (systemd, for the person's services or the computer's). The power and sleep services, logind, the display managers, D-Bus, polkit, `user@` and the desktop's own services are refused, and no tool locks, logs out, restarts, shuts down or sleeps. |

The window and Space tools act the way their keys and menus do: a window is
brought forward (out of the Dock, out of a hidden app, onto its Space) before
it is zoomed, tiled or put in full screen. Window ids are the compositor's
and last while the window is open; Space indexes follow Mission Control's
strip and shift when Spaces come and go.

The description of each setting lives next to the key it describes: a
`Setting` table in each `config` domain and in `ctappearance`'s
`AppearanceConfig`, which `set_setting` also uses to check a value.

### Agent input

The compositor runs an EIS server ([libei](https://libinput.pages.freedesktop.org/libei/)),
as mutter and KWin do for remote desktops. `org.malaysia.AgentInput1` at
`/org/malaysia/AgentInput` on the session bus hands a socket to a caller
through `ConnectToEIS()` only while `agent-control` is on and the caller's
executable sits beside the compositor's and is named in `input-control-apps`
of `privacy.domain`, the way
macOS lists the apps allowed in Privacy & Security › Accessibility. The
agent gets an absolute pointer over every display, buttons, the wheel and
text, which goes to the focused field through text-input, or by key when it
names a key.

While an agent holds the input, a halo in the accent color
(`cursor.agent-halo-*` in `design`) follows the pointer and the menu
bar's Activity capsule lists the AI app with a button that stops it. Moving the real mouse,
pressing Esc twice within `cursor.agent-release-ms`, turning either setting
off, locking the screen or showing an `agent-alert` or a power alert give the pointer and
keyboard back to the person; the property `Controlled` follows it. After
the person takes them back, `ConnectToEIS()` is refused until five seconds
pass without input from the person. A button, the wheel, a key or text aimed
at System Settings is dropped and ends the agent's hold, and `do_action`,
`set_text` and `focus_element` refuse its elements: an agent reads Settings
and changes settings with `set_setting`. The
NixOS module turns on the accessibility bus
(`services.gnome.at-spi2-core.enable`), which GTK, Qt and AccessKit need.

### Wallpaper and portals

`malaysia-wallpaper [file]` fills each display with a HEIC still (libheif), a
PNG or JPEG, or a looping MP4, MOV, MKV or WebM video (ferricast; H.264 on the
GPU with VA-API, other codecs on the CPU; 8-bit and 10-bit, an HDR video
without tone mapping). Covered by a full-screen window, or
with less than a fifth of the display left in view by opaque windows, a video
or an animated wallpaper drops to one frame a second. In view, an animated
wallpaper draws about thirty frames a second, and one for each refresh of the
display in a strong snow wind, while windows move under a shader and while the
pointer moves over one that follows it. A picture at least twice as wide and
as high as every display is averaged down by a whole number when it loads,
except with `center` and `custom`. A HEIC with light and dark pictures shows
the one of the current appearance and changes with it, whether it marks them in
an appearance, time-of-day or solar entry. Each picture it shows, and a video's
first frame, is also written 320 px wide to
`$XDG_RUNTIME_DIR/malaysia/wallpaper.png`, the miniature Settings › Displays
draws. It shows the `color` (`[red, green, blue]`) or the `picture` of
`~/.config/malaysia/wallpaper.domain`, else the file it is given, else
`MALAYSIA_WALLPAPER`, else Fluid Ink with its first palette, framed by `scale` (`fill`, `fit`,
`stretch`, `center` or `custom` with `crop`, the part of the picture shown as
`[x, y, width, height]` fractions). A table `fluid-ink` with `shown = true`
shows Fluid Ink over all of them, with its `palette` (`lagoon`, `ember`, `orchard`,
`dusk` or `custom`) and `swirl` (0 to 1); `custom` reads `inks`, one to six
`[red, green, blue]` colors (more are dropped, none shows Lagoon), and
`background`, one such color that takes the place of the paper when it is
light and of the night when it is dark: a velocity grid of 192 rows and a pigment grid
five times finer, sized once to the first display drawn and cut to fill any
other, stepped sixty times a second, two steps for each frame drawn; `paused` or Reduce
Motion leaves the flow where it is, and its paper or glow follows the
system's light or dark, not `appearance`, or the brightness of a custom
`background`. Its stills, one light and one dark for each palette, come from
a smaller flow that always starts the same, so they differ in color alone; a
custom palette's are named after its colors, made once `wallpaper.domain`
has been quiet for 0.4 s, and replace the ones of its earlier colors. With `shuffle` (`photos`, `colors` or `folder:` and a path) it
picks another from that set when the set is chosen and every `shuffle-every`
(`login`, `hourly` or `daily`) and writes it back as the selection with
`shuffled-at`, the time of that pick, so a restart inside the interval keeps
it, and changes when that file changes; a picture set through the portal is kept there. It also makes a
320 px thumbnail of every wallpaper in the `wallpapers` folder of each
`XDG_DATA_DIRS` entry, of every `photos` entry and of the wallpapers in every
`folders` entry, in
`~/.cache/malaysia/wallpaper-thumbnails`, plus a dark one for a picture with
light and dark pictures, and beside each a 320 px frame of the whole picture,
which Settings' Custom framing drags. A table `desktop.N` holds the `picture`, `color`,
`fluid-ink`, `appearance`, `scale` and `crop` of Desktop N alone. For each such Desktop it
runs itself again with `MALAYSIA_WALLPAPER_DESKTOP=N`; that process shows the
Desktop's choice and ties its surfaces to the Desktop with
`limitless_window_style_v1.set_desktop`, and the compositor draws them in
place of the shared ones on that Desktop, its thumbnail and its slide. The
compositor writes the number of the Desktop shown to
`$XDG_RUNTIME_DIR/malaysia/desktop`.

`shader` is what it draws over the wallpaper, whichever that is: `none`,
`snow`, `black-hole` or the path of a shader of yours (see [Shaders](#shaders)). The snow is
simulated on the CPU by `shaders`, up to 5000 flakes stepped once a
frame, and drawn in one pass on Vulkan. Its table `snow` holds the `weather`
(`changing`, `flurries`, `snowfall` or `storm`), `amount` and `wind` (0 to 1),
`settles`, `with-windows` and `follows-pointer`. `changing` goes at random between five
spells: clear, flurries, snowfall, heavy snow and storm, each with its own
number and size of flakes, wind, gusts and haze and its own odds of what comes
next, one to nine minutes long and mixed into the next over about twenty
seconds; the other three stay, with their gusts. Snow piles up at the bottom
and, with `settles`, on the windows and the Dock, up to a limit; it slumps,
melts slowly, drifts in a strong wind, falls off a window that is moved fast,
minimized or closed, waits on the windows of another Desktop, and none lands
on the part of a window that another covers. With `with-windows` the wallpaper
sends the compositor the height of the snow on each one, two bytes every three
pixels, and the compositor draws it with that window or the Dock: in front of
the widgets, the desktop's icons and the windows behind, and along with it in a
slide and in Expansion. Without it that snow is part of the wallpaper, under
all of them. The flakes that fall are always behind the windows. With
`follows-pointer` the pointer pushes flakes away and sweeps the snow it
touches. `paused` or Reduce Motion holds it still.

The black hole follows light rays around a mass that does not spin, so the
wallpaper behind it bends into rings and its disc of gas is seen above and
below it at once. Its table `black-hole` holds what is `behind` it
(`wallpaper`, `stars`, `vortex` or `black`; with the last three the wallpaper
is not drawn), the `light` of the gas (red, green and blue, 0 to 255), `size`,
`bend`, `tilt`, `disc` and `brightness` (0 to 1), `beamed`, which makes the
side of the disc that comes closer the brighter one, and `place`, its middle
from the top left corner (0 to 1 across and down). `bend` changes only
`wallpaper` and `stars`. It does not follow the windows or the pointer.

`data/portal` holds `malaysia.portal`, `malaysia-compositor.portal`,
`malaysia-prefsd.portal`, `malaysia-print.portal` and `malaysia-portals.conf`, which keeps gtk for every other portal. With
`XDG_DESKTOP_PORTAL_DIR` set, xdg-desktop-portal reads
`malaysia-portals.conf` from that folder.

- **Wallpaper** (`org.freedesktop.impl.portal.desktop.malaysia`, served by
  `malaysia-wallpaper`). Only the owner of `org.freedesktop.portal.Desktop`
  is answered. The first request shows the portal's access dialog,
  which needs `xdg-permission-store` and the gtk Access backend.
- **Settings** (`org.freedesktop.impl.portal.desktop.malaysia.prefs`, served
  by `malaysia-prefsd`) serves `org.freedesktop.appearance`
  from `appearance.domain`: `color-scheme` (1 for `dark` and `dark_tint`, 2
  for `light`), `accent-color` (the accent's control color, or out of range
  when no accent is chosen), `contrast` and `reduced-motion`, with
  `SettingChanged` when the file changes. It adds `button-placement` from
  `button_layout`, and for GTK `org.gnome.desktop.interface`
  `text-scaling-factor` (`text_size`) and `gtk-theme` and
  `org.gnome.desktop.wm.preferences` `button-layout`, the same
  `button_layout`. `malaysia-session` sets `GDK_DEBUG=portals` and
  `GTK_USE_PORTAL=1`, so GTK 4, libadwaita and GTK 3 read them there and move
  their buttons as soon as they change. `gtk-theme` names one of two themes
  prefsd writes in `$XDG_DATA_HOME/themes`, `Malaysia-Live-A` and
  `Malaysia-Live-B`: Adwaita (or Adwaita dark) for GTK 3 with the macOS traffic
  lights on its `titlebutton`s, their glyphs as SVG files beside it. GTK 3
  reads a theme's CSS only when the theme name changes, so each change of the
  appearance is written to the other theme and the name switches to it.
  libadwaita sets its own theme and plain GTK 4 apps find no `gtk-4.0` there,
  so both keep theirs. With `other-desktops.domain`'s
  `firefox-traffic-lights` on (off by default), each Firefox profile (with a
  `prefs.js` under `$XDG_CONFIG_HOME/mozilla/firefox` or `~/.mozilla/firefox`)
  gets `chrome/malaysia-traffic-lights.css`, an `@import` of it as the first
  line of `userChrome.css`, and, unless `prefs.js` already enables it,
  `toolkit.legacyUserProfileCustomizations.stylesheets` as a marked last line
  of `user.js`, which lets Firefox load it: the same lights for both schemes
  on its title-bar buttons, which follow `button_layout` by themselves. Off,
  prefsd writes nothing, and takes away only what it added: the stylesheet,
  the `@import` (the whole `userChrome.css` if prefsd made it) and its
  `user.js` line with the copy Firefox keeps in `prefs.js`. Those last two
  wait while Firefox runs, which would write the copy back, until prefsd's
  next read of the settings. With `firefox-global-menu` on (off by default),
  each profile's `user.js` gets `widget.gtk.global-menu.enabled` and
  `widget.gtk.global-menu.wayland.enabled` as marked last lines, unless
  `prefs.js` already has them, so Firefox puts its menus in the menu bar;
  off, prefsd takes its lines and their copies in `prefs.js` away in the same
  way. The NixOS module sets neither preference: `programs.firefox` would lock
  them and the switch would do nothing.
  `malaysia-portals.conf` lists `malaysia-prefsd;gtk` for Settings, so gtk keeps
  serving the other `org.gnome.*` keys.
  It also serves `org.malaysia.appearance`, which the libadwaita fork reads:
  `accent-color`, the exact accent, and `gtk4-css`, one `prefers-color-scheme`
  block for each scheme that sets libadwaita's `--window-bg-color`,
  `--sidebar-bg-color` and `--popover-bg-color` to the tinted window, sidebar
  and menu colors when they are tinted, and for each scheme the macOS traffic
  lights on `windowcontrols`: the colors of the resolved `traffic_lights`, the
  glyph on hover over the group, the pressed fill, the unlit gray in backdrop
  and for a disabled button. Each light is a 14 px disc in plain CSS with one
  layer at its edge, so the edge is smoothed once, and only its glyph is an
  SVG: an app without an SVG loader shows the light without its glyph. The
  lights stand 23 px apart, as far from the side as from the top of the bar, as
  in BarrierKit, on the side `button_layout` puts them, so they move with it.
  Firefox and GTK 3 get the same sizes. It also drops libadwaita's
  own window line, which doubled the compositor's, except with increased
  contrast. With wallpaper
  tinting the window and sidebar colors are OKLab relative colors of
  `--malaysia-behind`, which the fork sets on each window to the wallpaper
  behind it (`limitless_focus_v1` 3) and fades over 220 ms; a window without
  it gets the wallpaper's dominant color.
  GTK 4 and libadwaita apps follow the scheme and the accent live. The
  portal's `icon-theme` is `other-desktops`' `icon-pack`, or `Adwaita`, so
  GTK apps keep Adwaita's icons while the shell and Malaysia's apps read
  `Malaysia` from `gtk-4.0/settings.ini`. With `own-themes` the portal's
  `gtk-theme` is `gtk3-theme` (or `Adwaita`, `Adwaita-dark` when dark) and `gtk4-css` carries no tint.
  For Qt apps `malaysia-prefsd` serves `org.malaysia.qt` `theme`, an
  `a{sv}` of ready values: `active-colors`, `inactive-colors` and
  `disabled-colors`, the 22 `QPalette` roles as `#aarrggbb` of the resolved
  appearance (scheme, accent, window tint and the wallpaper's dominant color,
  translucent colors laid on the window color), `color-scheme`, `icon-theme`
  (`breeze` or `breeze-dark`, or `icon-pack`), `style` (`Fusion`), and
  `font`, `font-size`, `fixed-font` and `fixed-font-size` in points scaled by
  `text_size`; with `own-themes` the style, palette and icons are
  `qt-style`, the file `qt-palette` names and `qt-icons`. Malaysia's Qt
  platform theme (`data/qt-platformtheme`) reads it from this service at
  start and on its `SettingChanged`, then has Qt repaint, reload icons and
  set the new font, so open Qt apps follow at once. With wallpaper tinting
  the compositor sends `org.malaysia.WindowTint1.Behind` (pid, `0xRRGGBB`)
  each time the average wallpaper behind a window changes, and the plugin of
  that pid reads `theme-RRGGBB` instead, the same values tinted by that
  color, so a Qt window takes the tint of the place it stands, as a
  BarrierKit app does. The palette is the app's: a Qt app with several
  windows follows the one moved last, and the tint changes at once instead
  of fading. Qt loads a platform
  theme only as a C++ `QPlatformThemePlugin` subclass of private QPA
  classes, which cxx-qt does not generate, so that shim is the one piece of
  C++ and does no color math. Settings › Accessibility › Apps from Other
  Environments › freedesktop Options sets these keys, imports a GTK 4 style
  sheet into `~/.config/gtk-4.0/gtk.css` (the one the first import replaced
  is kept as `gtk.css.bak`)
  or a Qt color scheme into `~/.local/share/malaysia/qt-palettes`, opens the
  themes folder, and turns `firefox-traffic-lights` and `firefox-global-menu`
  on or off.
- **Screenshot** (`org.freedesktop.impl.portal.desktop.malaysia.compositor`,
  served by the compositor on the session bus it finds at start; the name
  cannot be taken over). Only the owner of `org.freedesktop.portal.Desktop`
  is answered; any other caller gets `AccessDenied`. `PickColor` shows a loupe over the pixels under the
  pointer; a click picks the middle one and Escape cancels. `Screenshot`
  opens the [Screenshot toolbar](#screenshot-toolbar), whose next picture
  answers the request and whose closing cancels it, unless the request has
  `permission_store_checked` and is not `interactive`, in which case it takes
  the display under the pointer. The picture is saved in `$XDG_RUNTIME_DIR/malaysia` and
  answered as a `file://` URI. The backend's `version` is 2, so the portal
  shows its access dialog the first time an app asks for a picture without
  the toolbar and keeps the answer. A request the portal closes ends: the
  loupe goes away, and the toolbar's next picture is no longer its answer.
- **Print** (`org.freedesktop.impl.portal.desktop.malaysia.print`, served by
  `malaysia-shell menubar`): see [Printing](#printing).

### Shaders

Anyone can add a shader to Settings › Wallpaper › Shaders, as shader packs are
added to a game: with Add Shader…, or by leaving a `.frag` file in
`~/.local/share/malaysia/shaders`, where Settings finds it by its file name.
It is drawn over any wallpaper, on every display, and knows where the windows,
the Dock and the pointer are.

A shader is GLSL with the entry point of Shadertoy. The color it gives goes
over the wallpaper by its alpha, so an alpha of 0 leaves the wallpaper as it
is. `at` is in pixels from the bottom left corner, and so is every position
below:

```glsl
void mainImage(out vec4 color, in vec2 at) {
    float glow = 0.0;
    for (int i = 0; i < int(iWindowCount); i++) {
        vec4 window = iWindows[i];
        vec2 middle = window.xy + window.zw / 2.0;
        vec2 outside = max(abs(at - middle) - window.zw / 2.0, 0.0);
        glow = max(glow, exp(-length(outside) / (24.0 * iScale)));
    }
    color = vec4(0.45, 0.7, 1.0, glow * (0.6 + 0.4 * sin(iTime)));
}
```

| Input | What it holds |
| --- | --- |
| `vec3 iResolution` | The display's width and height in pixels, then 1. |
| `float iTime`, `float iTimeDelta` | Seconds since the shader was chosen and since the last frame, at most 0.05. Both stop while the wallpaper is paused. |
| `float iFrame` | Frames drawn, from 0. |
| `float iScale` | Pixels in one point: multiply sizes by it so they look the same on every display. |
| `vec4 iMouse` | Where the pointer is, then its speed in pixels a second. |
| `float iWindowCount` | How many windows the Desktop shows, at most 32; 0 in Expansion and while locked. While Desktops slide, those of the one arriving. |
| `vec4 iWindows[32]` | Each window's left, bottom, width and height, the front one first. |
| `vec4 iWindowSpeeds[32]` | How fast the same window moves, across and up, in `xy`. |
| `vec4 iDock` | The Dock's left, bottom, width and height; a width of 0 when it is not there. |
| `vec4 wallpaper(vec2 at)` | The wallpaper's color at a place, to bend it as water or glass does. |
| `vec4 memory(vec2 at)` | What `mainMemory` left there in the last frame. |

Things that pile up, spread, bounce or leave a trail need to remember. A
shader that also has `mainMemory` gets four numbers for each pixel, kept
between frames, 0 at first and free to go past 0 and 1. It runs before
`mainImage`, which reads its result with `memory`. This one makes rain that
splashes on the windows and the Dock, and wets what it hits:

```glsl
float chance(float seed) {
    return fract(sin(seed * 91.3458) * 47453.5453);
}

float above(vec4 area, vec2 at) {
    vec2 place = at - vec2(area.x, area.y + area.w);
    bool over = place.x > 0.0 && place.x < area.z && place.y > 0.0;
    return over ? place.y / iScale : 1e6;
}

void mainMemory(out vec4 kept, in vec2 at) {
    float nearest = above(iDock, at);
    for (int i = 0; i < int(iWindowCount); i++) {
        nearest = min(nearest, above(iWindows[i], at));
    }
    float hit = chance(floor(at.x / iScale / 3.0) + floor(iTime * 15.0) * 57.0);
    float splash = step(0.93, hit) * smoothstep(9.0, 0.0, nearest);
    float wet = memory(at + vec2(0.0, 1.0)).x * exp(-6.0 * iTimeDelta);
    kept = vec4(max(splash, wet), 0.0, 0.0, 0.0);
}

void mainImage(out vec4 color, in vec2 at) {
    vec2 point = at / iScale;
    float column = floor(point.x / 5.0);
    float speed = 1.4 + chance(column);
    float fall = fract(point.y / 420.0 + iTime * speed + chance(column + 7.0));
    float streak = smoothstep(0.08, 0.0, fall) * step(0.6, chance(column + 3.0));
    color = vec4(0.82, 0.9, 1.0, max(streak * 0.35, memory(at).x * 0.8));
}
```

The windows are drawn over the shader, so what falls on one is seen on the
wallpaper just above its edge. A shader runs on the GPU for every pixel of
every frame: keep loops short, since a heavy one slows the whole desktop, and
add only shaders from people you trust. Vulkan GLSL 4.50 is accepted; textures
other than the wallpaper, sound and Shadertoy's `iChannel` inputs are not
there. A shader with an error is not drawn and its tile stays grey:
`malaysia-wallpaper` writes why in its log. After changing a file, choose None and then the shader again.

A `.frag` file added as a wallpaper, with Add Photo…, is drawn alone instead,
with only `iResolution` and `iTime`.

The windows and the pointer come through `limitless_backdrop_manager_v1`, which only
`malaysia-wallpaper` gets; shaders run inside it and cannot send them anywhere.

### Search

`haibarad` is one process per user. Two threads at idle CPU and I/O priority
read folders; no new crawl starts on battery or while paused. The index keeps
names, kinds, sizes, dates and `user.xdg.tags`, and skips hidden items, `/nix`,
other users' homes, and network, FUSE, kernel and snapshot file systems. One file
per volume lives in `$XDG_CACHE_HOME/malaysia/haibara/` (folder 0700, files
0600), with a journal beside it: each change is appended there at once and
merged into the file after a minute without changes, or ten seconds once the
journal passes 8 MiB. At start the journal is replayed, a torn last record
dropped, and only folders whose time stamp changed are read again. fanotify
marks keep it current, inotify where fanotify refuses, each up to 80 % of the
user's limit; folders past both are checked every 15 minutes. At its first
start `haibarad` moves an older `$XDG_CACHE_HOME/malaysia/search/` to
`haibara/` and `search.domain` to `haibara.domain`.
`haibarad --locate [--prefix] [--files] [--folders] [--tag TAG] [--predicate
QUERY] [--in FOLDER] [--tags] [WORDS…]` brings the index up to date, prints
every match and a line of numbers on stderr.

Contents are read only while the index is idle, the system's load is below
half its CPUs, on mains power and not paused. `haibarad` starts
`haibara-extract` (beside its own binary) for up to 32 documents or 32 MiB,
sends their paths on stdin and reads their text from stdout, in
length-checked frames of at most 1 MiB of text per document. The child runs
at nice 19 and idle CPU and I/O priority, with 30 s of CPU, 256 MiB of
address space, no file writes and no core dumps, and is killed after 10 s on
one document or 60 s for the batch. It opens its documents, then sets
`no_new_privs`, a Landlock domain that lets it read only those files (and,
from Landlock ABI 4 and 6, no TCP and no signals or abstract sockets outside
it), and a seccomp filter that allows only reading, memory and exit system
calls, writes to stdout and stderr, and no executable memory. Without one of
the two the extractor runs and `Sandbox` says it is degraded; without both it
does not run. A document that crashes the child or runs out its time twice is
quarantined until its size or modification time changes (CVE-2025-31199,
Sploitlight). Nothing inside a repository (a folder under the crawl root
that holds `.git` or `.hg`) is read. Plain text (`.txt`), Markdown, HTML, RTF, PDF
(BarrierKit's `simple`), docx, xlsx, pptx, odt, ods, odp and EPUB are read;
packages inflate at most 16 MiB per part and 64 MiB per file, and XML and RTF
stop at 256 levels. The words, folded for case and accents, go in a second
file per volume (`.words`, at most 8 million word occurrences, 20 000
distinct words per document), through the same journal.

`org.malaysia.Haibara1` at `/org/malaysia/Haibara1`. Paths travel as bytes
(`ay`). Sandboxed callers (a `/.flatpak-info` in the caller's root) get
`AccessDenied`.

| Member | Signature | Does |
|---|---|---|
| `CreateQuery` | `a{sv}` → `o` | Keys: `text` `s`, `mode` `s` (`contains`, `prefix`), `kinds` `as` (`file`, `folder`, `link`, `other`), `tag` `s`, `predicate` `s`, `scope` `ay`; all must hold. Returns a query object; subscribe to its signals before the call. A predicate that does not parse or names what the index cannot compare is `InvalidArgs`, with the reason and the character. |
| `Tags` | `ay` → `(bas)` | The tags inside a folder, or every tag for an empty path; `false` when the index does not cover it. |
| `FolderSizes` | `aay` → `a(ayttt)` | Bytes, bytes on disk and items of each covered folder. |
| `Rebuild` | | Forgets the index and crawls again. |
| `State`, `Indexed`, `Pending` | `s`, `t`, `t` | `idle`, `crawling` or `paused`; names indexed; folders queued. |
| `ContentState`, `ContentIndexed`, `ContentPending`, `ContentQuarantined` | `s`, `t`, `t`, `t` | `idle`, `extracting`, `paused`, `disabled` or `full`; documents whose words are indexed; documents waiting; documents quarantined. |
| `Sandbox` | `s` | `unknown` until the first batch, `confined`, `degraded: no landlock`, `degraded: no seccomp` or `refused: no landlock or seccomp`. |

A predicate is Spotlight's query language: `kMDItemFSName == "*x*"cdw`
(`*` and `?` wildcards; `c`, `d`, `w` ignore case, ignore accents, match at
word and CamelCase starts), `!=`, `<`, `<=`, `>`, `>=`, `InRange(a, low,
high)`, `&&`, `||`, `!` and parentheses, with dates as `$time.now(±s)`,
`$time.today(±days)`, `$time.yesterday`, `$time.this_week(±n)`,
`$time.this_month(±n)`, `$time.this_year(±n)`, `$time.iso(2026-12-13)` or
seconds since 2001, fixed when the query starts. It reads `kMDItemFSName`,
`kMDItemDisplayName`, `kMDItemUserTags`, `kMDItemPath`, `*` (name or tag),
`kMDItemContentType` and `kMDItemContentTypeTree` (from the extension, in
Apple's type names), `kMDItemFSSize`, `kMDItemFSContentChangeDate` and
`kMDItemTextContent` (each word of a document, so
`kMDItemTextContent == "inform*"cdw` finds «Informe»); another `kMDItem…`
attribute matches nothing. The text and the other keys become a predicate
too. A predicate is at most 4096 bytes, 128 comparisons and 32 levels deep.

The query object (`org.malaysia.Haibara1.Query`) sends its signals to its
caller only: `Added` and `Changed` (`a(aystx)`: path, kind, size,
modification time in nanoseconds), `Removed` (`aay`), at most 200 rows each,
then `Gathered` (`tb`: total, and whether the index covers the whole scope
and every match was sent), then live changes, at most four times a second: a
rename or a move is `Removed` and `Added`, a new size, date or tag is
`Changed`; `Failed` (`ss`) when its scope goes away. A query holds at most
10 000 rows, the ones with the shortest names. `Stop` ends it, as does the caller
leaving the bus.

`data/dbus-1/services` and `data/systemd/user` hold the D-Bus service file
and the user unit (`background.slice`, `CPUWeight=1`, `IOWeight=1`,
`MemoryHigh=384M`, `MemoryMax=512M`, `Restart=on-failure`); without a
systemd user session D-Bus runs the `Exec` line.

### Tools protocol

Any app can offer tools to AI apps without a port or a configuration. It
serves `org.malaysia.Tools1` on the session bus, at any object path, and
installs a key file and a D-Bus activation file, as a GNOME Shell search
provider does. `malaysia-mcp` reads every file, starts an app through D-Bus
only when its tools are listed, and serves all of them, with its own, as one
MCP server ([MCP 2025-11-25](https://modelcontextprotocol.io/specification/2025-11-25/server/tools),
and 2025-06-18 and 2025-03-26 for older clients).
This is version 1.

```
<datadir>/malaysia/tool-providers/<app-id>.provider
[Tool Provider]
DesktopId=<app-id>.desktop
BusName=org.example.App
ObjectPath=/org/example/App
Version=1
Prefix=example

<datadir>/dbus-1/services/org.example.App.service
[D-BUS Service]
Name=org.example.App
Exec=/usr/bin/example-app --gapplication-service
```

`<datadir>` is `$XDG_DATA_HOME` or any of `$XDG_DATA_DIRS`; a file in an
earlier folder hides one of the same name later. `DesktopId` must name an
installed desktop entry that is not `Hidden`; a service with no window of its
own may use one with `NoDisplay=true`. Its name and icon are what the person
sees.

| Member | Signature | What it does |
|---|---|---|
| `ListTools` | `() → s` | A JSON array of MCP `Tool` objects: `name` (`[a-zA-Z0-9_-]{1,40}`), `title`, `description`, `inputSchema`, optional `outputSchema` and `annotations` |
| `CallTool` | `(s name, s arguments_json) → s` | A JSON MCP `CallToolResult`: `content`, optional `structuredContent`, `isError` |
| `ToolsChanged` | signal `()` | The list changed; `malaysia-mcp` lists it again and sends `notifications/tools/list_changed` |

- Names: `malaysia-mcp` calls a tool `<app>_<name>`, `<app>` being up to nine
  lowercase letters and digits of the optional `Prefix`, or else of the last
  part of the app id (`haibara`, `fushi`; App Control sets `control`), with a
  digit added when two apps share it, in file name order,
  and `-` turned into `_`. That keeps every name within 50
  characters of `[A-Za-z0-9_]`, which Claude Code, Codex and Gemini CLI all
  take with their own prefix. Its description starts with `[<App name>]`.
- Descriptions are written for an AI that has never seen Malaysia: what the
  tool does, its units and its side effects.
- Annotations: a tool that changes nothing sets `readOnlyHint: true`. A tool
  that may destroy or overwrite sets `destructiveHint: true`; as in MCP, a
  tool that sets neither counts as destructive. Such a tool moves to the
  Trash and never deletes for good: only Empty Trash deletes, behind the
  shell's own alert.
- Permissions: nothing runs while `agent-control` is off. An app's tools are
  listed and its service started only once the person allows the app in
  Settings › Assistant. Unless `agent-changes-without-asking` is on, before a
  destructive tool runs `malaysia-shell agent-alert` asks the person in a
  window that names the AI app (the `clientInfo` of MCP's `initialize`), the
  app, the action and its arguments, and asks for the person's name and
  password, checked with PAM as the lock screen's: Allow needs the name or
  the login of the session's own account and its password, Don't Allow and
  Escape refuse. The window has the glass and the corner of an alert and the
  shadow and lines of a window, is as wide as an alert and as tall as its
  content, has no title bar, moves by dragging where it has no control, does
  not zoom, stays above the other windows and is not listed among them. It
  shows a black lock in a white circle with the app's icon as its badge. The
  desktop behind it is not dimmed. While it shows, agents get no pointer and
  no keys.
- Two apps with a tool of the same name that open a common type: the one that
  is the default for it in `mimeapps.list` is marked preferred in both
  descriptions.
- `malaysia-mcp` follows `ToolsChanged`, provider files that appear, change
  or go, and changes of `agent-control` and the allowed apps.
- Activity: each `malaysia-mcp` owns `org.malaysia.Mcp.p<pid>` and publishes
  at `/org/malaysia/Activity` (`org.malaysia.Activity1`) the AI app's name
  (`Client`) and the ids of the apps whose tools it called, the latest last
  (`Accessed`). The menu bar's Activity capsule lists them, and gives the
  control of the pointer to the AI app whose latest call went to
  `org.malaysia.Accessibility`.

### Requirements on a real machine

The NixOS module sets up polkit, Adwaita Sans, the graphics drivers,
`pactl` and makes Fushi open folders unless `programs.malaysia.fushi.package`
is `null`. It also turns on the services behind Settings, each with `mkDefault` so
that the system can turn it off: PipeWire (unless PulseAudio is on; Sound
Enhancements need it, WirePlumber 0.5 or later and `pipewire`, `pw-cli` and
`pw-metadata` on the `PATH`), CUPS,
Avahi (which opens the mDNS port), GeoClue, GNOME Online Accounts and its
keyring, GVfs (servers and the accounts' files in Fushi), GameMode, UPower and power-profiles-daemon (unless TLP is on).
AccountsService is always on.

- A logind session or seatd. With logind no group is needed.
- The active VT: start from the TTY on the screen.
- polkit, for Ctrl+Alt+F1 to F12 under logind; without it the switch is
  refused and logged. The authentication agent needs polkit 127 or later,
  with `polkit-agent-helper.socket` enabled.
- Adwaita Sans (`adwaita-fonts`). Without it the compositor uses another sans
  font.
- A hardware GPU for `linux-dmabuf`; with a software GPU, clients draw on the
  CPU.

## License

MIT. See [LICENSE](LICENSE).
