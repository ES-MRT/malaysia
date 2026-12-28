# Patches and forks

Malaysia installs a few programs of others with changes. Each one is here with
the problem you would see without it, and when it can go. You need to do nothing:
the [NixOS module](install-nixos.md#what-the-module-sets-up) sets them up.

A **patch** is a small file of changes applied while a program is built. A
**fork** is a copy of its code with Malaysia's changes on top. A **pin** names
the exact version to use.

## How one is chosen

```mermaid
flowchart TB
  problem["Something looks or<br/>works wrong"] --> own{"Can Malaysia<br/>fix it?"}
  own -->|"yes"| code["Fix it in Malaysia"]
  own -->|"no"| setting{"Is there a setting<br/>or a plugin?"}
  setting -->|"yes"| use["Use it"]
  setting -->|"no"| small{"Is the change<br/>small?"}
  small -->|"yes"| patch["Patch in nix/"]
  small -->|"no"| fork["Fork with its own<br/>repository"]
```

| Piece | Kind | Where |
|---|---|---|
| [`xwayland-satellite`](#x11-windows-xwayland-satellite) | Patch | `nix/xwayland-satellite-window-geometry.patch` |
| [`appmenu-gtk-module`](#gtk-3-menus-appmenu-gtk-module) | Patch | `nix/appmenu-gtk-module-wayland-realize.patch` |
| [GVfs](#onedrive-files-gvfs) | Patch | `nix/gvfs-onedrive-remove-item.patch` |
| [libadwaita](#gnome-apps-libadwaita) | Fork | [ES-MRT/libadwaita](https://github.com/ES-MRT/libadwaita) |
| [ferricast](#video-on-the-gpu-ferricast) | Fork | The `ferricast-*` lines of `Cargo.toml` |
| [Qt platform theme](#qt-apps-the-platform-theme) | Plugin of our own | `data/qt-platformtheme/` |

## X11 windows: `xwayland-satellite`

- **Without it:** OnlyOffice shows its border and shadow away from the window,
  around an empty margin. Firefox on X11 has a second, solid border. WPS Office
  opens in full screen. Some windows are blurred by a pixel at 125 %.
- **What it does:** an X11 app that draws its own shadow says how wide it is in
  the property `_GTK_FRAME_EXTENTS`. The patch reads it, passes the window's real
  edge to the compositor, and announces the property, or GTK 3 draws the solid
  border.
- It also opens a window that starts maximized as a window, keeps its size while
  maximized or in full screen, rounds sizes at fractional scales ([issue
  479](https://github.com/Supreeeme/xwayland-satellite/issues/479)) and gives a
  dialog without decorations a window of its own.
- **Why a patch:** the compositor speaks only Wayland and never sees that
  property. Only `xwayland-satellite` knows both sides.
- **When it can go:** when the program does this itself. The patch is for 0.8.3
  and has not been proposed there yet. [ROADMAP.md](../ROADMAP.md) lists what was
  checked and what still fails.

## GTK 3 menus: `appmenu-gtk-module`

- **Without it:** on Wayland the menus of GTK 3 apps such as Mousepad stay
  inside their window and never reach the menu bar.
- **What it does:** the module gives the menu's address once the window exists.
  It asked for it a moment too early, before GTK had created the Wayland window.
  The patch moves one call.
- **Why a patch:** it is a few lines in the module's `src/hijack.c`, and no
  setting changes that order.
- `flake.nix` builds it from the source nixpkgs already has
  (vala-panel-appmenu 25.04), only for GTK 3, and compiles its settings schema:
  a GTK 3 app closes at once if it loads the module and finds no schema.
- **When it can go:** when the module itself asks after the window is created
  and nixpkgs ships that version.

## OneDrive files: GVfs

- **Without it:** a OneDrive folder that had files cannot be deleted: its files
  go, the folder stays and an error shows. A name you deleted cannot be used
  again until the account is mounted again.
- **What it does:** GVfs keeps a list of the items it has seen. It added an item
  under one name of its folder and looked for it under another, so a deleted one
  was never taken out. The patch uses the same name for both.
- **Why a patch:** it is two lines in GVfs's `daemon/gvfsbackendonedrive.c`, and
  no app can correct that list from outside.
- It was checked against a stand-in for OneDrive's server, not with a real
  account. GVfs is built on your computer, as no ready-made copy has the patch.
- **When it can go:** when GVfs itself fixes it. The patch is for 1.62.0 and has
  not been proposed there yet.

## GNOME apps: libadwaita

libadwaita is the library that draws GNOME's modern apps. **Without the fork**
they still work, but look and behave as on GNOME: their ☰ menu is not in the menu
bar, they round your accent to one of a few colors and take no wallpaper tint.

| Added file | What it does |
|---|---|
| `src/adw-global-menu.c` | Publishes the ☰ menu for the [menu bar](menu-bar.md#where-the-menus-come-from), with each item on or off as in the app. |
| `src/adw-focus-mode.c` | In full screen the app's top bar slides with the menu bar. Tells the window the color of the wallpaper behind it. |
| `src/adw-live-appearance.c` | Applies the exact accent and Malaysia's colors to open apps at once; [Portals](portals.md#libadwaita) says how. |

- **Why a fork:** these are changes inside the library's own widgets, about 3,000
  lines, and libadwaita has no way to load a plugin. The standard settings carry
  only light or dark and an accent it rounds.
- **It stays quiet elsewhere.** On another desktop, where Malaysia's protocols
  and settings are missing, it changes nothing. `ADW_DISABLE_GLOBAL_MENU`,
  `ADW_DISABLE_FOCUS_MODE` and `ADW_DISABLE_LIVE_APPEARANCE` turn each part off.
- **How it is installed:** `system.replaceDependencies` swaps the library in
  apps that are already built, so you do not compile GNOME's apps. It needs both
  to have the same name and version, so the fork keeps those of nixpkgs.
- **When it can go:** not soon. It would need libadwaita to publish menus and
  take exact colors by itself.

## Video on the GPU: ferricast

- **Without it:** a screen recording could not be made by the GPU. ferricast's
  encoder gave the video driver the address of a box instead of the header inside
  it, so the recorder had to use the CPU.
- **What it does:** three changes. The driver gets the header itself. The areas
  of a picture are kept until the driver has read them. The encoder accepts a
  part of a picture, for recording a portion.
- **Why a fork:** it is a Rust library, and Cargo takes a changed one from a
  repository, not from a patch file.
- **When it can go:** when its author takes the three changes, proposed in
  [ferricast#8](https://github.com/SergioRibera/ferricast/pull/8). Then the lines
  in `Cargo.toml` go back to the original.
- It has not run on a real graphics card yet. Without a working encoder the
  recorder uses the CPU, as before.

## Qt apps: the platform theme

- **Without it:** Qt apps would keep a look of their own and follow neither your
  accent nor dark mode.
- **What it is:** a small plugin that Qt loads in every app. It takes the colors,
  fonts and icons `malaysia-prefsd` prepares and repaints when they change.
- **Why our own:** it replaced `qt6ct`, which needed its own settings files.
  [Portals](portals.md#qt) says why it is the one piece of C++ here.
- **When it can go:** it stays; it is Malaysia's part of Qt's normal way to fit a
  desktop.

## Pins

Nothing is taken as «the latest». Each version is named, so what you install is
what was tested.

| Pinned | Where | Why exact |
|---|---|---|
| Smithay | A commit in `Cargo.toml` | It is the original, not a fork. Its interface changes between commits, so it moves only on purpose. |
| BarrierKit | One commit, five lines in `Cargo.toml` | Its crates depend on each other and must match. |
| Freya | `=0.5.4` | BarrierKit's frame loop follows Freya's own closely, so another version could break it without an error. |
| Fushi, the icon theme, libadwaita | A commit in `flake.nix` | They come from other repositories. |
| BarrierKit's Skia | The `barrierkit` input of `flake.nix` | Only a ready-built Skia is taken from it, so it moves when Skia does, not with every commit of the kit. |

## Small fixes in the setup

| Fix | Without it |
|---|---|
| `libdbusmenu-glib` on `LD_LIBRARY_PATH` | Electron apps such as VS Code publish no menu: they look for that library and nixpkgs' Electron does not carry it. |
| `NIXOS_OZONE_WL=1` | Chromium and Electron apps start as X11 apps instead of Wayland ones. |
| `patchelf --add-rpath` of the Vulkan loader | The shell, Settings and the wallpaper do not find Vulkan, which they open while running. |
| `hardeningDisable = [ "fortify" ]` in the development shell | Smithay's checks for the graphics buffer library fail with no message. |
| `NIX_OUTPATH_USED_AS_RANDOM_SEED` in the build | Some build steps of the dependencies run again on every change of Malaysia's code; see the [crane discussion](https://github.com/ipetkov/crane/discussions/518). |

## Code and data of others

[`NOTICE`](../NOTICE) names each file that comes from someone else and its
license.

| What | From | License |
|---|---|---|
| `protocols/gtk-shell.xml` | GTK, unchanged | LGPL-2.1-or-later |
| Parts of the window clip shader and of moving and resizing | Smithay | MIT |
| The corner's curve | figma-squircle | MIT |
| The method of the shadow | Evan Wallace | CC0 |
| The method of Fluid Ink | WebGL-Fluid-Simulation | MIT |
| The Earth of the Solar System, by day and by night | NASA Earth Observatory, made smaller | Public domain |
| The animals of the Solar System | PhyloPic, made smaller | CC0 1.0, public domain |
| The sound of a room, in `data/surround` | MIT Media Lab's KEMAR recordings | Free, with credit |
| The pictures in `data/characters` | Noto Emoji, modified | OFL-1.1 |

mutter, gnome-shell, KWin and plasma-workspace are GPL. They are read to learn
how a thing should behave, and none of their code is here.
