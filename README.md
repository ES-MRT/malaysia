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
| Know how it fits together | [Architecture](docs/architecture.md), [libraries](docs/libraries.md) and [why there are patches](docs/patches.md) |
| Change the code | [Development](docs/development.md) and [extend Malaysia](docs/extend.md) |

Every page is in the [documentation index](docs/README.md): how each part is
used and, beside it, how it is built. [ROADMAP.md](ROADMAP.md) says what is
missing and what is not verified.

License: [MIT](LICENSE)
