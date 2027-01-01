# Architecture

Malaysia is a set of separate programs, not one large one. If the Dock crashes,
your windows stay and the Dock comes back. This page goes from the display up to
the apps.

## From the display to the apps

```mermaid
flowchart TB
  hardware["Display, GPU,<br/>keyboard, trackpad"] --- kernel["Linux kernel<br/>DRM/KMS, evdev"]
  kernel --- access["libseat, udev, libinput"]
  access --- comp["malaysia-compositor<br/>built on Smithay"]
  comp ---|"Wayland"| wall["malaysia-wallpaper"]
  comp ---|"Wayland"| shell["malaysia-shell<br/>menu bar, Dock, lock"]
  comp ---|"Wayland"| own["Settings, Fushi"]
  comp ---|"Wayland"| apps["GTK, Qt and<br/>Electron apps"]
  comp ---|"Wayland"| satellite["xwayland-satellite"]
  satellite ---|"X11"| old["X11 apps"]
```

- **The kernel** drives the hardware. DRM/KMS is its interface to displays:
  which picture each one shows and at what size. evdev is its interface to
  keyboards, mice and trackpads.
- **Three libraries open the hardware.** libseat gets permission for it from the
  login session, so the compositor never runs as root. udev tells when a device
  is plugged in. libinput turns raw touches into motion, scrolls and gestures.
- **The compositor** is the one program that draws on the display and reads the
  keys. It takes a picture from each app and joins them. It is built on
  [Smithay](https://github.com/smithay/smithay), a Rust library for this job.
- **Wayland** is the language between the compositor and the apps. An app asks
  for a window and hands over its picture; the compositor sends keys and clicks.
  [Protocols](protocols.md) lists each part of that language served here.
- **Everything else is a Wayland client**, also Malaysia's own panels. X11 is
  the older language: `xwayland-satellite` translates it, so the compositor
  knows only Wayland.

Why this split: the compositor keeps only what must not fail or must see every
window, which is the display, input, capture, the lock and the window effects.

## How a frame reaches the display

```mermaid
sequenceDiagram
  participant A as App
  participant C as Compositor
  participant G as GPU
  participant D as Display
  A->>C: A new picture of its window
  C->>C: Wait until just before the next refresh
  C->>G: Join windows, shadows, glass and pointer
  C->>A: You may draw the next one
  G->>D: Page flip
  D->>C: Shown, at this time
```

- **It draws late.** `crates/compositor/src/frames.rs` remembers how long recent
  frames took and starts just in time for the next refresh, so what you see is
  as new as possible. If nothing changes, nothing is drawn.
- **It draws ahead when needed.** If the GPU cannot finish within one refresh, a
  second frame may wait in line (triple buffering).
- **It may not draw at all.** Directly on a display, the picture of a
  full-screen app can go to the screen as it is, which saves the GPU's work.
- **The last step** is the [display filter](windows.md#display-filters), when
  zoom, a color filter, Night Shift or HDR is on.

[How a window is put together](windows.md#how-a-window-is-put-together) lists
the layers of one window. Where a key goes is in [Keys and
gestures](keys-and-gestures.md#from-the-key-to-the-action).

## The services beside them

Programs that do not draw talk over D-Bus, Linux's way for one program to call
another by name.

```mermaid
flowchart LR
  settings["malaysia-settings"] -->|"Write"| prefs["malaysia-prefsd<br/>org.malaysia.Preferences1"]
  prefs <--> files[".domain files"]
  prefs -->|"Changed"| comp["malaysia-compositor"]
  prefs -->|"Changed"| shell["malaysia-shell"]
  comp -->|"Toggle, Open;<br/>starts lock, force-quit"| shell
  shell -->|"CreateQuery"| search["haibarad<br/>org.malaysia.Haibara1"]
  settings --> system["NetworkManager, BlueZ,<br/>UPower, CUPS"]
  shell --> system
  ai["AI app"] --> mcp["malaysia-mcp"]
  mcp -->|"CallTool"| access["malaysia-accessibility"]
  access -->|"org.malaysia.AgentInput"| comp
```

- **One writer for the settings.** `malaysia-prefsd` alone writes the files and
  tells everyone what changed, so a switch in Settings acts at once everywhere.
  [Preferences service](configuration.md#preferences-service) has its interface.
- **The compositor never waits.** A key that opens a panel becomes one D-Bus
  call whose answer is not awaited (`crates/compositor/src/shell_call.rs`).
- **The compositor needs no panel to be safe.** It locks, logs out and starts
  Force Quit, the log out alert, the accessibility shortcuts and Dictation's
  alerts itself, so they work with the menu bar stopped.
- **Many open apps do not end the session.** Each app and window keeps files open
  in the compositor, and Linux gives a program a low limit (1024 is usual). The
  compositor raises its own to the most it is allowed, as mutter and KWin do, and
  gives the programs it starts the earlier one (`open_files.rs`).
- **Services start when called.** D-Bus starts `malaysia-prefsd`, `haibarad`,
  `malaysia-accessibility`, Haibara and the print portal on the first call, so a
  session that never searches or prints does not pay for it.
- **System services are not replaced.** Wi-Fi, Bluetooth, power and printing
  stay with the services Linux already has; the crate
  [`services`](libraries.md#the-crates) talks to them.

## Programs

| Program | Role |
|---|---|
| `malaysia-compositor` | Runs directly on DRM/KMS or nested in another Wayland session. Serves Desktops, full screen, Split View, Expansion, the [window effects](windows.md), screen capture, the screen lock and the color picking and Screenshot [portals](portals.md). Starts `xwayland-satellite` when the first X11 app connects and `malaysia-shell lock` when the session locks, and the [windows of the system](system-windows.md) that a key opens. |
| `malaysia-expansion` | Opens or closes Expansion, Malaysia's Mission Control, through `limitless_expansion_v1`. Its desktop entry and icon are `org.malaysia.Expansion`. |
| `malaysia-shell` | The desktop's own panels and windows, one process per component; see the next table. |
| `malaysia-settings` | [Settings](settings.md). |
| `malaysia-wallpaper` | The [wallpaper](wallpaper.md) of every Desktop, drawn with `wgpu` on Vulkan, and the Wallpaper portal backend. |
| `malaysia-record` | The [screen recorder](screenshots.md#record-the-screen): it records a display, a part of it or one window into an MP4 file until its capture stops. |
| `malaysia-sound` | The engine of [Sound Enhancements](settings/sound.md#sound-enhancements). |
| `malaysia-prefsd` | The [preferences service](configuration.md#preferences-service): the one writer of the `.domain` files, the resolved appearance and the Settings portal backend. With arguments it is a command line like `defaults`. |
| `malaysia-mcp` | The [Model Context Protocol](https://modelcontextprotocol.io) server that an AI app starts, on stdin and stdout. It gathers the [tools](ai-tools.md) of every app into one list, adds `list_apps` and `describe_desktop`, and tells the AI app what Malaysia is. |
| `malaysia-accessibility` | The [tool provider](ai-tools.md#providers) that reads and uses other apps through AT-SPI, Linux's accessibility bus, and the compositor's [agent input](ai-tools.md#agent-input). It ends with the session. |
| `malaysia-darling` | The bridge to [Darling](https://www.darlinghq.org), which runs [macOS apps](macos-apps.md). |
| `haibarad` | The search service behind [Haibara](haibara.md). |
| `haibara-extract` | The sandboxed content extractor that `haibarad` starts. |
| Fushi | The file manager, Malaysia's Finder, from [its own repository](https://github.com/ES-MRT/fushi). It draws the desktop's icons. |

### The shell's components

`malaysia-shell` is one binary. Its first argument says which component to run,
and each runs as a process of its own.

| `malaysia-shell` … | Shows |
|---|---|
| `menubar` | The [menu bar](menu-bar.md), [Control Center](control-center.md) and the system menu. |
| `dock` | The [Dock](dock.md). |
| `haibara` | [Haibara](haibara.md), Malaysia's Spotlight window. `haibara --apps` opens its Apps view, which the desktop entry `org.malaysia.Apps` runs; `haibara --toggle` shows or hides it. |
| `switcher` | The [app switcher](dock.md#app-switcher). |
| `media-keys` | Acts on the [volume, brightness and track keys](keys-and-gestures.md#volume-and-brightness) and shows their indicator. |
| `screenshot` | The [Screenshot toolbar](screenshots.md) and the floating thumbnail. `screenshot --open` opens the toolbar. |
| `notifications` | The [notification server and Notification Center](notifications.md). |
| `widgets` | The [desktop widgets](widgets.md). `widgets --edit` opens their gallery. |
| `lock` | The [lock screen](lock-and-login.md#lock-screen). |
| `greetings [--preview [--simulate]]` | [Greetings](lock-and-login.md#greetings), the setup assistant of a user's first login. |
| `login-items` | Nothing: it opens the [login items](#the-login-session) once. |
| `accessibility-shortcuts` | The [window with a switch for each accessibility feature](accessibility.md#turn-features-on-and-off-anywhere). |
| `about`, `about-app <app-id>`, `force-quit`, `power restart\|shut-down\|log-out` | [About, Force Quit and the power alerts](system-windows.md). |
| `auth` | The [authentication agent](system-windows.md#password-requests), polkit's agent for the session. It runs `authenticate` for each request. |
| `restore` | The [last window of Greetings](lock-and-login.md#your-apps-and-your-nixos-lines): the lines for NixOS, or the apps to install again. |
| `print <file> <title>`, `print-center [queue]` | The [print dialog and the print jobs](system-windows.md#printing). |
| `print-portal` | Nothing: it is the [Print portal](portals.md#who-serves-what), which opens `print` for the app that asks. |
| `tools` | The [tool providers](ai-tools.md#providers) of the shell and the system. |
| `agent-alert <app-id> <client> <action> <details>` | The alert that asks you before an AI app does something; see [permissions](ai-tools.md#permissions). |
| `dictation-alert offer\|microphone` | Asks whether to turn Dictation on, or says that there is no microphone; see [Dictation](settings/keyboard.md#dictation). |
| `tray-item <case>` | A menu bar item that [tests the tray](development.md#test-the-tray); it runs only when called. |

### Where the code is

`crates/` holds one folder per [crate](libraries.md#the-crates). Inside
`crates/compositor/src` each area has its own:

| Folder | What is in it |
|---|---|
| `backend/` | The two ways to run: `drm.rs` on a display, `winit.rs` nested. Scale, refresh rate and the GPU's driver. |
| `config/` | Applies a setting when it changes. |
| `effects/` | Corners, lines, shadows, text and, in `blur/`, glass. |
| `protocols/` | Malaysia's private protocols and those Smithay does not have. |
| `windows/`, `workspaces/` | Windows, tiling and Stage Manager; Desktops, full screen and Expansion. |
| `wallpaper/` | Where the wallpaper stands and what glass sees of it. |

Inside `crates/shell/src` each part has its folder and what they share is in
`shared/`; the [README](../README.md#inside-the-shell) has the tree and the order
of its layers.

## Names

Names follow macOS's rule:

- A generic name carries the `malaysia-` prefix, so it cannot collide in
  `/usr/bin`: `malaysia-compositor`, `malaysia-shell`, `malaysia-wallpaper`,
  `malaysia-settings`, `malaysia-expansion`.
- A product name stands alone, as Finder and Spotlight do: Fushi, Haibara, with
  its helper `haibara-extract`.
- A background daemon that D-Bus or systemd starts ends in `d`, as `cfprefsd`
  and `mds` do: `haibarad`, `malaysia-prefsd`.
- Desktop entries, icons and D-Bus names are `org.malaysia.<Name>`, such as
  `org.malaysia.Expansion.desktop`.
- The folders in `crates/` have no prefix, since nothing there can collide.

## The login session

```mermaid
sequenceDiagram
  participant L as Login screen
  participant S as malaysia-session
  participant C as malaysia-compositor
  participant U as systemd (user)
  participant P as Shell and wallpaper
  L->>S: Start
  S->>C: Start on the display
  C-->>S: Wayland socket and X11 display
  S->>U: Session variables
  S->>U: Start malaysia-session.target
  U->>P: Menu bar, wallpaper, sound, password agent, Greetings
  Note over U,P: The file greetings-done exists
  U->>P: Dock, notifications, widgets, login items
  C-->>S: Ends when you log out
  S->>U: Stop the target, restore the variables
```

The login screen runs `malaysia-session` (`data/session/malaysia-session`). It
refuses to start while another graphical session of the same user is running, as
`niri-session` does. Then it:

1. Sets `XDG_CURRENT_DESKTOP`, `XDG_SESSION_DESKTOP` and `XDG_SESSION_TYPE`,
   takes localed's X11 keyboard layout when it has one, and picks the Malaysia
   icon theme for GTK 4 through a `settings.ini` of its own in
   `XDG_CONFIG_DIRS`. It also points GTK and Qt at [Malaysia's
   portals](portals.md).
2. Starts the compositor on DRM with `WAYLAND_DISPLAY` and `DISPLAY` unset, and
   hands the compositor's values to D-Bus activation and the systemd user
   manager.
3. Starts `malaysia-session.target`, which brings up `graphical-session.target`,
   `malaysia-wallpaper.service`, `malaysia-sound.service` and one
   `malaysia-shell@<component>.service` for the menu bar, Greetings and the
   authentication agent. Fushi's own unit starts with
   `graphical-session.target`.

**After Greetings.** `malaysia-desktop.path` starts `malaysia-desktop.target`
once `greetings-done` exists: the Dock, the media keys, the notifications, the
Screenshot toolbar, the app switcher, the widgets and the login items.

**Login items.** `malaysia-login-items.service` opens once the apps with an entry
in `~/.config/autostart`, where Open at Login links them, unless `Hidden`,
`X-GNOME-Autostart-enabled=false`, `OnlyShowIn` or `NotShowIn` leaves them out.
Those of `/etc/xdg/autostart` are not opened.

**When something crashes.** systemd restarts a component after one second at
first and up to thirty between tries. The wallpaper gets `MALAYSIA_WALLPAPER`
when it is set; a wallpaper that fails to start does not end the login.

**At the end.** When the compositor ends, the script stops the target and puts
back the user manager's values. The log is
`$XDG_RUNTIME_DIR/malaysia/session.log`, and the previous session's
`session.log.old`; once the desktop runs, it is
[kept only when asked](graphics.md#keep-malaysias-logs). The compositor writes the
names of its Wayland and X11 displays in `session-display`, beside it, and the
script waits for that file.

## Design decisions

These decisions were made on 2026-11-25 and 2026-12-10.
[ROADMAP.md](../ROADMAP.md#not-built-yet) lists the parts not built yet. Why
each library was chosen is in [Libraries](libraries.md).

| Part | Decision |
|---|---|
| System services | Hand-written `zbus` proxies to NetworkManager, BlueZ, UPower, power-profiles-daemon, GeoClue, logind, localed and accountsservice, in the crate `services`; UDisks2 through BarrierKit's `simple::disks`, as Fushi. |
| Start | systemd user units for the shell components and the wallpaper; Haibara, `haibarad`, `malaysia-prefsd` and `malaysia-accessibility` are D-Bus activated; the compositor starts `lock` and `xwayland-satellite`. |
| Agents | An `auth` component: the polkit agent and the [network and Bluetooth agents](network.md#how-it-is-built) (built), and the keyring prompter. |
| Notifications | Own `org.freedesktop.Notifications` server (spec 1.3). |
| Secrets | `oo7-daemon` with `pam_oo7`; `gnome-keyring` as fallback. |
| Audio | The `pipewire` crate; `pipewire-pulse` as fallback. |
| Portal | Own backend. Its picker is the permission to capture. |
| Screenshots | The compositor takes the pictures and serves `ext-image-copy-capture` and the Screenshot portal; the toolbar is a shell component and the recorder, `malaysia-record`, a client of its own. |
| Lock screen | The `lock` client on `ext-session-lock`, with PAM. If it dies, the screen stays locked. |
| Clipboard | Data control in the compositor, not served yet; history lives in Haibara, off by default. |
| Privileged protocols | Hidden from clients that come through the security context, such as Flatpak. |
| X11 apps | `xwayland-satellite`, with [Malaysia's patch](patches.md#x11-windows-xwayland-satellite). |
| Displays | Hand-written output management; night light through the gamma table. |
| Idle | `ext-idle-notify`, idle inhibit, logind's idle hint, `org.freedesktop.ScreenSaver`. |
| Keyboard | The compositor applies the xkb layout, defaulting to localed's. |
| Settings | One process owns the settings files and announces changes on D-Bus. |

Night Shift was built as a tint in the compositor's [display
filter](windows.md#display-filters), not in the gamma table.
