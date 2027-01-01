# Software Update

Tells you when there is a newer NixOS or Malaysia, shows what it changes and
installs it. Your work goes on meanwhile, and the new system starts with the
next restart.

![Settings, Software Update](images/settings-software-update.webp)

## Use it

### Update the computer

1. Open Settings › General › Software Update. It looks for updates by itself.
2. Press Update Now. The update is prepared first, which can take a while; you
   can go on working, or press Cancel.
3. Type your password when it asks. Only this step needs an administrator.
4. Press Restart… when you want to use it. A notification says that the update
   finished once you log in again.

Press Download instead to prepare it and decide later. Once it is prepared, the
ⓘ button lists what changes: the kernel, the drivers, the system services, the
base library, Malaysia and every other package, with their versions and the disk
space each one adds or frees. Show List… opens the other packages as a table;
click one to see its two versions. A link opens the news of your system in the
browser, and Update Now is there too.

![Settings, what an update changes](images/settings-software-update-details.webp)

![Settings, the other packages of an update](images/settings-software-update-packages.webp)

While an update waits, Settings shows Update available under your name in the
sidebar. A press opens this page.

| The page says | What to do |
|---|---|
| Could not check for updates | Check your connection and press Try Again. It also says when it last checked. |
| Not enough disk space | Your system did not change. Show Storage… opens what fills the disk; then press Try Again. |
| Restart to finish the update | It is installed. Press Restart…. |
| Your computer is up to date. | Nothing. Check for Updates asks again. |

Two more rows only inform: Installed says which system you have and since when,
while an update waits, and NixOS Channel says which branch of NixOS the computer
follows. The branch is chosen in the configuration of NixOS.

### Update tonight

On NixOS with a flake, once the update is downloaded, press Schedule… beside
Update Tonight and type your password.

Between 2 and 4 AM the computer installs it and restarts, if it is plugged in and
the screen is locked. It wakes from sleep for that. Open apps close, so save your
work first. If another program asks not to restart, the update is installed and
waits for you to restart. A night when the computer is in use or not plugged in
leaves it for the next one. Turning the computer off before then cancels it, and
so does Cancel.

It is tried once. If it fails, the computer does not restart and this page says
why until you restart; press Update Now or Schedule… to try again. If the page
asks for a restart as well, the system is installed and only its `flake.lock`
could not be copied: it waits in `~/.cache/malaysia/software-update/`, with the
name of the system.

It installs over the system you had when you scheduled it, and over no other. If
you rebuild it or go back before the night, the row says that it will not be
installed; press Cancel to schedule another one.

### Update apps

Apps from Flatpak and from Snap have a row of their own under Also Available
when they have updates, if you have Flatpak or Snap. Update Now updates them all,
and the ⓘ button lists them.

![Settings, the apps with an update](images/settings-software-update-apps.webp)

- Flatpak updates your own apps and those of the whole computer.
- Snap leaves alone an app that is open and one you put on hold. The list says
  which. Close the app and press Update Now again.

### Go back to a previous version

1. Press Go Back to a Previous Version….
2. Choose one by its date and press Go Back….
3. Confirm it, type your password and restart.

![Settings, the previous versions](images/settings-software-update-previous.webp)

Your files and settings stay as they are. The same versions are in the boot
menu, for a computer that no longer starts well.

### Automatic updates

Automatic Updates says On, Only checks or Off. Its ⓘ button has these:

![Settings, Automatic Updates](images/settings-software-update-automatic.webp)

| Option | What it does |
|---|---|
| Check for updates when this page opens | Asks at most once an hour. On at first. Turned off, it asks only with Check for Updates. |
| Download new updates when available | Prepares an update as soon as this page finds it. It does not install it. It does nothing while the option above is off. Off at first, and only on NixOS with a flake. |
| Install NixOS updates | Says whether NixOS updates itself. If not, How to Turn It On… gives you the line to add to the configuration of NixOS, with a button to copy it: Malaysia does not edit that file. The button shows with channels, or with a flake that belongs to root. |
| Update Flatpak apps | Shown if you have Flatpak. Updates them once a day, except on a metered network. It starts turned off. |
| Update Snap apps | Shown if you have Snap, which updates its apps by itself. Turning it off puts them all on hold, with your password. |

How to Turn It On… opens this:

![Settings, How to Turn It On](images/settings-software-update-automatic-how.webp)

### Which systems it updates

| Yours | What the page does |
|---|---|
| NixOS with a flake in `/etc/nixos`, as in [Install on NixOS](install-nixos.md) | Everything above. |
| NixOS with a flake in another folder | The same, once the folder is in the [`flake` key](configuration.md#software-update). |
| NixOS with channels | Checks, installs and goes back. There is no Download and no list before installing; the list shows after it. |
| Debian, Fedora, Arch or one based on them | Checks, lists the packages and installs them. See [Other distributions](#other-distributions). |
| Any other, and one whose system is a read-only image, such as Silverblue or SteamOS | Shows its version and the apps. The system is updated with its own tool. |

If a flake has several computers, the page takes the one with this computer's
name. If none has it, write yours in the same key, as `/etc/nixos#malaysia`.

### Other distributions

NixOS comes first; on these the page uses the package manager they already have.
Malaysia itself has no package for them yet.

| Yours | How it installs | Before you start |
|---|---|---|
| Fedora and based on it | Downloads now and installs while restarting, before the desktop opens | Nothing |
| Debian, Ubuntu and based on them | With the desktop open. It never removes a package, and keeps the settings files you changed | Nothing |
| Arch and based on it | Everything at once, with the desktop open | Install `pacman-contrib`, which looks for updates, and read the [Arch news](https://archlinux.org/news/), linked in the ⓘ list. Packages from the AUR are not updated |

There is no Download, no going back and no automatic installation here: use the
distribution's own tools for that.

## How it is built

`crates/services/src/software_update.rs` does the work on one thread, and
`crates/settings/src/software_update.rs` draws it. Each family of distributions
has its own file beside the ones of Nix, in
`crates/services/src/software_update/`: `debian.rs`, `fedora.rs` and `arch.rs`.

### What it reads

- The name, version and logo come from `os-release`. The logo is its `LOGO`,
  looked up in the icon theme. Debian writes none, so `emblem-` and its `ID` are
  tried, which `desktop-base` installs. Without an icon the page draws Tux.
- A restart is needed when `/nix/var/nix/profiles/system` is not the system
  running, or when the kernel, the initrd or the modules of
  `/run/booted-system` and `/run/current-system` differ.
- Previous versions are the `system-N-link` of `/nix/var/nix/profiles`.

### How it checks

It reads the inputs of `flake.lock` that follow a branch of GitHub and asks
`api.github.com` for the newest commit of each branch, as Nix does. If the page
prepared the installed system, the lock is the one it was built with; if not, the
one in the folder of the configuration. With channels it asks for the branch of
the channel. The request carries nothing about you or the computer beyond the
name of the branch. Other kinds of input are named as not checked.

The answer is kept in `~/.cache/malaysia/software-update/state.json`, valid
until the system profile changes. `update_waiting` reads only that file, so
Settings can show a badge with no network.

### How it prepares

Everything here runs as you, with no administrator:

1. `nix flake update --output-lock-file` writes the new lock in the cache folder.
   The one of the configuration is not touched.
2. `nix build` builds the system with that lock. Its link in the cache folder
   keeps the garbage collector away from it.
3. The lock is renamed after the system it built. Until then it belongs to no
   system, so a download that fails, is cancelled or ends with the session
   changes nothing: the page goes on offering the update.
4. `nix store diff-closures` compares it with the installed one.

A configuration whose Git repository belongs to someone else, such as root, is
read as `path:`, because Nix refuses the repository to other users.

### How it installs

systemd runs the installation as `malaysia-software-update.service`, a unit that
lasts only for that, so closing Settings does not stop it. Its polkit action is
`org.freedesktop.systemd1.manage-units`. It runs fixed commands:

- Flakes: `nixos-rebuild boot --store-path` with the system already built, so
  what is installed is what was shown. Only when that worked, the same unit
  copies the new lock to the folder of the configuration, so closing Settings
  meanwhile cannot leave a lock that is ahead of the system. A lock file that
  you can write is written as you and with your groups, not as root. Until the
  unit ends, the links `installing` and `installing-lock` of the cache folder
  keep the garbage collector away from the system and its lock.
- Channels: `nixos-rebuild boot --upgrade`.
- Going back: `nix-env --switch-generation` and that system's
  `switch-to-configuration boot`.

All three change the system profile first and the boot menu last. If one fails
half way, or the computer is turned off in the middle, `or-go-back.sh` puts the
profile back on the generation it found and writes its boot menu again, so the
page does not ask for a restart that would change nothing and the update can be
tried again. A power cut in the middle is not covered.

It is always `boot`, never `switch`: `switch` would restart services under your
open apps, and a new kernel needs a restart anyway. What it prints is in
`/run/malaysia-software-update.log`; the unit runs with `LC_ALL=C.UTF-8`, so a
full disk or a missing network is recognized in any language of the system, and
of any other failure Settings shows the last six lines.

Update Tonight gives systemd the same commands in
`malaysia-software-update-tonight.service`, started by a timer of that name every
half hour from 2 to 4. `ConditionACPower` and `wait-for-night.sh`, which reads
the locked state of each session from logind, decide whether to go on. The unit
carries the system that was installed when it was scheduled, in
`MALAYSIA_INSTALLED_SYSTEM`. If `/nix/var/nix/profiles/system` is another one,
the script stops the timer and nothing runs; the page compares both too.

The unit stops its timer before it installs, as
[systemd advises](https://www.freedesktop.org/software/systemd/man/latest/systemd.offline-updates.html),
so that a failure cannot repeat itself night after night. It then installs and
asks for a restart that respects inhibitors. A unit that failed stays loaded, and
that is what the page reads, with the last lines of its log, until the next
install or the next restart. Both units live in `/run`, so they end with the
computer.

It then writes `restart.json` in the cache folder with the boot in which it was
installed. At the next login `malaysia-shell notifications` reads it, checks that
the computer runs that system and posts the notification.

### Debian, Fedora and Arch

`packages.rs` reads `ID` and `ID_LIKE` of `os-release` to choose the family, and
leaves alone a `/usr` mounted read-only. Checking runs as you:

| Family | Checks with | Installs with |
|---|---|---|
| Debian | `apt-get update` into a folder of lists of its own, then `apt-get -s --with-new-pkgs upgrade` | `apt-get update` and `apt-get -y --with-new-pkgs upgrade` |
| Fedora | `dnf5 repoquery --upgrades`, compared with `rpm -qa` | `dnf5 upgrade --offline` and `dnf5 offline reboot`, told not to restart by itself |
| Arch | `checkupdates` | `pacman -Syu --noconfirm`, always whole: Arch does not support a partial one |

- The installation runs in the same unit as on NixOS.
- Each file names its own packages of the kernel, the drivers, systemd and glibc,
  so the list groups them the same way everywhere.
- What was found is valid until the database of packages changes.
- A restart is needed with `/system-update` (Fedora), `/run/reboot-required`
  (Debian), when the modules of the running kernel are gone and those of another
  kernel are there (Arch), or when the update brought one of the packages above.
  Where no kernel is installed, as in WSL or a container, that asks for nothing.

### Flatpak and Snap

- Flatpak: `flatpak remote-ls --updates` and `flatpak update --noninteractive`.
  `malaysia-prefsd` runs the second one for the daily update, and keeps when in
  `~/.cache/malaysia/software-update/flatpaks-updated`. After an update that
  fails it waits twice as long before the next try, up to a day.
- Snap: snapd's own [REST interface](https://snapcraft.io/docs/snapd-rest-api) on
  `/run/snapd.socket`. `find?select=refresh` lists the updates, a `refresh`
  without names starts them, which respects holds, and `changes` follows them.
  snapd asks for the password through its polkit action
  `io.snapcraft.snapd.manage`. Its switch is a `hold` of `auto-refresh` for ever,
  or an `unhold`.

`malaysia-session` adds `/var/lib/snapd/desktop` to `XDG_DATA_DIRS` when snapd
has apps there and the login did not, so their names and icons show. The first
Snap app ever installed shows after logging in again.

## Limits

- Nothing here has run against a real update yet: NixOS, Flatpak and Snap were
  tested with recorded answers and stand-in commands. On Debian, Fedora and Arch
  only the reading of what their tools print was tested.
- Update Tonight needs a flake: with channels, or on another distribution, what
  would be installed is not known beforehand. Its units ran on a real systemd in
  a container, with stand-ins for the locked session, the boot menu and the
  restart; not on a real NixOS yet.
- A `-small` channel is taken for the full one of the same version.
- Sizes are what the disk gains or loses. Nix does not say how much an update
  downloads before preparing it.
- After going back, a newer Malaysia may not be offered again until its branch
  changes. `sudo nixos-rebuild boot` installs it.
