# Software Update

Tells you when there is a newer NixOS or Malaysia, shows what it changes and
installs it. Your work goes on meanwhile, and the new system starts with the
next restart.

## Use it

### Update the computer

1. Open Settings › General › Software Update. It looks for updates by itself.
2. Press Update Now. The update is prepared first, which can take a while; you
   can go on working, or press Cancel.
3. Type your password when it asks. Only this step needs an administrator.
4. Press Restart… when you want to use it.

Press Download instead to prepare it and decide later. Once it is prepared, the
ⓘ button lists what changes: the kernel, the graphics driver, the system
services, the base library, Malaysia and every other package, with their
versions and the disk space each one adds or frees.

### Update apps

Apps from Flatpak and from Snap have a row of their own under Also Available
when they have updates, if you have Flatpak or Snap. The ⓘ button lists them.

- Flatpak updates your own apps and those of the whole computer.
- Snap leaves alone an app that is open and one you put on hold. The list says
  which. Close the app and press Update Now again.

### Go back to a previous version

1. Press Go Back to a Previous Version….
2. Choose one by its date and press Go Back….
3. Confirm it, type your password and restart.

Your files and settings stay as they are. The same versions are in the boot
menu, for a computer that no longer starts well.

### Automatic updates

The ⓘ button beside Automatic Updates has these:

| Option | What it does |
|---|---|
| Check for updates when this page opens | Asks at most once an hour. Turned off, it asks only with Check for Updates. |
| Download new updates when available | Prepares an update as soon as this page finds it. It does not install it. |
| Install system updates | Says whether NixOS updates itself. If not, it gives you the line to add to the configuration of NixOS: Malaysia does not edit that file. |
| Install Snap updates | Shown if you have Snap. Snap updates its apps by itself, and this says so, or that you put it on hold. |

Flatpak has nothing that updates its apps by itself, so there is no option for
it.

### Which systems it updates

| Yours | What the page does |
|---|---|
| NixOS with a flake in `/etc/nixos`, as in [Install on NixOS](install-nixos.md) | Everything above. |
| NixOS with a flake in another folder | The same, once the folder is in the [`flake` key](configuration.md#software-update). |
| NixOS with channels | Checks, installs and goes back. There is no Download and no list before installing; the list shows after it. |
| Another distribution | Shows its version and the apps. The system is updated with the distribution's own tool. |

If a flake has several computers, the page takes the one with this computer's
name. If none has it, write yours in the same key, as `/etc/nixos#malaysia`.

## How it is built

`crates/services/src/software_update.rs` does the work on one thread, and
`crates/settings/src/software_update.rs` draws it.

### What it reads

- The name, version and logo come from `os-release`. The logo is its `LOGO`,
  looked up in the icon theme; without one the page draws gears.
- A restart is needed when `/nix/var/nix/profiles/system` is not the system
  running, or when the kernel, the initrd or the modules of
  `/run/booted-system` and `/run/current-system` differ.
- Previous versions are the `system-N-link` of `/nix/var/nix/profiles`.

### How it checks

It reads the inputs of `flake.lock` that follow a branch of GitHub and asks
`api.github.com` for the newest commit of each branch, as Nix does. With
channels it asks for the branch of the channel. The request carries nothing
about you or the computer beyond the name of the branch. Other kinds of input
are named as not checked.

The answer is kept in `~/.cache/malaysia/software-update/state.json`, valid
until the system profile changes. `update_waiting` reads only that file, so
Settings can show a badge with no network.

### How it prepares

Everything here runs as you, with no administrator:

1. `nix flake update --output-lock-file` writes the new lock in the cache folder.
   The one of the configuration is not touched.
2. `nix build` builds the system with that lock. Its link in the cache folder
   keeps the garbage collector away from it.
3. `nix store diff-closures` compares it with the installed one.

A configuration whose Git repository belongs to someone else, such as root, is
read as `path:`, because Nix refuses the repository to other users.

### How it installs

systemd runs the installation as `malaysia-software-update.service`, a unit that
lasts only for that, so closing Settings does not stop it. Its polkit action is
`org.freedesktop.systemd1.manage-units`. It runs fixed commands:

- Flakes: `nixos-rebuild boot --store-path` with the system already built, so
  what is installed is what was shown. Then the new lock goes to the folder of
  the configuration.
- Channels: `nixos-rebuild boot --upgrade`.
- Going back: `nix-env --switch-generation` and that system's
  `switch-to-configuration boot`.

It is always `boot`, never `switch`: `switch` would restart services under your
open apps, and a new kernel needs a restart anyway. What it prints is in
`/run/malaysia-software-update.log`.

### Flatpak and Snap

- Flatpak: `flatpak remote-ls --updates` and `flatpak update --noninteractive`.
- Snap: snapd's own [REST interface](https://snapcraft.io/docs/snapd-rest-api) on
  `/run/snapd.socket`. `find?select=refresh` lists the updates, a `refresh`
  without names starts them, which respects holds, and `changes` follows them.
  snapd asks for the password through its polkit action
  `io.snapcraft.snapd.manage`.

`malaysia-session` adds `/var/lib/snapd/desktop` to `XDG_DATA_DIRS` when snapd
has apps there and the login did not, so their names and icons show. The first
Snap app ever installed shows after logging in again.

## Limits

- Nothing here has run against a real update yet: NixOS, Flatpak and Snap were
  tested with recorded answers and stand-in commands.
- There is no option to update at night: a timer is lost when the computer turns
  off, does not wake it, and restarting would close your work.
- A `-small` channel is taken for the full one of the same version.
- Sizes are what the disk gains or loses. Nix does not say how much an update
  downloads before preparing it.
- After going back, a newer Malaysia is not offered again until its branch
  changes. `sudo nixos-rebuild boot` installs it.
