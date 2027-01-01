# Development

How to build Malaysia, try it without touching your own desktop, and check a
change. The compositor needs Linux; on a Mac, use [the
box](#run-in-the-vmsh-box). Every tool comes from the flake, the file that lists
them, so Nix is the only thing to install.

```mermaid
flowchart LR
  edit["Edit the code"] --> demo["./dev.sh demo<br/>in a window"]
  demo --> checks["fmt, clippy, test"]
  checks --> machine["NixOS machine<br/>and session checks"]
  machine --> tty["On a real display,<br/>from a TTY"]
```

## Build

```sh
nix develop
cargo build
```

`cargo build -p shell` builds one [crate](libraries.md#the-crates), named
by its folder in `crates/`; the program is `target/debug/malaysia-shell`.

`nix build` builds the package. The flake builds it with
[crane](https://crane.dev) in two steps: the dependencies, rebuilt only when
`Cargo.lock`, the toolchain or nixpkgs change, and Malaysia on top of them. So a
change to one line took 8 minutes instead of 17 on a laptop. The package does not
run the tests; the [check](#check) does.

## Run nested

In a Wayland session this opens Malaysia in a window, with a wallpaper if you
name one:

```sh
nix develop -c ./dev.sh demo ~/Pictures/wallpaper.heic
```

Start more clients with the socket that `dev.sh` prints, for example
`WAYLAND_DISPLAY=wayland-1 foot`. To quit, close the window or press Ctrl+C. The
log is `$XDG_RUNTIME_DIR/malaysia/demo.log`.

It touches nothing of a running session, so you can break it freely:

- It starts, on a session bus of its own, the compositor, the menu bar,
  [Greetings](lock-and-login.md#greetings) until it is done and then the Dock,
  Haibara, the notifications, the widgets and the rest of the shell,
  `malaysia-sound`, `foot` and the wallpaper, with the built binaries on `PATH`.
- It serves `haibarad` and `malaysia-prefsd` by D-Bus activation, the desktop
  entries and the Malaysia icons, and Fushi when its D-Bus service file is
  installed.
- Its bus starts without the host's `WAYLAND_DISPLAY` and `DISPLAY` and gets the
  nested ones, and its document portal mounts in
  `$XDG_RUNTIME_DIR/malaysia/demo`, not over the host's.
- It works on copies of the configuration and data folders, made in that folder
  at each start unless `MALAYSIA_CONFIG_DIR` or `MALAYSIA_DATA_DIR` is set, and
  keeps its display files there (`MALAYSIA_RUNTIME_DIR`).
- When it ends it stops every process on its bus.

On NixOS it draws with the system's graphics drivers, from `/run/opengl-driver`;
elsewhere with the development shell's Mesa.

- `cargo run` runs the compositor alone. It logs the backend it chose, its socket
  name and why it stops.
- `RUST_LOG` chooses what is logged; see [environment
  variables](configuration.md#environment-variables).
- Inside, `malaysia-shell greetings --preview` opens
  [Greetings](lock-and-login.md#try-it-again) again without changing a setting.

### A second display

`MALAYSIA_NESTED_SECOND_OUTPUT=1600x900` adds a second display of that size to
the right of the window. It is not shown, but clients see it, the pointer and
windows cross onto it, and `grim -o unseen` captures it. Each `SIGUSR1` to the
compositor unplugs it or plugs it back in.

## Run directly on a display

1. Check the [requirements](#requirements-on-a-real-machine).
2. Switch to a free TTY and log in.
3. Start a terminal after the compositor, keep the log and stop after two
   minutes in case the keyboard does not answer:

   ```sh
   (sleep 3; WAYLAND_DISPLAY=wayland-1 foot) &
   timeout 120 malaysia-compositor >~/malaysia.log 2>&1
   ```

The compositor picks [one GPU](displays.md#which-gpu). To pick another, pass it:
`cargo run -- /dev/dri/card0`, or `malaysia-session /dev/dri/card0` for the
whole session.

To use Malaysia as your login session, [install it](install-nixos.md).

## Work on BarrierKit or Fushi too

Malaysia, Fushi and [BarrierKit](libraries.md#barrierkit) are three repositories.
Clone them beside each other:

```sh
git clone https://github.com/ES-MRT/barrierkit
git clone https://github.com/ES-MRT/fushi
git clone -b the-culling-branch https://github.com/ES-MRT/malaysia
```

### Try a change of the kit

1. In `malaysia/.cargo/config.toml`, or Fushi's, which Git ignores, point Cargo at
   your copy:

   ```toml
   [patch."https://github.com/ES-MRT/barrierkit"]
   bk = { path = "../barrierkit/crates/bk" }
   ctdesign = { path = "../barrierkit/crates/ctdesign" }
   ctappearance = { path = "../barrierkit/crates/ctappearance" }
   limitless = { path = "../barrierkit/crates/limitless" }
   simple = { path = "../barrierkit/crates/simple" }
   ```

2. Build and run as usual.
3. Before you commit, remove the file and undo the change it made in
   `Cargo.lock`, which no longer names a commit of the kit.

### Publish it

1. In BarrierKit, run `nix develop -c ./dev.sh check` and push to `main`.
2. In Malaysia, put the new commit in the five `barrierkit` lines of
   `Cargo.toml` and build once, which updates `Cargo.lock`.
3. In Fushi, which follows `main`, run `cargo update -p bk --precise <commit>`.
4. If the kit's Skia changed, move the `barrierkit` input of `flake.nix` too; see
   [pins](patches.md#pins).

Keep both on the same commit, so that the desktop builds the kit once. If the
change removes or renames something Fushi or Malaysia calls, push their commits
right after the kit's.

### Run Fushi

- `cd fushi && nix develop ../barrierkit -c cargo run --release` runs it in the
  desktop you are in.
- To see your build in the installed system, set `programs.malaysia.fushi.package`;
  see the [options](install-nixos.md#options).
- `./dev.sh demo` starts the Fushi that is installed, found by its D-Bus service
  file.

## Run in the vm.sh box

On a Mac, use the Linux box of `vm.sh`: aarch64 Linux with Nix, a virtual KMS
display at `/dev/dri/card0` and a headless sway with VNC on
`vnc://127.0.0.1:5901`.

1. Start the box: `./vm.sh up`.
2. Run the compositor directly on vkms:
   `./vm.sh run nix develop -c cargo run -- /dev/dri/card0`, or nested in sway:
   `./vm.sh run nix develop -c cargo run`.
3. Capture the vkms screen: `./vm.sh shot /tmp/screen.png`.
4. Stop the box: `./vm.sh down`.

| Command | Does |
|---|---|
| `./vm.sh up` | Starts the podman machine, the virtual display and the container `malaysia-dev`. The first time it needs `barrierkit` cloned beside the repository, since it builds the kit's thumbnailer. |
| `./vm.sh sh` | Opens a shell inside. |
| `./vm.sh run <command>` | Runs one command inside, in the repository (`/work`). |
| `./vm.sh shot <file.png>` | Saves the picture of the virtual display. |
| `./vm.sh test <folder>` | Runs the NixOS machine check and saves its screenshots. |
| `./vm.sh down` | Stops the container and the machine. |

- **What it lacks:** a seat, udev and a real GPU. It draws with the CPU, so its
  speed says nothing about a real computer. What needs hardware is checked on
  Linux.
- It has 1 GB of shared memory; a box made before that keeps 64 MB until it is
  created again.
- `./vm.sh up` also installs the XDG user folders, `xdg-desktop-portal-gtk`, an
  icon theme that falls back from Adwaita to AdwaitaLegacy to hicolor, and Noto
  and DejaVu fonts.

## Check

1. Run the static checks and tests:

   ```sh
   nix develop -c cargo fmt --check
   nix develop -c cargo clippy --all-targets -- -D warnings
   nix develop -c cargo test
   ```

2. Run the NixOS machine check: `nix build .#checks.<system>.vm`. On a Mac, run
   `./vm.sh test /tmp/shots` to get its screenshots.
3. Run the session check: `nix build .#checks.<system>.session`.

GitHub repeats the first step on every push to `the-culling-branch` and on every
pull request; see [On GitHub](#on-github).

**The machine check** boots NixOS, logs a user in on a TTY and runs the
compositor on the virtual GPU. It types into a terminal, moves the cursor,
switches VT and back, uses a text editor's menu, full screen and Split View,
opens Expansion by request and by a three-finger swipe on a virtual touchpad,
adds a Desktop and goes to it. A second machine with a 1600x900 panel checks
that the compositor picks scale 5/3.

**The session check** boots NixOS with the module and GDM, which logs a user in
to Malaysia. It checks that:

- `malaysia-session` starts the compositor and the shell with
  `XDG_CURRENT_DESKTOP=malaysia:X-Malaysia`, and a second `malaysia-session`
  refuses to start;
- the Dock, Haibara, the notifications and the widgets wait for Greetings' mark
  and start once it exists;
- `graphical-session.target` is active with the compositor's `WAYLAND_DISPLAY`,
  and an X11 client connects to `DISPLAY`;
- the input, selection and security context globals are served on DRM;
- a crashed Dock is restarted;
- `loginctl lock-session` locks the screen and sets `LockedHint`, a wrong
  password leaves it locked and the right one unlocks it, and
  `loginctl unlock-session` unlocks it;
- the sleep inhibitor is held, and short idle times lock the screen and turn the
  display off and a key turns it back on;
- ending the session takes `WAYLAND_DISPLAY` out of the user manager.

### On GitHub

`.github/workflows/ci.yml` runs the same three commands in the same development
shell, on an x86_64 computer of GitHub. A new push stops the check of the one
before it. The two NixOS checks do not run there.

- **Time:** the first run builds Skia, which no binary cache has, and every
  dependency. Skia is kept as soon as it is built and the dependencies at the end,
  even when a check fails, so later runs build Malaysia and what changed.
- **Time zones:** two tests of the calendar need a time zone database in `TZDIR`.
  The workflow takes it from the nixpkgs of `flake.lock`. They fail on a computer
  with none in `/etc/zoneinfo` or `/usr/share/zoneinfo`.
- **Permissions:** it can only read the repository. Each action is pinned by its
  commit, with its version in the name of the step. To update one, change both.

### Simulate hardware

Settings shows an option only when the computer can do it. To see one without the
hardware, give a nested session a false answer. Nothing of this is in the
programs, so it cannot reach a user.

| To simulate | Do this |
|---|---|
| What a display can do | Edit its entry in `$XDG_RUNTIME_DIR/malaysia/displays.toml` while the session runs: `hdr`, `image-fits`, `game-content`, `color-range`, `color-depths`, `bits`, `range`, `television` and `fast-response`. Settings follows the file. The compositor writes it again when a display changes. |
| A battery | Put a folder with a file `type` that says `Battery` over `/sys/class/power_supply`, with `bwrap --dev-bind / / --bind <folder> /sys/class/power_supply`. |
| Power on and off | Serve `OnBattery` of `org.freedesktop.UPower` on a private bus named in `DBUS_SYSTEM_BUS_ADDRESS`. The compositor follows it only [directly on a display](#run-directly-on-a-display). |
| More graphics cards | Mount a folder of false cards over `/sys/class/drm`, in a mount namespace of its own. |

This shows how the options look and what they save. What a connector is told needs
a build whose `backend/signal.rs` answers for the kernel's properties; keep that
change out of the commit.

### Test the sound

`nix develop -c cargo test -p settings --bin malaysia-sound -- --ignored` checks Sound
Enhancements for real. It starts a PipeWire and a WirePlumber of its own with a
null output, plays tones into it and measures them at that output, with them
off, with Bass or Treble at 6 dB, with Boost at 150 % and off again. Its
WirePlumber has the audio hardware turned off, so it makes no sound and leaves
the session's audio alone.

### Test the tray

The menu bar's tray is tested with `malaysia-shell tray-item <case>`, never with
third-party apps. It registers on the session bus and prints each call it gets.

| Case | Shows |
|---|---|
| `symbolic` | A symbolic icon. |
| `colour` | A color SVG. |
| `pixmap` | A pixmap. |
| `no-menu` | Only `Activate`, `SecondaryActivate`, `ContextMenu` and `Scroll`. |
| `status` | `NewStatus` every 4 s. |
| `blink` | `NewIcon`, `NewTitle` and `NewToolTip` every 4 s. |
| `twin` | Category `Hardware`, Id `nm-applet`. |

All but `no-menu` serve a dbusmenu whose Quit ends the process. `--id`,
`--title` and `--category` override them.

## Requirements on a real machine

The [NixOS module](install-nixos.md#what-the-module-sets-up) sets all of this
up. On another system:

- A logind session or seatd. With logind no group is needed.
- The active VT: start from the TTY on the screen.
- polkit, for Ctrl+Alt+F1 to F12 under logind; without it the switch is refused
  and logged. The authentication agent needs polkit 127 or later, with
  `polkit-agent-helper.socket` enabled.
- Adwaita Sans (`adwaita-fonts`). Without it the compositor uses another sans
  font.
- A hardware GPU for `linux-dmabuf`; with a software GPU, clients draw on the
  CPU.
- `pactl` for the sound. Sound Enhancements need PipeWire, WirePlumber 0.5 or
  later and `pipewire`, `pw-cli` and `pw-metadata` on the `PATH`.
