# Libraries

A library is code written once and used by several programs. This page says how
Malaysia's programs share them, why each was chosen, and what it is kept away
from. [Architecture](architecture.md) says what each program does.

## Two ways to draw

The compositor and the apps draw with different tools, on purpose.

```mermaid
flowchart LR
  comp["malaysia-compositor"] --> smithay["Smithay"] --> gles["OpenGL ES<br/>and the display"]
  comp --> cosmic["cosmic-text"]
  shell["Shell, Settings,<br/>Fushi"] --> bk["BarrierKit bk"] --> freya["Freya core<br/>and Skia"]
  wall["malaysia-wallpaper"] --> wgpu["wgpu"]
  freya --> vulkan["Vulkan"]
  wgpu --> vulkan
```

- **The compositor stays small.** If it stops, the session ends. So it links
  neither Skia, a large drawing library, nor any toolkit. It draws rectangles,
  shadows and blur with short OpenGL ES shaders of its own.
- **Apps get a full toolkit.** Text fields, lists and icons need much more code.
  It lives in the apps' processes, where a crash closes one app.
- **Vulkan only.** The shell, Settings and the wallpaper draw with Vulkan and
  have no OpenGL path. One path is one thing to test; the kit's own frame loop
  needs control over when a frame is shown.

## The crates

A crate is Rust's unit of code. Malaysia has sixteen in `crates/`. An arrow means
«uses».

```mermaid
flowchart LR
  compositor["compositor"] --> tools["tools"]
  compositor --> design["design"]
  shell["shell"] --> people["people"]
  settings["settings"] --> people
  people --> services["services"]
  people --> design
  shell --> services
  shell --> tools
  shell --> design
  settings --> services
  settings --> tools
  settings --> shaders["shaders"]
  wallpaper["wallpaper"] --> shaders
  shaders --> design
  services --> config["config"]
  tools --> config
  haibara["haibara"] --> config
  dictation["dictation"] --> config
  layer["gamepad-layer"] --> gamepads["gamepads"]
  services --> gamepads
  gamepads --> config
  record["record"]
  darling["darling"]
```

To keep the drawing short it leaves out the direct uses that an arrow already
implies: `compositor`, `shell`, `settings`, `wallpaper` and `shaders` also use
`config`, and `settings` and `wallpaper` also use `design`. `record` and
`darling` use none of the others.

| Crate | What it holds | Programs it builds |
|---|---|---|
| `compositor` | Windows, input, effects, capture and the lock. | `malaysia-compositor`, `malaysia-expansion` |
| `shell` | Every panel and small window of the desktop. | `malaysia-shell` |
| `settings` | The panes, the service that writes the settings, and the sound engine with its effects as a LADSPA plugin. | `malaysia-settings`, `malaysia-prefsd`, `malaysia-sound`, `libmalaysia_effects.so` |
| `wallpaper` | The picture, video or shader behind everything. | `malaysia-wallpaper` |
| `shaders` | Every [shader](shaders.md): Fluid Ink, the Solar System, the snow, the rain, the black hole, the `.frag` files and what they read of the windows, the Dock and the pointer. | |
| `haibara` | The index of your files and the sandboxed reader of documents. | `haibarad`, `haibara-extract` |
| `record` | Frames in, MP4 out. | `malaysia-record` |
| `darling` | The bridge to macOS apps. | `malaysia-darling` |
| `dictation` | Speech in, text out, for [Dictation](settings/keyboard.md#how-dictation-works). | `malaysia-dictation` |
| `services` | What the system's services say: Wi-Fi, Bluetooth, power, users, sound, printers. | |
| `people` | A person's account as both Greetings and Settings show it: the picture picker, the characters, and the password and name of a new account; and the rows that choose a look: color, window controls, tint and icon style. | |
| `tools` | What every tool provider for AI apps is built on: the `org.malaysia.Tools1` D-Bus object, its tool tables and the MCP results. | `malaysia-mcp`, `malaysia-accessibility` |
| `gamepads` | What each game controller sends and takes: its buttons, lights, triggers and rumble. | |
| `gamepad-layer` | The program that gives games the buttons you chose in [Settings](settings/game-controllers.md). | `malaysia-gamepads` |
| `config` | The desktop's settings, their defaults and how they are read. | |
| `design` | The desktop's own design values (`tokens.json`): menu bar, Dock, Haibara, notifications, Spaces, Control Center and the window manager's motion. App values stay in `ctdesign`. | |

- **`services` writes its own proxies** with `zbus` instead of one crate per
  service. Each follows its service's signals on a thread of its own. It also
  holds the printing client for CUPS and the equalizer's sliders. Settings and
  the menu bar share it, so both show the same thing.
- **`shaders` has a switch.** Its `gpu` feature adds drawing. Without it, the
  simulation and the check of a custom shader build with no graphics library.
  `malaysia-wallpaper` draws with it, and so do the previews of the rain and
  the black hole in Settings; the preview of the snow uses the simulation alone.
- **`dictation` has a switch.** Its `engine` feature adds the program, which links
  sherpa-onnx; without it, only the text rules and their tests build, so
  `cargo build` needs no speech library. The flake builds the program as a package
  of its own (`nix build .#dictation`), and `nix develop` brings the library:
  `cargo build -p dictation --features engine`.
- **`record` is a program of its own** so that the video encoders are not loaded
  into every panel of the shell.
- **Few crates.** The helpers that serve one crate's data are built by
  that crate: `malaysia-prefsd` by `settings`, `malaysia-mcp` by `tools`.

## BarrierKit

[BarrierKit](https://github.com/ES-MRT/barrierkit) is the kit Malaysia and Fushi
are written with. It has its own repository, since apps outside this desktop,
also on macOS, use it. It has five crates:

```mermaid
flowchart LR
  apps["Shell, Settings, Fushi"] --> bk["bk<br/>windows and controls"]
  apps --> simple["simple<br/>small tools"]
  comp["Compositor"] --> look["ctappearance<br/>light, dark, accent"]
  comp --> limitless["limitless<br/>private protocols"]
  bk --> look
  bk --> limitless
  bk --> freya["Freya core, Skia"]
  bk --> sctk["sctk, ash"]
  look --> ctdesign["ctdesign<br/>sizes, colors, materials"]
  bk --> ctdesign
```

| Crate | What it gives | Who uses it |
|---|---|---|
| `ctdesign` | The sizes, colors, shadows and glass of apps, as Rust constants. | Both sides |
| `ctappearance` | The appearance you chose, resolved: dark or light, accent, tint. Also the client of the preferences service and the languages. | Both sides |
| `limitless` | The [private protocols](protocols.md#private-to-malaysia), with a client half and a server half. | Both sides |
| `bk` | Windows, controls, menus and text. | Apps only |
| `simple` | Optional tools: thumbnails, text of documents, disks, recent files, opening apps, the sound spectrum. | `shell`, `settings`, `haibara` |

- **Why both sides share three crates.** A window's corner is drawn by the
  compositor and its contents by the app. They must read the same number, so it
  is written once.
- **Those three never pull in Skia or Freya.** A check in BarrierKit
  (`scripts/check-client-only-deps.sh`) fails if they do, so the compositor
  cannot link them by accident.
- **One revision for all five.** `Cargo.toml` names one commit of BarrierKit in
  its five lines. Fushi should use the same one, so that a NixOS system builds
  and loads the kit once.

### Under `bk`

- **[Freya](https://github.com/marc2332/freya) core** builds the tree of
  controls and lays it out; **Skia** paints it. `bk` uses only Freya's core
  crates, at exactly 0.5.4, never `freya` or `freya-winit`: those open the
  window themselves, and `bk` needs to own the Wayland connection to ask for
  glass, panels and popovers.
- **sctk** (Smithay's client toolkit) speaks Wayland, **calloop** waits for
  events and **ash** speaks Vulkan.
- It says what each control is through **AccessKit**, so screen readers and [App
  Control](ai-tools.md#app-control) can read it.

## The compositor's libraries

| Library | Why | What it is not used for |
|---|---|---|
| [Smithay](https://github.com/smithay/smithay) | The parts of a compositor in Rust: displays, input, the session and most Wayland protocols. It leaves the design to you, which mutter and KWin do not. | Looks and behavior: the title bars, tiling, Desktops and effects are Malaysia's. |
| `smithay-drm-extras` | Finds which displays are plugged in and gives each its own output of the GPU. | |
| OpenGL ES (through Mesa or the GPU's driver) | Smithay's renderer uses it, and every GPU driver on Linux has it. | Custom shaders and the wallpaper. |
| `cosmic-text` | The few texts the compositor draws, such as a title bar or the name of a Desktop (`effects/label.rs`). | Any other text; apps use Skia. |
| `calloop` | One loop that waits for the display, the keys and the clients at once. | |
| `zeno` | Turns the outlines of the pointers into pixels at the exact size. `cosmic-text` already brings it. | Any other drawing. |

GNOME's mutter and KDE's KWin are the references for behavior. They are GPL and
Malaysia is MIT, so their code is read to learn and never copied.

## Pictures, video and sound

```mermaid
flowchart LR
  heic["HEIC file"] --> heif["libheif"] --> wall["malaysia-wallpaper"]
  video["MP4, MKV, WebM"] --> ferri["ferricast"] --> wall
  shader["Fluid Ink, snow, rain,<br/>.frag file"] --> crate["shaders"] --> wall
  wall --> wgpu["wgpu on Vulkan"]
  frames["Captured frames"] --> rec["malaysia-record"]
  rec --> enc["ferricast, OpenH264,<br/>opus-rs"] --> mp4["shiguredo_mp4"]
```

| Library | Why | What it is not used for |
|---|---|---|
| `wgpu` | Runs WGSL and GLSL shaders safely, on Vulkan. | Windows of apps: `bk` draws those. |
| `libheif` | Reads HEIC, the format of macOS's light and dark wallpapers. | JPEG and PNG, which the `image` crate reads. |
| `ferricast` | Plays and encodes video in Rust, with VA-API: the GPU's own video unit. On an AMD Renoir, a 1080p loop went from 85 % of a CPU core to 13 % with it. Malaysia uses [a fork](patches.md#video-on-the-gpu-ferricast). | Sound of the wallpaper, which has none. |
| OpenH264 | Encodes a recording on the CPU when the GPU cannot. | |
| `opus-rs`, `shiguredo_mp4` | The microphone's sound in a recording, and the MP4 file around it. | |
| [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), on ONNX Runtime | Recognizes speech for Dictation, on the CPU. nixpkgs builds both, so nothing is downloaded while building; `bindgen` reads its C header. | The compositor and Settings, which do not link it. |
| `pactl` and PipeWire (programs) | Volume and devices go through `pactl`. [Sound Enhancements](settings/sound.md#sound-enhancements) are a chain of filters PipeWire runs. | |

The wallpaper is not written with `bk`: it needs a bare surface with no controls,
so it uses `sctk` directly.

## Talking to other programs

| Library | For |
|---|---|
| `zbus` | All D-Bus, in Rust, so no D-Bus C library is linked. |
| `reis` | Emulated input: `malaysia-accessibility` moves the pointer and types for an AI app through it. |
| `atspi-common` | The names and roles of other apps' controls. |
| `simple::disks` | UDisks2, to mount and eject, the same code as Fushi. |

## Small ones

| Library | For |
|---|---|
| `serde`, `toml`, `serde_json` | Read and write the settings, and the messages of tools. |
| `quick-xml` | XML, such as a macOS app's `Info.plist`. |
| `i18n-embed`, `rust-embed` | The [texts in each language](extend.md#add-a-text-or-a-language), stored inside the program. |
| `tz-rs` | The time in other cities, for the World Clock widget; the C library knows one zone at a time. |
| `png` | Writes a screenshot. |
| `crc32fast` | Finds a damaged index file in Haibara. |
| `zeroize` | Erases a password from memory after use. |
| `tracing` | The log. |

## How a new one is chosen

- A library must pay for the time it takes to build. If it gives one function,
  that function is written here instead.
- `default-features = false`, and only the features in use.
- One new library per step, with something to see for it, so a problem has one
  possible cause.
- Speed is measured before and after. The video libraries are the only ones built
  with optimization in debug builds, since VP9 played at 2.7 frames a second
  without it and at 30 with it.
