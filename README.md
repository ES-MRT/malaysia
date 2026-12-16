# Malaysia

Malaysia is a Wayland compositor and desktop written in Rust on
[Smithay](https://github.com/Smithay/smithay), with macOS as its model. It is
being rebuilt from its foundation, one dependency at a time.
[ROADMAP.md](ROADMAP.md) says which step is in progress, what is missing and
what is not verified. Nested, Malaysia has run on a laptop with a real GPU;
directly on a real display it has not run yet.

## How Malaysia is put together

Malaysia is a set of separate processes. The compositor keeps the display,
input, capture, the lock protocol and the window effects; every other part is
a Wayland client.

| Program | Role |
|---|---|
| `malaysia-compositor` | Runs directly on DRM/KMS (libseat, udev, libinput) or nested in another Wayland session. Serves Desktops, full screen, Split View, Expansion, the effects below and the color picking portal. |
| `malaysia-expansion` | Opens or closes Expansion, Malaysia's Mission Control, through `limitless_expansion_v1`. Installed with a desktop entry and the icon `org.malaysia.Expansion`. |
| `malaysia-shell menubar` | The global menu bar: the focused app's menus, the status items and the clock, which reads as macOS 27's («Mon Dec 14  4:20 PM», «Lun 14 de dic  4:20 pm»). The status items sit right of the menus, 36 points apart, with ink and open pill as the titles'; Bluetooth, Wi‑Fi, Now Playing, Haibara and Control Center are original drawings fitted pixel by pixel to macOS 27.2's at 1x, and the clock matches its width, weight and baseline. The tray (StatusNotifierItem apps, as `org.kde.StatusNotifierWatcher`, with their dbusmenu menus or `Activate` when they have none; the newest left of the older ones; the newest hide first when the bar has no room left of the app menus; an icon's `-symbolic` or `-panel` variant, from the app's IconThemePath or the theme, drawn in the bar's ink before its coloured one; nm-applet and blueman, by Id and a SystemServices or Hardware Category, hidden while Wi‑Fi or Bluetooth shows, so there is one Wi‑Fi as on macOS), VPN (a switch per NetworkManager VPN or WireGuard profile), Display and Keyboard Brightness (Control Center's slider in its own panel, logind's `SetBrightness`), Sound (a speaker with one wave per third of the volume, Control Center's Sound slider), Focus (Do Not Disturb, the notification server's `DoNotDisturb`), Bluetooth, Battery (only when UPower has one; drawn as macOS 26 and 27 draw it, its level filled over a half-ink track, yellow in Low Power Mode and red at 20 % or less on battery, with a bolt knocked out of it while charging and, when Show Percentage is chosen, the percentage knocked out of it instead of beside it), Wi‑Fi, Now Playing, Timer (Control Center's in-shell timer with the time left; a click starts or stops it), Fast User Switching (the full name, account name or an icon; the accounts that can sign in and Login Window…, which locks the session), Haibara (its `Toggle`) and Control Center. Each follows `menubar.domain` live with macOS 27's defaults: Wi‑Fi, Battery and Haibara shown, Focus, Display, Sound, Now Playing and Timer only while active (Do Not Disturb on, a stream or player playing, a timer running), the rest off. A click of either button toggles an item's menu; moving along the bar with a menu open opens the next one. Wi‑Fi's menu has the switch, the known networks in range, Other Networks and Wi‑Fi Settings…; Bluetooth's the switch, the paired devices with a click to connect and the battery of connected ones, and Bluetooth Settings…; Battery's the level, the power source, Low Power Mode (power-profiles-daemon) and Battery Settings…; each Settings… row opens System Settings at that pane. Control Center is macOS 27's panel at 1x, 4 points under the bar and 5 from the screen's right edge: a grid of four 64-point columns laid out from `control-center.domain` (macOS 27's default: Wi‑Fi, Now Playing, Bluetooth, AirDrop, Stage Manager, Screen Mirroring, Dark Mode, Dock hiding, Focus, Display and Sound), where each module is 1×1, 2×1, 2×2 or 4×1 and the rest pack first-fit in reading order; the apps recording from the microphone (`pactl` source outputs) show in a pill on top. With transparency on there is no panel plate: each module floats as its own Liquid Glass, as on macOS 27; under Reduce Transparency the panel is solid. Its 34 controls follow macOS 27's categories; those with a backend work (NetworkManager, BlueZ, MPRIS, logind's `SetBrightness`, `pactl`, power-profiles-daemon, UPower, the notification server's Do Not Disturb, the Dock's autohide, an in-shell Timer and Stopwatch, Haibara's Apps view) and the rest are drawn dimmed. A click on a module's label expands it in place, with a spring, into Wi‑Fi's networks, Bluetooth's devices, Focus, Display (brightness, Dark Mode), Sound (volume and the output devices, `pactl set-default-sink`), Now Playing, Battery or Fast User Switching; Esc or a click outside goes back. Edit Controls, or Add Controls… in System Settings › Menu Bar (`EditControls` on `org.malaysia.SystemMenu`), enters an edit space, where the compositor fades out every app window and ignores Expansion, Desktop switches, search and the global gestures until Done or Esc (`limitless_expansion_v1.edit_controls`), and shows the Controls Gallery as its own panel centred above the Dock, moved by dragging its background and shorter on short screens; only Done or Esc ends it, and a dropped control takes the cell under the pointer while the modules it displaces move to the next free cells (search, the categories, What's New, each control at its size, a hover ⊕, Done): modules get a − badge, the free cells show as round placeholders, and a module or a gallery control is dragged into place while the others reflow; a module's corner drag or its right-click menu picks its size, and the menu adds it to or removes it from the menu bar through `menubar.domain`, as System Settings › Menu Bar does. Everything follows its service's signals through `cursetools`. Serves `com.canonical.AppMenu.Registrar`. Starts Fushi through D-Bus and restarts it when it ends. Its system menu, macOS 27's Apple menu without the logo and without App Store (Malaysia has no store), holds About This Computer and System Settings… with their symbols, Recent Items, Force Quit… (⌥⌘⎋), Sleep, Restart…, Shut Down…, Lock Screen (⌃⌘Q) and Log Out «name»… (⇧⌘Q, ⌥⇧⌘Q without the alert); the three shortcuts are the compositor's, sent to the menu bar's `org.malaysia.SystemMenu`. Recent Items lists, each alphabetically under its header, the last ten apps that opened a window (kept in `~/.local/share/malaysia/recent-items`), the last ten documents of `recently-used.xbel` and Fushi's last ten servers, then Clear Menu, which empties the apps and Fushi's recent servers and hides the documents used before it. The power items go through systemd-logind (`Suspend`, `Reboot`, `PowerOff`, `LockSession` and `TerminateSession` on the own session); what `CanSuspend`, `CanReboot` or `CanPowerOff` refuses is greyed. With Option held the ellipses drop and the action runs at once; otherwise `malaysia-shell power restart\|shut-down\|log-out` shows the alert, which acts by itself after a 60-second countdown. |
| `malaysia-shell about` | About This Computer, installed as `org.malaysia.About.desktop`: a fixed window, moved by its background, whose app id the compositor keeps out of the Dock, Expansion's app windows and the menu bar, which keeps the last app, yet draws it as the active window while it has the keyboard; sidebar glass covers it and blurs the desktop under it (opaque with Reduce Transparency) and only its close light is enabled. It shows a drawing of the computer, the model from DMI or the device tree, the screen size from the built-in panel's EDID, the processor (its model name, or on ARM the implementer and cores of `/proc/cpuinfo`), the memory, the startup disk's label, the serial number when DMI, hostnamed's `GetHardwareSerial` or the device tree give one, the system from `os-release` and Malaysia's version. |
| `malaysia-shell about-app <app-id>` | The standard About panel, as macOS's `orderFrontStandardAboutPanel`, for an app that brings none: the menu bar puts About «App» first in every app menu, moving there the app's own About when it exports one (an item whose label starts with About), and otherwise opens this panel. A fixed window under the same app id prefix, `org.malaysia.About.<app-id>`, so the compositor treats it as About This Computer and the app keeps its menus; one per app, raised again when asked twice. Its sidebar glass, close and minimize lights (zoom dimmed) and centred column follow macOS 27's: the app icon at 128 points, the name, the desktop entry's `Comment` (or `GenericName`, or the AppStream summary), «Version of App X» from the latest AppStream release, then the AppStream developer, licence and homepage, read from `metainfo`/`appdata` in the data dirs, a Flatpak app's own `share`, or a Snap's `snap.yaml`. A line with no data is left out. |
| `malaysia-shell force-quit` | Force Quit Applications, installed as `org.malaysia.ForceQuit.desktop` and opened by Force Quit… or ⌥⌘⎋: one window, kept out of the Dock and the menu bar as About's, that lists the running apps (the app ids of the toplevels, followed live) by name with their icons; Force Quit, or Return, kills the chosen app's processes in this session, and for Fushi the button reads Relaunch and opens it again. |
| `malaysia-shell dock` | The Dock, which follows Desktop & Dock's settings in `dock.domain` live: pinned apps, then open and recent apps, minimized windows (each a picture of the window, fitted to its tile, that magnifies with the other tiles under its app's icon) and the Trash, on Liquid Glass (tinted when `NSGlassTintAmount` in `appearance.domain` is 1); its clear glass brightens the wallpaper in light and darkens it in dark, as macOS 27's does, and follows the appearance live. Hovering an icon shows its name, and Running in Background under Fushi when it has no window, in a popover whose tail points at the icon, which the compositor draws on the menus' glass with their rim and shadow (opaque with Reduce Transparency) and which takes no pointer input. Size, magnification, position, auto-hide, the launch bounce (the icon's name rises and falls with it) and the open-app dots come from those settings; magnified, the icon under the pointer keeps its place and the Dock grows to each side by what grows there, as macOS 27's, and its motion steps once per frame the display shows; a right click opens a menu beside the icon whose tail points at it, measured from where the icon is drawn (magnified, bouncing or slid in), as macOS 27's, kept on the screen with the tail still on the icon, while the Dock stays magnified as it was until the menu closes: an app's menu as macOS 27's (its windows, the current one checked and minimized ones marked; its desktop entry's `Actions` while it runs; its last 10 files from `recently-used.xbel`; Options ▸ Keep in Dock, or Remove from Dock when it is not open, and Show in Fushi; Show All Windows, Hide, Quit, with Hide Others and Force Quit under Alt; Open when it is not open; Fushi has neither Options nor Quit, as Finder), the separator's menu (Turn Hiding and Magnification On or Off, Position on Screen, Minimize Using), and Close on a minimized window; a separator line in a menu starts at the text, as macOS 27's; dragging an icon reorders the kept apps while the others slide aside, an open or recent app dropped among them is kept, and dragging a kept app off the Dock removes it; files dropped on an app open with it, on the Trash go to the Trash, and a dropped desktop entry is kept where it lands; Ctrl+F3 (`org.malaysia.Dock.Focus`) moves the keyboard to it, where the arrow keys choose an icon, Return opens it and Escape leaves; Escape and the arrow keys work in its menus; an app's `com.canonical.Unity.LauncherEntry` count shows as a red badge; a folder's tile shows its newest items piled, or with Display as ▸ Folder its own icon bare (`folder-download`, `folder-documents`, `user-desktop`, `user-home`… for the XDG user directories), and a "?" when the folder is gone (renamed, moved, deleted or on a volume not mounted), as macOS's; its stack opens as a fan, a grid or a list, while its tile shows a white chevron on a translucent black plate in both appearances, as macOS 27's, with Sort by, Display as and View content as in its menu, Options ▸ Remove from Dock and Show in Fushi, and Open "name"; a folder dropped on the Dock's right side, or sent to `org.malaysia.Dock.AddFolder`, is kept beside where it lands, and files dropped on a folder's tile move into it (copied when it is on another volume, never replacing a file of the same name); its items show their real icons (a launcher's app icon, a file's thumbnail or its type's theme icon, the theme's folder), bare in the fan beside their names; the fan bends right along an arc as macOS 27's (a 3700-point circle, each row turned about 1° more than the one below, as many rows as fit above the folder's tile, magnified or not, with macOS's 29-point gap below the first); the fan's names and Open in Fushi's round button, with Finder's curved arrow, are capsules tilted with their row and the grid a popover whose tail points at the folder (fixed 96-point cells with 64-point icons, each name in at most two centred lines cut in the middle with an ellipsis and shown whole under the pointer, four rows before it scrolls; a folder opens inside it, with a back chevron at the top, and Open in Fushi with the curved arrow opens the folder shown); the list shows a folder's items in a submenu, which the compositor draws on the menus' glass with their rim and shadow (opaque with Reduce Transparency); the Trash's menu empties it after a confirmation (`user-trash` or `user-trash-full` from the GTK icon theme, its `Inherits` and `hicolor`, by BarrierKit's `ctappearance::icon_theme`). Opens an app through `org.freedesktop.Application` when its entry says `DBusActivatable=true`, otherwise runs the argv of its `Exec` without a shell, with an xdg-activation token in both cases (BarrierKit's `ctappearance::desktop_entry`, so a spaced file name stays one argument); a launch that fails, by D-Bus or by `Exec`, goes to its log with its error or exit status and stops the bounce, as on macOS. Draws an app's Icon Composer document (`icons/hicolor/scalable/apps/<Icon>.icon`) per icon style, or its themed icon: one drawn on macOS 27's grid (an 824-point continuous-corner body from 100 of 1024) fills the icon, as Finder's does, and any other, such as foot's, sits on a plate whose rim light follows its continuous corner. |
| `malaysia-shell haibara` | Haibara's ⌘Space window, Malaysia's Spotlight: a glass bar on the Overlay layer that ⌘Space (the compositor's Super+Space, sent to `org.malaysia.Haibara`) opens and closes. It opens as macOS 27's does: it fades in over 100 ms out of a light blur while its width settles from 110 % in 125 ms; it grows down in 200 ms as results arrive and their rows come once it stops, Escape with results clears the text and pulls the glass back to the bar in 165 ms with the rows clipped in it, and every close fades in about 100 ms while the compositor blurs the window out. Left untouched for 3 seconds, or under the pointer, the empty field narrows and the four browse buttons fade in beside it. It finds apps by name, files by name and content through `bk::search` and `haibarad`, each word of the query on its own, and answers sums and unit conversions; ↑ ↓ choose, Return opens, ⌘Return and ⌘R show a file in Fushi, ⌘I opens its Info window (both through `org.freedesktop.FileManager1`), ⌘C copies a file or an answer, Esc clears then closes, ↑ in an empty field recalls the last search, and the last row searches in Fushi. Space after an arrow key shows a file in Quick Look, a panel beside the bar with its thumbnail from the freedesktop cache, kind, size and age. `/pdf`, `/images` and the other kind words narrow the search to that kind, and Tab on an app or a folder narrows it to that app's file kinds or to that folder. ⌘1 to ⌘4, or the four buttons that show when the pointer is over the empty bar, open Apps, the grid that replaces Launchpad, which comes in from 107 % to its size and fades in over 120 ms and leaves growing back to 107 % as it fades in 100 ms, as macOS 27's Apps does (Reduce Motion keeps only the fade); Files, with four kind filters over Suggestions and Recents (`recently-used.xbel`); Actions, which has no actions yet; and Clipboard, which keeps no history. Apps open as the Dock opens them, now with an xdg-activation token. The bar drags from its magnifier and rim, stays on screen and under the menu bar, and keeps its place in `~/.config/malaysia/haibara-position`; the last 64 opened items and 16 searches live in `~/.local/share/malaysia/haibara-history`. |
| `malaysia-shell notifications` | The notification server (`org.freedesktop.Notifications`, spec 1.3) and Notification Center, on the Overlay layer with Liquid Glass. A notification shows as a banner at the top right, flush under the menu bar, for 5 seconds, longer while the pointer is on it, at most three at a time, and stays in Notification Center: one list feeds both. The menu bar's clock opens and closes the panel (`org.malaysia.Notifications.Toggle`), which slides in from the right; a click beside it or Esc closes it. Each app's notifications stack, with up to two cards peeking under the newest; a click on a stack expands it, under the app's name with Show Less and Clear All. The pointer on a card shows its clear button at the top left, which on a stack, or with Option held, becomes Clear All. A click on a notification invokes its `default` action or, without one, opens its app from its desktop entry. Under the list sits the Calendar widget, this month with today marked. The property `DoNotDisturb` on `org.malaysia.Notifications` keeps banners away while notifications still reach the list; a critical one (`urgency` 2) still shows. Each app's places and alert style come from `notifications.domain`, as macOS 27's: with Desktop off it shows only in the list; otherwise its banners are Temporary (as above, or for the notification's `expire_timeout`) or Persistent, whose banners stay until acted on, newest on top, never pushed out by later ones and stacked by app like the list; a critical notification or an `expire_timeout` of 0 is persistent too. The pointer on a card shows its actions on the right: one as a button, two or more under Options, and Reply for `inline-reply`, which opens a field with Send (`NotificationReplied`). An action sends `ActionInvoked` and removes the notification unless it is `resident`. Clearing a banner leaves it in the list (`NotificationClosed` 2 only for an app kept out of it or a `transient` one); a banner that ends on its own sends 1 when it leaves nothing behind. An app's first notification adds it to Settings. `cargo run -p malaysia-shell --example notify -- <app> <title> <body> [--actions N] [--reply] [--critical] [--resident] [--timeout ms] [--no-default]` sends one and prints what comes back. |
| `malaysia-shell lock` | The lock screen, as macOS 26's: the wallpaper (`MALAYSIA_WALLPAPER`, a JPEG, PNG or WebP picture), the date and the time large at the top, and the account's symbol, full name and an Enter Password field at the bottom. It locks every display with `ext-session-lock-v1`, checks the password with PAM (the `malaysia-lock` service) and unlocks only when PAM agrees. The compositor starts it, and starts another one if it dies while the session is locked; the screen stays locked meanwhile. |
| `malaysia-shell tray-item` | A StatusNotifierItem that tests the menu bar's tray; it only runs when called, never at login. It registers with `org.kde.StatusNotifierWatcher` on the session bus and prints each call it gets. `malaysia-shell tray-item <case>` takes `symbolic` (an `IconName` whose `-symbolic` and colour files are in its `IconThemePath`), `colour` (a colour SVG), `pixmap` (`IconPixmap` at 16 and 22 pixels), `no-menu` (only `Activate`, `SecondaryActivate`, `ContextMenu` and `Scroll`), `status` (`NewStatus` every 4 s through NeedsAttention, Passive and Active), `blink` (`NewIcon`, `NewTitle` and `NewToolTip` every 4 s) or `twin` (Category `Hardware`, Id `nm-applet`). All but `no-menu` serve a dbusmenu with an item, separators, a checkbox, a disabled item, a submenu and Quit, which ends the process. `--id`, `--title` and `--category` override them; several processes register as several items, in the order they start. |
| `malaysia-settings` | System Settings, installed as `org.malaysia.Settings.desktop` and opened from the system menu; `malaysia-settings x-malaysia-settings:<pane>` opens or brings it to a pane (`wifi`, `bluetooth`, `energy`, `menubar`, `displays`): the local account, Wi‑Fi, Bluetooth, Network, VPN, Energy or Battery, Displays, whose Resolution pop-up lists the scales the display supports as the size it looks like, from Larger Text to More Space with the automatic one marked Default, as macOS 27's scaled resolutions, and whose Refresh Rate pop-up lists Variable (its range from the EDID) when the display has adaptive sync and the rates of its native resolution, fastest first, as macOS 27's lists ProMotion or Variable and the fixed rates, and Menu Bar, laid out as macOS 27's: a card with Add Controls…, then Clock, whose Clock Options… sheet holds the day of the week, date, 24-hour time and AM/PM, and a row per status item with a checkbox, its coloured icon and, for Focus, Display, Sound, Now Playing and Timer, Show When Active or Always Show (Fast User Switching: full name, account name or icon), dimmed while unchecked; Menu Bar and Displays sit in their own sidebar group under the network panes, as on macOS 27, and Notifications in the next, laid out as macOS 27's: a card with its tile and description, Notification Center with its description and Show previews (Always, When Unlocked, Never), and Application Notifications, each app that has sent one with its icon, Off or which of Badges, Sounds and Desktop it uses; each app's page holds Allow notifications in a card with its icon, the Desktop, Notification Center and Lock Screen checkboxes with the Temporary or Persistent alert style, Show badges and Play sound, and Show previews (Default follows the pane's), kept in `notifications.domain`; on NetworkManager, BlueZ, UPower and power-profiles-daemon. Each pane starts its service the first time it shows and follows its signals. Its search field stays pinned under the traffic lights while the sidebar scrolls under it, with a line under it under Reduce Transparency, as macOS 27's. Clicking its empty search field opens, on popover glass right under it, Suggestions (the four panes visited most) and the last ten panes shown (Recents), both kept with the open pane; ↑ ↓ Return choose, Escape or a click elsewhere closes it. A held switch or slider knob is a clear lens the compositor draws over the track (`set_knobs`), which refracts the track without lightening or blurring it; under Reduce Transparency it stays an opaque knob. Its window is 865 points wide, as macOS 27's, opens no taller than the work area (down to 470), and its green button grows only the height; its sidebar is a fixed 271 points and cannot be dragged. Its Dock icon is `data/icons/hicolor/scalable/apps/org.malaysia.Settings.svg`. |
| `malaysia-wallpaper` | The wallpaper of every Desktop, drawn with `wgpu` on Vulkan. Also the xdg-desktop-portal Wallpaper backend. |
| `haibarad` | Haibara, the search service: Malaysia's Spotlight. Indexes the names under the home folder and each local volume a client asks about, and the words inside its documents, and answers `org.malaysia.Haibara1` on the session bus. D-Bus starts it on the first call. |
| `haibara-extract` | The content extractor `haibarad` starts for each batch of documents: reads their text in a sandbox and hands it back over its stdout. |
| `malaysia-config` | The crate that holds the desktop's settings, their defaults and how they are read. |
| `cursetools` | The crate of hand-written `zbus` proxies to NetworkManager, BlueZ, UPower and power-profiles-daemon, which follow each service's signals on a thread of their own; System Settings and the menu bar use it. |
| [BarrierKit](https://github.com/HBlanqueto/barrierkit) | `ctdesign` (design tokens), `ctappearance` (appearance store), `bk` (client toolkit) and `limitless` (the private protocols between apps and the compositor). |
| Fushi | The file manager, Malaysia's Finder. Its desktop is the only surface allowed on the Bottom layer. |

The code lives in `crates/`, one crate per program. Inside the compositor each
area has a folder: `backend/`, `config/`, `effects/` (blur in
`effects/blur/`), `protocols/`, `wallpaper/`, `windows/` and `workspaces/`.

### What the compositor does for apps

- **Frames.** Every window gets the macOS corner, outline, inner line and
  shadow; the shadow and the lines are shaded only around the window, never
  across its inside, where they draw nothing. Apps that ask for a server-side
  title bar (`xdg-decoration`, or `org_kde_kwin_server_decoration` for GTK 3
  apps with no header bar) get macOS's 32-point bar from `ctdesign`. GTK 4,
  libadwaita and BarrierKit apps keep their own bar.
- **Popups.** The compositor draws the outline and shadow of menus and
  popovers, and a popover's arrow. A popover grows from its button with
  macOS's spring. A dismissed menu stays drawn while its app fades it out.
- **Materials and glass.** A BarrierKit app can ask through
  `limitless_effects_v1` for a material or Liquid Glass behind part of a
  window, a bar or a popup. With Reduce Transparency each region is an opaque
  fill instead. A shell surface's plates fade with the surface through
  `set_opacity`, and every rect after the Dock's first is a plate of its own.
  A popup's material, frame lines and shadow turn with `set_rotation` about the
  centre of its shape, as the Dock's fan tilts its names.
- **Wallpaper tint.** Through `limitless_focus_manager_v1` the compositor tells
  a BarrierKit app the average colour of the wallpaper behind its window. The
  colour follows the window on each frame of a move and nears a new average
  over `DURATION_FAST_MS`. With `wallpaper_tinting`, a dark sidebar material
  takes `GLASS_SIDEBAR_TINT_K_DARK` of the same colour, and the app shifts its
  window, toolbar, content and form cards by one step towards it, as macOS's
  desktop tinting does.
- **Sheets, alerts and panels.** A modal child window (`xdg_wm_dialog_v1`) is
  a sheet and animates in and out; a BarrierKit panel behaves as `NSPanel`.
- **Minimize.** A minimized window goes into the Dock with the Genie effect.
- **Window motion.** Zoom moves the frame along macOS 27's sine over
  min(0.35, 0.24133 · ln(1 + d/100)) s, a tile along its overdamped spring
  (ω0 45, ζ 1.38), and a closing window fades and shrinks to 98 %; the traffic
  lights' glyphs fade out in about 160 ms and a pressed light relaxes in 132
  ms, as AppKit's.
- **Work area.** Windows open, zoom and tile inside the area the menu bar and
  the Dock leave free, as macOS's `visibleFrame`: a Dock shown at the bottom,
  left or right keeps its resting size (magnification does not count), an
  auto-hidden Dock keeps only its 2-point reveal strip, and an open stack
  keeps the same area. When that area changes, every window gets new
  `configure_bounds`, a zoomed or tiled window refits, and a window that was
  inside it moves or shrinks to stay inside.

### Design decisions

These decisions were made on 2026-11-25 and 2026-12-10. Only the process
model, the menu bar's use of `zbus`, `cursetools`, the lock screen and X11
apps are built; the roadmap says when each part comes.

| Part | Decision |
|---|---|
| System services | Hand-written `zbus` proxies to NetworkManager, BlueZ, UPower, power-profiles-daemon, logind, localed and accountsservice, in the crate `cursetools`. |
| Start | systemd user units. Most shell components are D-Bus activated; `auth` starts with `graphical-session.target`, and the compositor starts `lock`. |
| Agents | The `auth` component: polkit agent, NetworkManager secret agent, BlueZ agent and keyring prompter. |
| Notifications | Own `org.freedesktop.Notifications` server (spec 1.3). |
| Secrets | `oo7-daemon` with `pam_oo7`; `gnome-keyring` as fallback. |
| Audio | The `pipewire` crate; `pipewire-pulse` as fallback. |
| Portal | Own backend. Its picker is the permission to capture. |
| Screenshots | The compositor serves only `ext-image-copy-capture`. |
| Lock screen | The `lock` client on `ext-session-lock`, with PAM. If it dies, the screen stays locked. |
| Clipboard | The compositor serves data control; history lives in the launcher, off by default. |
| Privileged protocols | Hidden from clients that come through the security context, such as Flatpak. |
| X11 apps | `xwayland-satellite`. |
| Displays | Hand-written output management; night light through the gamma table. |
| Idle | `ext-idle-notify`, idle inhibit, logind's idle hint, `org.freedesktop.ScreenSaver`. |
| Keyboard | The compositor applies the xkb layout, defaulting to localed's. |
| Settings | One process owns the settings files and announces changes on D-Bus. |

## Build

1. Enter the development shell: `nix develop`.
2. Build: `cargo build`.

The compositor needs Linux. To build the package, run `nix build`.

## Run

### Run nested

1. In a Wayland session, run `nix develop -c ./dev.sh demo`, or
   `nix develop -c ./dev.sh demo ~/Pictures/wallpaper.heic` to show a
   wallpaper.
2. Start more clients with the socket that `dev.sh` prints, for example
   `WAYLAND_DISPLAY=wayland-1 foot`.
3. To quit, close the window or press Ctrl+C.

`dev.sh` starts the compositor, the menu bar, the Dock and `foot` on a
session bus of its own, with the built binaries on `PATH`. It writes the log
to `$XDG_RUNTIME_DIR/malaysia/demo.log`. If Fushi's D-Bus service file is
installed, Fushi appears too.

To run the compositor alone, use `cargo run`. It logs the backend it chose,
its socket name and why it stops. It starts no clients.

### Run directly on a display

1. Check the [requirements](#requirements-on-a-real-machine).
2. Switch to a free TTY and log in.
3. Start a terminal after the compositor, keep the log and stop after two
   minutes in case the keyboard does not answer:

   ```sh
   (sleep 3; WAYLAND_DISPLAY=wayland-1 foot) &
   timeout 120 malaysia-compositor >~/malaysia.log 2>&1
   ```

To pick a DRM device, pass it: `cargo run -- /dev/dri/card0`.

### Run as a login session on NixOS

1. Add the flake's module to the system and enable it:

   ```nix
   {
     inputs.malaysia.url = "github:HBlanqueto/malaysia/the-culling-branch";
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

The module adds the Malaysia session to the display manager,
`xwayland-satellite` for X11 apps, `NIXOS_OZONE_WL=1` so that Chromium and
Electron apps run on Wayland, `foot` for the
Dock, Haibara's D-Bus service and user unit, Malaysia's and GTK's portals,
polkit, the `malaysia-lock` PAM service, graphics drivers and Adwaita Sans as the default sans font.
`programs.malaysia.fushi.package` adds Fushi and
`programs.malaysia.iconTheme.package` the package of the Malaysia icon theme.
To show a wallpaper, set
`environment.sessionVariables.MALAYSIA_WALLPAPER` to a picture or video.

The session runs `malaysia-session`. It refuses to start while another
graphical session of the same user is running (`graphical-session.target` is
active), as `niri-session` does. It sets `XDG_CURRENT_DESKTOP`,
`XDG_SESSION_DESKTOP` and `XDG_SESSION_TYPE`, and picks the Malaysia icon
theme for GTK 4 through a `settings.ini` of its own in `XDG_CONFIG_DIRS`. It
starts the compositor on DRM with `WAYLAND_DISPLAY` and `DISPLAY` unset, so it
never nests by accident, hands its `WAYLAND_DISPLAY` and `DISPLAY` to D-Bus
activation and the systemd user manager, and starts `malaysia-session.target`, which brings
up `graphical-session.target` and one `malaysia-shell@<component>.service` for
the menu bar, the Dock, Haibara and the notifications; when
`MALAYSIA_WALLPAPER` names a file it starts `malaysia-wallpaper@<path>.service`.
systemd restarts a component that crashes (`Restart=on-failure`), and the apps
the Dock and Haibara open move into scopes of their own,
`app-malaysia-<app id>-<pid>.scope`, so a restart does not take them down.
When the compositor ends, it stops the target and puts back the user manager's
values of the variables it changed. The compositor's log is
`$XDG_RUNTIME_DIR/malaysia/session.log`, and the previous session's
`session.log.old`. On DRM the compositor takes the built-in panel (eDP, LVDS
or DSI) when one is connected, else the first connected display. On DRM the
compositor answers logind's `Lock` and `Unlock` for its session, so
`loginctl lock-session` and the menu bar's Lock Screen start the lock screen,
keeps the session's `LockedHint`, and holds a logind delay inhibitor so that
the screen is locked before the system sleeps. After `lock-screen.domain`'s
idle times without input it locks the screen and turns the display off (DPMS
off through KMS); any input turns it back on. An app's idle inhibitor holds
both off.

### Run in the vm.sh box

If you are on a Mac, use the Linux box of `vm.sh`: aarch64 Linux with Nix, a
virtual KMS display at `/dev/dri/card0` and a headless sway with VNC on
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
AdwaitaLegacy to hicolor, Noto and DejaVu fonts with fontconfig's standard
aliases, and rebuilds the font cache.

## Check

1. Run the static checks and tests:

   ```sh
   nix develop -c cargo fmt --check
   nix develop -c cargo clippy -- -D warnings
   nix develop -c cargo test
   ```

2. Run the NixOS machine check: `nix build .#checks.<system>.vm`. On a Mac,
   run `./vm.sh test /tmp/shots` to get its screenshots.
3. Run the session check: `nix build .#checks.<system>.session`.

The machine check boots NixOS, logs a user in on a TTY and runs the
compositor on the virtual GPU. It types into a terminal, moves the cursor,
switches VT and back, uses a text editor's menu, full screen and Split View,
opens Expansion by request and by a three-finger swipe on a virtual touchpad,
adds a Desktop and goes to it. A second machine with a 1600x900 panel checks
that the compositor picks scale 5/3; a unit test checks that a 14-inch
1080p panel gets 1.

The session check boots NixOS with the module and GDM, which logs a user in
to Malaysia. It checks that `malaysia-session` starts the compositor, the
menu bar, the Dock, Haibara and the notifications with
`XDG_CURRENT_DESKTOP=malaysia:X-Malaysia`, that `graphical-session.target`
is active with the compositor's `WAYLAND_DISPLAY`, that `DISPLAY` reaches
the shell and an X11 client connects to it, that the input, selection and
security context globals are served directly on DRM, that a second
`malaysia-session` refuses to start, that a crashed Dock is restarted, that
`loginctl lock-session` locks the screen and sets `LockedHint`, that a wrong
password leaves it locked and the user's password unlocks it, that
`loginctl unlock-session` unlocks it, that the sleep inhibitor is held, that
short idle times lock the screen and turn the display off and a key turns it
back on, and that ending the login session takes `WAYLAND_DISPLAY` out of the user
manager.

The menu bar's tray is tested with `malaysia-shell tray-item`, never with
third-party apps.

## Reference

### Configuration files

The files are TOML in `~/.config/malaysia/`, BarrierKit's store.
`MALAYSIA_CONFIG_DIR` moves the folder. Until Settings returns, edit them by
hand. A missing file or key takes its default.

| File | Key | Values | Default | Read |
|---|---|---|---|---|
| `appearance.domain` | `color_scheme` | `light`, `dark`, `dark_tint` | `light` | live |
| | `accent` | colour name | `blue` | live |
| | `reduced_motion` | `true`, `false`: springs land at once | `false` | live |
| | `contrast` | `true`, `false`: Increase Contrast | `false` | live |
| | `reduce_transparency` | `true`, `false` | `true` | live |
| | `wallpaper_tinting` | `true`, `false` | `false` | live |
| | `traffic_lights` | `standard`, `accent`, `wallpaper` | `standard` | live |
| `appearance.domain` | `NSGlassTintAmount` | `0` clear, `1` tinted | `0` | live |
| `dock.domain` | `persistent-apps` | desktop entry ids, in order | `["org.malaysia.Fushi", "org.malaysia.Apps", "malaysia-expansion", "foot"]` | live |
| | `tilesize` | 16 to 128 points | `48` | live |
| | `magnification`, `largesize` | `true`, `false`; 16 to 128 points | `false`, `128` | live |
| | `orientation` | `left`, `bottom`, `right` | `bottom` | live |
| | `mineffect` (or `minimize-effect`) | `genie`, `scale` | `genie` | each minimize |
| | `minimize-to-application` | `true`, `false` | `false` | live |
| | `autohide`, `autohide-delay`, `autohide-time-modifier` | `true`, `false`; seconds; seconds of the slide, 0.5 is 280 ms | `false`, `0.2`, `0.5` | live |
| | `launchanim`, `show-process-indicators`, `show-recents` | `true`, `false` | `true` | live |
| | `recent-apps` | desktop entry ids, the Dock writes it | `[]` | live |
| | `stack-view` | `automatic`, `fan`, `grid` or `list`, for every stack | `automatic` | live |
| | `stack-sort` | `added`, `name`, `modified`, `created` or `kind` | `added` | live |
| | `persistent-others` | folders shown as stacks before the Trash, `~/` for home | `["~/Downloads"]` | live |
| | `stack-display-as` | `stack` or `folder`, for every stack | `stack` | live |
| | `AppleActionOnDoubleClick` | `Fill`, `Zoom` (or `Maximize`), `Minimize`, `None` | `Fill` | not yet |
| `keyboard.domain` | `repeat-delay` | milliseconds | `200` | live |
| | `repeat-rate` | keys per second | `25` | live |
| `trackpad.domain` | `tap-to-click` | `true`, `false` | `true`, as GNOME | live, directly on a display |
| | `natural-scrolling` | `true`, `false`: content follows the fingers | `true` | live, directly on a display |
| | `secondary-click` | `two-fingers` (a click with two fingers), `bottom-right-corner` | `two-fingers` | live, directly on a display |
| `accessibility.domain` | `shake-to-locate` | `true`, `false`: the pointer grows while it is shaken from side to side, as macOS's Shake mouse pointer to locate; directly on a display | `true` | live |
| `displays.domain` | `refresh` | a table of display (`DP-1`) to `variable` or a rate in millihertz | `variable` when the display offers it, else its fastest rate | live |
| | `scale` | a table of display (`eDP-1`, nested `winit`) to a scale such as `1.25`; on a display, the closest one whose logical size is whole | on a display, mutter's rule with KWin's floor at 1.2; nested, the host's | live |
| `lock-screen.domain` | `idle-timeout-seconds` | seconds without input before the screen locks, `0` never | `600`: macOS asks for the password as soon as the display turns off | live |
| | `display-sleep-seconds` | seconds without input before the display turns off, `0` never; directly on a display | `600`, macOS's on power adapter | live |
| `haibara.domain` | `excluded` | absolute folder paths, never indexed | `[]` | live, rebuilds the index |
| | `paused` | `true`, `false`: no crawl, live changes still apply | `false` | live |

### Keys and gestures

Window keys put Super where macOS has fn and Alt where it has Command.
Super+Space, Super+M and the screenshot keys follow the key's place instead:
on a Mac keyboard Super is the Command key, so they are ⌘Space, ⌘M, ⇧⌘3,
⌃⇧⌘3, ⇧⌘4 and ⌃⇧⌘4. The screenshot keys go by the key, not the symbol, so Shift+3 works on
layouts where it types another character.

| Input | Action |
|---|---|
| Ctrl+Left, Ctrl+Right | Slide to the previous or next Desktop or Space. While a window is held by its bar, take it along. |
| Super+Space | Open or close Haibara, also over Expansion. |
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
| Super+M | Minimize into the Dock. |
| Shift+Super+3 | Screenshot of the whole display, saved on the Desktop (`XDG_DESKTOP_DIR`) as macOS names it: «Screenshot 2026-12-15 at 9.04.50 PM.png», «Captura de pantalla 2026-12-15 a las 9.04.50 pm.png», in 24-hour time when the menu bar's clock is. The pointer is left out. |
| Ctrl+Shift+Super+3 | The same screenshot, copied to the clipboard as `image/png`. |
| Shift+Super+4, Ctrl+Shift+Super+4 | The pointer becomes a crosshair; drag over an area to save it on the Desktop, or with Ctrl copy it. Escape cancels. |
| Super+F11, Alt+Mission Control key | Show Desktop: move every window off the display, or bring them back. |
| Ctrl+F3 | Give the keyboard to the Dock. |
| Three fingers up, down, sideways | Open Expansion, close it, slide the row. Only directly on a display. |
| Pointer held at the top edge | In full screen, show the menu bar. Holding a window there for 180 ms opens Expansion. |
| Ctrl+Alt+Backspace | Quit, also while a panel holds the keyboard in Expansion. Only directly on a display. |
| Ctrl+Alt+F1 to F12 | Switch VT, also while a panel holds the keyboard in Expansion. Only directly on a display. |

In Expansion you can also drag a window onto a thumbnail or "+", drag
thumbnails to reorder them, and drop a window on a full-screen thumbnail to
make a Split View. The menu bar's Window menu adds Fill, Center, Move &
Resize and Full Screen Tile.

### Protocols served

| Protocol | Notes |
|---|---|
| `wl_compositor`, `wl_shm`, `wl_output`, `wl_seat`, `wl_data_device_manager` | |
| `xdg_shell`, `xdg_activation_v1`, `xdg_wm_dialog_v1` | Modal dialogs are sheets. |
| `xdg-decoration`, `org_kde_kwin_server_decoration` | Server-side title bars. |
| `wp_fractional_scale_v1`, `wp_viewporter` | |
| `wp_cursor_shape_v1` | Directly on a display the compositor draws the shape from the Xcursor theme; nested, the host does. |
| `zxdg_output_manager_v1` (3) | The logical size of each display, its mode divided by its scale; `grim` and `slurp` need it. |
| `wp_presentation` | Hardware vblank times on a display, with a variable refresh under adaptive sync; nested, the time of the swap. |
| `linux-dmabuf` | Only with a hardware GPU. A commit waits until its buffer's GPU work is done. |
| wlr-layer-shell | Background: `malaysia-wallpaper`. Bottom: `fushi`. Top and Overlay: `malaysia-shell`. Others are closed. |
| `zwlr_foreign_toplevel_manager_v1` | Only `malaysia-shell`. |
| `org_kde_kwin_appmenu` | |
| `ext_idle_notifier_v1` (2), `zwp_idle_inhibit_manager_v1` | Idle times for `swayidle` and the like; an inhibitor holds them, the screen lock and the display sleep off while its surface lives. |
| `ext_session_lock_manager_v1` | While locked only the lock surface and the pointer are drawn, keys go only to it, and the compositor's shortcuts but Ctrl+Alt+Backspace and the VT switch are off. `locked` is sent after the first frame drawn without the desktop. A second lock is refused while the first lock client lives. |
| `ext_image_copy_capture_manager_v1`, `ext_output_image_capture_source_manager_v1` | Screen capture for `grim` and xdg-desktop-portal-wlr: the whole display into a `wl_shm` XRGB8888 or ARGB8888 buffer, upright, with the damage since the session's last frame. The pointer is drawn in when asked, only directly on a display. |
| `zwp_primary_selection_device_manager_v1` | Middle-click paste. |
| `zwp_pointer_constraints_v1`, `zwp_relative_pointer_manager_v1` | Pointer lock and confinement to a region for games and remote desktops, active while the pointer is on the surface; relative motion, accelerated and raw. |
| `zwp_text_input_manager_v3`, `zwp_input_method_manager_v2` | An input method types into the focused text field; its popup is placed against the field. |
| `zwp_virtual_keyboard_manager_v1` | `wtype` and on-screen keyboards. The device's keymap holds until a physical key comes, which brings back the seat's own. |
| `zwlr_virtual_pointer_manager_v1` (2) | `wlrctl` and remote desktops move the pointer, click and scroll; absolute motion spans the display. |
| `wp_security_context_manager_v1` | Flatpak marks its sandboxed apps; they do not see the screen lock, capture, input method, virtual keyboard or virtual pointer globals. |
| `wp_linux_drm_syncobj_manager_v1` | Explicit sync, only directly on a display whose driver has syncobj eventfds. A commit waits for its acquire point. |
| `limitless_window_style_v1` (3), `limitless_focus_manager_v1`, `limitless_effects_v1` (5), `limitless_arrange_v1` | BarrierKit's private protocols. |
| `limitless_expansion_v1` (2) | `toggle` only from `malaysia-expansion`; `show_app_windows` and `hide_app` only from `malaysia-shell`. |

A client is identified by the file behind `/proc/<pid>/exe`, which must be the
one installed beside the compositor.

### Environment

| Variable | Effect |
|---|---|
| `WAYLAND_DISPLAY` | When set and no device is given, the compositor runs nested. |
| `DISPLAY` | Set by the compositor for X11 apps: it claims the first free display (`/tmp/.X<n>-lock`), listens on `/tmp/.X11-unix/X<n>` and its abstract twin, and runs `xwayland-satellite :<n>` on those sockets, nested too; `malaysia-session` exports it. When `xwayland-satellite` is not in `PATH` there are no X11 apps. |
| `MALAYSIA_CONFIG_DIR` | Moves the configuration folder. |
| `XKB_DEFAULT_LAYOUT` | Keyboard layout, for example `es`. When it is unset, `malaysia-session` takes localed's X11 layout. |
| `MALAYSIA_DISABLE_TRIPLE_BUFFERING` | When set, a display keeps one frame in flight even when rendering takes longer than a refresh. |
| `XCURSOR_THEME`, `XCURSOR_SIZE` | The cursor theme, then Adwaita for the shapes it lacks, and the cursor size in points (24 when unset), drawn at the display's scale. |
| `RUST_LOG` | Log level per module, for example `smithay=debug`. `malaysia_compositor::frames=debug` logs, once a second while frames are drawn, how many were drawn, their mean and longest render time and how many took a whole refresh or more. |
| `XDG_CURRENT_DESKTOP=malaysia:X-Malaysia` | Set by `malaysia-session`. `malaysia` makes xdg-desktop-portal read `data/portal/malaysia-portals.conf`; `X-Malaysia` shows the entries marked `OnlyShowIn=X-Malaysia`. |
| `MALAYSIA_WALLPAPER` | The file `malaysia-session` passes to `malaysia-wallpaper`. Unset or missing, the session starts no wallpaper. |

### Wallpaper

`malaysia-wallpaper <file>` fills each display with a HEIC still (libheif), a
PNG or JPEG, or a looping MP4, MOV, MKV or WebM video (ferricast; H.264 on the
GPU with VA-API, other codecs on the CPU). Covered by a full-screen window, a
video drops to one frame a second. A HEIC with light and dark pictures, as
macOS's dynamic wallpapers have, shows the one of the current appearance and
changes with it. To change the picture, start a second
`malaysia-wallpaper` and end the first, or use the portal. It asks wgpu for
small memory blocks (`MemoryHints::MemoryUsage`), so a 1080p still keeps
about 44 MB of video memory.

The portal backend is `org.freedesktop.impl.portal.Wallpaper`, named
`org.freedesktop.impl.portal.desktop.malaysia`. `data/portal` holds
`malaysia.portal` and `malaysia-portals.conf`, which keeps gtk for every
other portal. The first request shows the portal's access dialog, which needs
`xdg-permission-store` and the gtk Access backend.

The same backend serves `org.freedesktop.impl.portal.Settings` with only
`org.freedesktop.appearance`, read from `appearance.domain`: `color-scheme`
(1 for `dark` and `dark_tint`, 2 for `light`), `accent-color` (the accent's
control colour from `ctdesign` in the current scheme, or out of range, which
means unset, when no accent is chosen), `contrast` and `reduced-motion`. It
emits `SettingChanged` when the file changes. `malaysia-portals.conf` lists
`malaysia;gtk` for Settings: xdg-desktop-portal merges both and the first one
wins a shared key, so gtk keeps serving the `org.gnome.*` keys. With
`XDG_DESKTOP_PORTAL_DIR` set, xdg-desktop-portal reads `malaysia-portals.conf`
from that folder. GTK 4 and libadwaita apps follow the scheme and the accent
live. Qt 6.5 and later read only `color-scheme` from the portal, and only with
`QT_QPA_PLATFORMTHEME=xdgdesktopportal`, since Qt has no `malaysia` theme; Qt
6.10 adds `contrast`, and no Qt reads `accent-color`. KDE apps take their
colours from `kdeglobals`, which Malaysia does not write.

The compositor serves `org.freedesktop.impl.portal.Screenshot` `PickColor` as
`org.freedesktop.impl.portal.desktop.malaysia.compositor`
(`malaysia-compositor.portal`), on the session bus it finds at start. A loupe
magnifies the pixels under the pointer; a click picks the middle one and
Escape cancels. Its `Screenshot` takes the whole display, saves it in
`$XDG_RUNTIME_DIR/malaysia` and answers its `file://` URI.

### Search

`haibarad` is one process per user. Two threads at idle CPU and I/O
priority read folders; no new crawl starts on battery or while paused. The
index keeps names, kinds, sizes, dates and `user.xdg.tags`, and skips hidden items, other users' homes, network, FUSE, kernel and snapshot
file systems. One file per volume lives in `$XDG_CACHE_HOME/malaysia/haibara/`
(folder 0700, files 0600; at its first start Haibara moves `malaysia/search/` and `search.domain` there, so nothing is rebuilt), with a journal beside it: each change the index
applies is appended there at once, and merged into the file after a minute
without changes, or ten seconds once the journal passes 8 MiB. At start the
journal is replayed over the file, a torn last record dropped, and only folders
whose time stamp changed are read again. fanotify marks keep it current, inotify where fanotify refuses,
each up to 80 % of the user's limit; folders past both are checked every 15
minutes. `haibarad --locate [--prefix] [--files] [--folders] [--tag
TAG] [--predicate QUERY] [--in FOLDER] [--tags] [WORDS…]` brings the index up to date, prints the
matches and a line of numbers on stderr.

Contents are read only while the index is idle, the system's load is below
half its CPUs, on mains power and not paused. `haibarad` starts
`haibara-extract` (beside its own binary) for up to 32 documents or
32 MiB, sends their paths on stdin and reads their text from stdout, in
length-checked frames of at most 1 MiB of text per document. The child runs
as the user at nice 19 and idle CPU and I/O priority, with 30 s of CPU,
256 MiB of address space, no file writes and no core dumps, and is killed
after 10 s on one document or 60 s for the batch. It opens its documents,
then sets `no_new_privs`, a Landlock domain that lets it read only those
files (and, from Landlock ABI 4 and 6, no TCP and no signals or abstract
sockets outside it), and a seccomp filter that allows only reading, memory
and exit system calls, writes to stdout and stderr, and no executable
memory; a refused call fails with `EPERM`. Without one of the two the
extractor runs and `Sandbox` says it is degraded; without both it does not
run. A document that crashes the child or runs out its time twice is
quarantined until its size or modification time changes (CVE-2025-31199,
Sploitlight). Plain text and source code (UTF-8, UTF-16 with a BOM,
otherwise Latin-1), Markdown, HTML, RTF, PDF (BarrierKit's `simple`), docx,
xlsx (shared strings), pptx, odt, ods, odp and EPUB are read, from scratch;
packages inflate at most 16 MiB per part and 64 MiB per file, and XML and RTF
stop at 256 levels. The words, folded for case and accents, go in a second
file per volume beside the index (`.words`, at most 8 million word
occurrences, 20 000 distinct words per document), through the same journal.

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
| `ContentState`, `ContentIndexed`, `ContentPending`, `ContentQuarantined` | `s`, `t`, `t`, `t` | `idle`, `extracting`, `paused` or `disabled`; documents whose words are indexed; documents waiting; documents quarantined. |
| `Sandbox` | `s` | `unknown` until the first batch, `confined`, `degraded: no landlock`, `degraded: no seccomp` or `refused: no landlock or seccomp`. |

A predicate is Spotlight's query language: `kMDItemFSName == "*x*"cdw`
(`*` and `?` wildcards; `c`, `d`, `w` ignore case, ignore accents, match at
word and CamelCase starts), `!=`, `<`, `<=`, `>`, `>=`, `InRange(a, low,
high)`, `&&`, `||`, `!` and parentheses, with dates as `$time.now(±s)`,
`$time.today(±days)`, `$time.yesterday`, `$time.this_week(±n)`,
`$time.this_month(±n)`, `$time.this_year(±n)`, `$time.iso(2026-12-13)` or
seconds since 2001, fixed when the query starts. It reads `kMDItemFSName` and
`kMDItemDisplayName`, `kMDItemUserTags`, `kMDItemPath`, `*` (name or tag),
`kMDItemContentType` and `kMDItemContentTypeTree` (from the extension, in
Apple's type names), `kMDItemFSSize`, `kMDItemFSContentChangeDate` and
`kMDItemTextContent` (each word of a document, folded for case and accents,
so `kMDItemTextContent == "inform*"cdw` finds «Informe»); another
`kMDItem…` attribute has no value, so it matches nothing. The text and the
other keys become a predicate too. A predicate is at most 4096 bytes, 128
comparisons and 32 levels deep.

The query object (`org.malaysia.Haibara1.Query`) sends its signals to its
caller only: `Added` and `Changed` (`a(aystx)`: path, kind, size, modification
time in nanoseconds), `Removed` (`aay`), at most 200 rows each, then
`Gathered` (`tb`: total, whether the index covers the whole scope), then live
changes, at most four times a second: a rename or a move is `Removed` and
`Added`, a new size, date or tag is `Changed`; `Failed` (`ss`) when its scope goes away. `Stop` ends it, as does
the caller leaving the bus.

`data/dbus-1/services` and `data/systemd/user` hold the D-Bus service file
and the user unit (`background.slice`, `CPUWeight=1`, `IOWeight=1`,
`MemoryMax=512M`); without a systemd user session D-Bus runs the `Exec` line.

### Requirements on a real machine

The NixOS module sets up polkit, Adwaita Sans and the graphics drivers.

- A logind session or seatd. With logind no group is needed.
- The active VT: start from the TTY on the screen.
- polkit, for Ctrl+Alt+F1 to F12 under logind.
- Adwaita Sans (`adwaita-fonts`). Without it the compositor uses another sans
  font. To give it to apps, on NixOS set
  `fonts.fontconfig.defaultFonts.sansSerif = [ "Adwaita Sans" ];`.
- A hardware GPU for `linux-dmabuf`; with a software GPU, clients draw on the
  CPU.

## License

MIT. See [LICENSE](LICENSE).
