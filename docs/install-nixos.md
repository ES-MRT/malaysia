# Install on NixOS

This adds Malaysia to a computer that already runs NixOS. Your apps, files and
other desktops stay, and you can go back at any time.

**For now this guide exists only for NixOS.** Malaysia has no packages for other
distributions yet.

## What you need

- NixOS on an x86_64 or aarch64 computer, with a graphics card that Linux
  drives. AMD and Intel share one path; the proprietary NVIDIA driver works but
  is in testing.
- An administrator's password and an internet connection.
- Free disk space and patience the first time: there are no ready-made packages,
  so your computer compiles Malaysia itself.

## 1. Turn on flakes

A flake is a file that says which projects your system is built from. A lock
file beside it keeps their exact versions. In `/etc/nixos/configuration.nix`,
add this line inside the braces:

```nix
nix.settings.experimental-features = [ "nix-command" "flakes" ];
```

Then apply it:

```sh
sudo nixos-rebuild switch
```

## 2. Add Malaysia

Create `/etc/nixos/flake.nix` with this content. It adds Malaysia to the
`configuration.nix` you already have:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    malaysia.url = "github:ES-MRT/malaysia/the-culling-branch";
  };

  outputs = { nixpkgs, malaysia, ... }: {
    nixosConfigurations.malaysia = nixpkgs.lib.nixosSystem {
      modules = [
        ./configuration.nix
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

- If your computer already has a login screen, such as SDDM or LightDM, leave
  out the `gdm` line.
- `nixos-unstable` is the version of NixOS Malaysia is built and tested with. If
  you use a stable one, such as 25.11, this moves your whole system to it: 25.11
  has polkit 126 and Malaysia needs 127. Leave `system.stateVersion` as it is.
- If `/etc/nixos` is a Git repository, run `git add flake.nix` there first: Nix
  only sees files Git knows.

## 3. Build it and restart

```sh
sudo nixos-rebuild boot --flake /etc/nixos#malaysia
```

`malaysia` after the `#` is the name given in the file, not your computer's
name. From now on write that whole part every time you rebuild. When it ends
without errors, restart the computer.

## 4. Log in

1. On the login screen, choose your user.
2. Choose the session **Malaysia**. In GDM it is in the gear button at the
   bottom right, once your user is chosen.
3. Type your password.

The first time, [Greetings](lock-and-login.md#greetings) asks for the language,
the look and a few more things. Then the desktop appears. [Daily
use](daily-use.md) is a good next page.

### A computer with no account

If your configuration declares no person, Greetings opens when the computer
starts and [creates the first account](lock-and-login.md#set-up-a-computer-that-has-no-account).
It works by itself, and leaves the lines that declare the account for you to
add. To leave it out:

```nix
programs.malaysia.firstAccount.enable = false;
```

With `users.mutableUsers = false`, NixOS lets nobody create an account outside
the configuration. Then this is off, and building the system with no person
declared shows a warning with the lines to add.

## Update

From the desktop, use [Software Update](software-update.md). From a terminal:

```sh
sudo nix flake update --flake /etc/nixos
```

```sh
sudo nixos-rebuild boot --flake /etc/nixos#malaysia
```

The first command moves NixOS and Malaysia to their newest versions; add
`malaysia` after `update` to move only Malaysia. Restart to use them.

## Go back

- **Another desktop:** choose it at the login screen. Installing Malaysia
  removes none.
- **The system as it was before:** restart and, in the boot menu, choose an
  older entry (a «generation»). To keep it as the default, run
  `sudo nixos-rebuild boot --rollback`, which goes back one generation.
- **Without Malaysia:** set `programs.malaysia.enable = false;` in `flake.nix`
  and build again as in step 3.

## If it does not start

If you are back at the login screen, or the screen stays black:

1. Press Ctrl+Alt+F3 and log in with your user and password. This is a text
   console.
2. Press Ctrl+Alt+F1 to return to the login screen, and try Malaysia once more.
   Staying logged in on the console keeps the log.
3. Go back to the console with Ctrl+Alt+F3 and read the log:

   ```sh
   less $XDG_RUNTIME_DIR/malaysia/session.log
   ```

   `session.log.old` beside it is the previous try. What fails once the desktop is
   running is there, and in `journalctl --user -b`, only with
   [Keep Logs](graphics.md#keep-malaysias-logs) on: run
   `malaysia-prefsd write logs keep true` and try again.

| What you see | What to do |
|---|---|
| Malaysia is not in the list of sessions | Restart, so the new system is the one running. |
| «another graphical session of this user is running» in the journal | Log out of the other desktop first. |
| The build stops with a message about polkit 127 | Your `nixpkgs` is too old: use `nixos-unstable`, as in step 2. |
| It starts on the wrong graphics card | From the text console, run `malaysia-session /dev/dri/card1`, with the number of the other card. |
| The computer does not start well | Choose an older generation in the boot menu. |

## Options

| Option | Does | Default |
|---|---|---|
| `programs.malaysia.enable` | Installs the session and what it needs. | `false` |
| `programs.malaysia.fushi.package` | The [Fushi](fushi.md) file manager to install, or `null` for none. | Fushi |
| `programs.malaysia.dictation.package` | The program that recognizes speech for [Dictation](settings/keyboard.md#dictation), about 300 MB with its libraries, or `null` for none. The speech model is not in it: Settings downloads it when Dictation is turned on. | Dictation |
| `programs.malaysia.iconTheme.package` | The [icon theme](https://github.com/ES-MRT/malaysia-icon-theme) to install, or `null` for none. | Malaysia |

Until a wallpaper is chosen in Settings, the desktop shows Collapse.
`environment.sessionVariables.MALAYSIA_WALLPAPER` names another picture or video.

### Turn on yourself

The module leaves these NixOS options alone. Add the ones you want to
`configuration.nix`:

| Option | For |
|---|---|
| `services.ferricast.openFirewall = true;` | [Receiving a screen](settings/screen-mirroring.md#receive-a-screen), and sending this one by Google Cast: lets phones, computers and TVs reach this computer through the firewall. |
| `services.ferricast.miracast.capabilities = true;` and `services.ferricast.miracast.wifiDirect = true;` | Miracast over Wi‑Fi Direct. The first lets ferricast change the network; the second lets the members of its group use the Wi‑Fi card's. |
| `services.flatpak.enable = true;` | Flatpak apps. The portals it needs are already on, but Flatpak itself has not been run on Malaysia. |

## What the module sets up

You do not need this to use Malaysia. The module is `nixosModules.default` in
`flake.nix`; why each fork and patch exists is in [Patches and
forks](patches.md).

- **The session:** the Malaysia entry of the login screen, the D-Bus services
  and user units, Malaysia's and GTK's [portals](portals.md), the graphics
  drivers and `foot`, a terminal.
- **X11 apps:** `xwayland-satellite`, built with
  `nix/xwayland-satellite-window-geometry.patch`.
- **Passwords:** polkit (127 or later, whose helper socket the authentication
  agent uses) and the `malaysia-lock` PAM service, the lock screen's password
  check. Fingerprints are off there by default (`fprintAuth`).
- **Small programs the desktop calls:** `pactl`, from the `pulseaudio` package,
  and `bwrap`, which runs file readers in a sandbox.
- **Brightness of a monitor:** the `i2c-dev` kernel module and a udev rule that
  opens the graphics card's I2C buses to the person at the computer
  ([Displays](displays.md#brightness-of-a-monitor)).
- **Look:** Adwaita Sans is the default sans font, and `NIXOS_OZONE_WL=1` makes
  Chromium and Electron apps run on Wayland.

### Fushi and the icons

Fushi is linked as `bin/fushi` in Malaysia's package so that the compositor lets
it [draw the desktop](fushi.md#the-desktop-layer). It opens folders unless its
option is `null`. The Malaysia icon theme (`nix build .#icon-theme`) comes with
the Adwaita one it inherits. Both are at the revisions `flake.nix` pins.

### Services behind Settings

Each is set with `mkDefault`, so your system can turn it off:

| Service | For |
|---|---|
| PipeWire, unless PulseAudio is on | Sound |
| CUPS, and Avahi, which opens the mDNS port | Printers |
| GeoClue | Location |
| GNOME Online Accounts and its keyring | Internet Accounts |
| GVfs, [with a fix for OneDrive](patches.md#onedrive-files-gvfs) | Servers and the accounts' files in Fushi |
| usbmuxd | [iPhone and iPad in Fushi](fushi.md#iphone-and-ipad) |
| GameMode | Game Mode |
| ratbagd, which starts only when it is asked | [Mice of other makers](settings/mouse.md#mice-of-other-makers) |
| [ferricast](https://github.com/SergioRibera/ferricast), its service without its app, started when it is needed and receiving nothing until you turn it on | [Screen Mirroring](settings/screen-mirroring.md) |
| UPower, and power-profiles-daemon unless TLP is on | Battery and power profiles |

AccountsService (users and their pictures) and the accessibility bus are always
on.

Malaysia does not turn NetworkManager on, but if your system does, it comes with
the plugins for OpenVPN, IKEv2, L2TP and OpenConnect [VPNs](network.md#connect-a-vpn).
They open no port.

### App menus in the menu bar

| Apps | What is installed |
|---|---|
| libadwaita | `system.replaceDependencies` swaps the system's libadwaita for [the fork](https://github.com/ES-MRT/libadwaita) (`nix build .#libadwaita`), which publishes an app's ☰ menu, without rebuilding the apps. |
| GTK 3 | `appmenu-gtk-module` (`nix build .#appmenu-gtk-module`), loaded through `GTK_MODULES`, with its settings schema on `XDG_DATA_DIRS`, so a window's `GtkMenuBar` reaches the menu bar. |
| Electron | `libdbusmenu-glib` on `LD_LIBRARY_PATH`, which Electron loads to publish its menu. |
| Qt 5 and 6 | Malaysia's platform theme (`nix build .#qt6-platformtheme`, `.#qt5-platformtheme`), loaded by `malaysia-session` with `QT_QPA_PLATFORMTHEME=malaysia`, and Breeze's icons. |

- `nix/appmenu-gtk-module-wayland-realize.patch` makes the GTK 3 module hand its
  menus to `gtk_shell1` after the window is realized, when GDK has the Wayland
  surface.
- The base of the Qt theme, Qt's generic Unix theme, publishes a Qt app's menus
  over D-Bus. QGnomePlatform's `gnome` theme publishes none.

[Architecture](architecture.md#the-login-session) says what the session starts.
