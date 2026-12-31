# Malaysia

![Malaysia, a complete desktop for Linux, written in Rust](docs/images/malaysia-banner.svg)

Malaysia is a desktop for Linux with macOS as its model: windows, a menu bar, a
Dock, search, notifications, widgets, a lock screen, Settings and its own file
manager, [Fushi](https://github.com/ES-MRT/fushi). It is a Wayland compositor on
[Smithay](https://github.com/Smithay/smithay), and its panels and apps are built
with [BarrierKit](https://github.com/ES-MRT/barrierkit).

![The Malaysia desktop](docs/images/desktop.webp)

## Install

For now the guide covers NixOS only: [Install on NixOS](docs/install-nixos.md)
goes step by step, and you do not need to know flakes.

To try it in a window of the Wayland session you already use:

```sh
nix develop -c ./dev.sh demo
```

## Where to start

| You want to | Read |
|---|---|
| Use it every day | [Daily use](docs/daily-use.md), then [keys and gestures](docs/keys-and-gestures.md) |
| Make it yours | [Settings](docs/settings.md), [wallpapers](docs/wallpaper.md) and [your own shader](docs/shaders.md) |
| Know how it fits together | [Structure](#structure), [architecture](docs/architecture.md), [libraries](docs/libraries.md) and [why there are patches](docs/patches.md) |
| Change the code | [Development](docs/development.md) and [extend Malaysia](docs/extend.md) |

Every page is in the [documentation index](docs/README.md): how each part is
used and, beside it, how it is built. [ROADMAP.md](ROADMAP.md) says what is
missing and what is not verified.

## Structure

Malaysia is one repository with one program for each task. The compositor owns
the screen, the keyboard and the windows; everything else is a client that can
stop without closing your session.

```text
malaysia/
├── crates/              the code, one folder per crate
│   ├── compositor/      windows, input, effects, capture and the lock
│   ├── shell/           every panel and small window of the desktop
│   ├── settings/        Settings, malaysia-prefsd and the sound engine
│   ├── wallpaper/       what is behind the windows
│   ├── haibara/         the search index
│   ├── record/          the screen recorder
│   ├── dictation/       speech to text
│   ├── darling/         the bridge to macOS apps
│   ├── gamepad-layer/   the program that remaps game controllers
│   ├── tools/           what AI apps may ask, and who answers
│   ├── gamepads/        what each controller sends and takes
│   ├── people/          accounts and looks, for Greetings and Settings
│   ├── services/        Wi-Fi, Bluetooth, power, sound, printers
│   ├── shaders/         the drawings of the wallpaper
│   ├── config/          the settings, their defaults and the shortcuts
│   └── design/          sizes, colors and times (tokens.json)
├── data/                D-Bus and systemd services, portals, icons, session
├── nix/                 patches for the libraries of the package
├── protocols/           the Wayland protocol that Smithay does not have
├── docs/                one page per topic
├── dev.sh, vm.sh        run it in a window, or in a box on a Mac
└── flake.nix            the package and the NixOS module
```

### Who talks to whom

```mermaid
flowchart TB
  apps["Your apps"] -->|"Wayland"| comp["malaysia-compositor"]
  subgraph shell["malaysia-shell, one process per part"]
    bar["menubar<br/>with Control Center"]
    panels["dock, haibara, notifications,<br/>widgets, switcher, media-keys,<br/>screenshot"]
    windows["lock, greetings, force-quit,<br/>power, about, print…"]
  end
  comp <-->|"Wayland: layer surfaces, glass"| bar
  comp <-->|"Wayland: layer surfaces, glass"| panels
  comp -->|"D-Bus: open, next, volume…"| panels
  comp -->|"starts"| windows
  bar <-->|"D-Bus: orders"| panels
  bar -->|"starts"| windows
  wall["malaysia-wallpaper"] -->|"Wayland"| comp
  settings["malaysia-settings"] -->|"Write"| prefs["malaysia-prefsd"]
  prefs -->|"Changed"| comp
  prefs -->|"Changed"| shell
  portal["xdg-desktop-portal"] -->|"Print"| job["malaysia-shell print-portal"]
  job -->|"starts"| windows
  shell -->|"D-Bus, sockets"| system["NetworkManager, BlueZ, UPower,<br/>logind, CUPS, PipeWire"]
```

| Connection | How | Where in the code |
|---|---|---|
| Compositor and a panel, to draw | Wayland, with BarrierKit's private `limitless` protocols | `compositor/src/protocols/`, `shell/src/shared/base/layer.rs` |
| A key that opens a panel | One D-Bus call; the compositor does not wait for the answer | `compositor/src/shell_call.rs` |
| A key that locks, logs out or opens a system window | The compositor does it, so it works with the menu bar stopped | `compositor/src/shell_call.rs`, `lock.rs`, `logind.rs` |
| A panel that asks another one | One list of D-Bus orders | `shell/src/shared/orders.rs` |
| A setting that changes | `malaysia-prefsd` writes the file and tells everyone | `config/`, `settings/src/bin/malaysia-prefsd/` |
| An app that prints | The Print portal, a process that starts when it is needed | `shell/src/print/portal.rs` |

### Inside the shell

`malaysia-shell` is one binary, and its first argument says which part runs.
Each part has its folder and never uses the code of another part. What they have
in common is in `shared/`.

```text
crates/shell/src/
├── main.rs              which part runs
├── layers.rs            the test that keeps this order
│
├── menubar/             the bar and the menus of the apps
├── control_center/      Control Center, inside the bar's process
├── dock/  haibara/  notifications/  widgets/  screenshot/
├── switcher.rs  media_keys.rs  tray_item.rs
├── lock/                the lock screen and its editor
├── greetings/           the first login, and restoring your apps
├── auth/                password requests
├── print/               the print dialog and its portal
├── print_center/        the app with the print jobs
├── windows/             About, Force Quit, power, alerts, login items
├── tools/               what AI apps may ask the shell
│
└── shared/
    ├── edit/            edit mode: gallery, search, badges, what the pointer holds
    ├── cards/           the widget cards
    ├── player/          the song: cover, title, waveform, buttons
    ├── status/          battery, Wi-Fi, sound, Focus and their menus
    ├── look/  feeds/    glass, colors, ink  ·  clock, music, timer
    ├── orders.rs        the D-Bus orders between the parts
    └── base/            bus, layer surfaces, apps, windows, account, power
```

```mermaid
flowchart TB
  parts["The parts<br/>menubar, dock, widgets, lock…"] --> edit["shared/edit"]
  bar["menubar"] -->|"only the bar"| cc["control_center"] --> edit
  edit --> cards["shared/cards"] --> player["shared/player"] --> status["shared/status"]
  status --> look["shared/look"]
  status --> feeds["shared/feeds"]
  look --> orders["shared/orders.rs"]
  feeds --> orders
  orders --> base["shared/base"]
  base --> crates["services, config, design<br/>and BarrierKit"]
```

An arrow means «may use», and it also reaches everything below. The test in
`layers.rs` fails and names the file when an import goes up or sideways.

[Architecture](docs/architecture.md) follows a frame and a key through all this,
[libraries](docs/libraries.md) has what each crate is for, and [extend
Malaysia](docs/extend.md) says where a new piece goes.

## Trademarks

Malaysia is an independent project. It is not affiliated with, sponsored by or
endorsed by Microsoft, Sony Interactive Entertainment, Nintendo or Valve. Xbox,
PlayStation, DualShock, DualSense, Nintendo Switch, Steam and Steam Controller
are trademarks of their owners. Malaysia uses those names only as a reference, to
say which game controllers it works with. It uses no logo of theirs, and the
controller drawings are its own.

License: [MIT](LICENSE)
