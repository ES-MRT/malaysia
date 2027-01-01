# Settings

The place to change how your computer looks, sounds and connects. Every control
works at once, with no button to save.

![Settings, General](images/settings-general.webp)

## Use it

### Open it and find something

1. Choose System Settings… in the system menu, at the left of the menu bar.
2. Click an item in the sidebar. You may need to scroll down.
3. Change what you want. It counts at once.

To find an option without knowing where it is, type in the search field and click
a result. It finds panes, rows and section titles.

- With nothing typed, the field shows Suggestions, the panes you visit most, and
  Recents, the last ten.
- Your account is at the top of the sidebar. A press on it opens
  [Your Account](settings/account.md).
- The ? at the end of a pane opens the part of this guide about it in your
  browser. The guide is in English.
- The View menu has Back, Forward, Search and one item for each pane, sorted by
  title, with a check on the one shown.

### The settings

Each page shows every view of its pane, says what every option does and ends with
where to go next.

**You and your connections**

| Settings | What you do there |
|---|---|
| [Your Account](settings/account.md) | Your details, family, internet accounts and devices. |
| [Wi‑Fi](network.md#join-a-wifi-network) | Join a network, or share yours. |
| [Bluetooth](network.md#pair-a-bluetooth-device) | Pair headphones, keyboards and phones. |
| [Network](network.md#change-a-connection) | Change a connection, and the firewall. |
| [VPN](network.md#connect-a-vpn) | Connect to a VPN. |
| [Energy or Battery](settings/energy-and-battery.md) | Energy mode, sleep, and the battery's charge, health and use. |

**The computer and how it looks**

| Settings | What you do there |
|---|---|
| [General](settings/general.md) | About, Software Update, Storage, Date & Time, Language & Region and Login Items. |
| [Accessibility](accessibility.md) | Zoom, keys, pointer, colors, contrast and motion. |
| [Appearance](settings/appearance.md) | Light and dark, glass, colors, icons and windows. |
| [Menu Bar](menu-bar.md#choose-what-the-bar-shows) | The clock, Recent Items and which status items show. |
| [Desktop & Dock](settings/desktop-and-dock.md) | The Dock, Stage Manager, widgets, tiling, the frame and Expansion. |
| [Wallpaper](wallpaper.md) | Pictures, videos, Fluid Ink, the Solar System and effects. |
| [Assistant](settings/assistant.md) | What AI apps may do. |
| [Haibara](haibara.md#choose-what-it-finds) | What search shows and which folders it leaves out. |
| [Graphics](graphics.md) | The card's use, power and driver, the shader cache and the logs. |
| [Displays](displays.md) | Resolution, arrangement, color and Night Shift. |
| [Screen Mirroring](settings/screen-mirroring.md) | Send this screen to a TV, or show a phone's here. |
| [Game Mode](settings/game-mode.md) | What happens while a game fills the screen. |

**What calls you**

| Settings | What you do there |
|---|---|
| [Notifications](notifications.md#choose-what-each-app-may-do) | How each app may call you. |
| [Sound](settings/sound.md) | Volume, devices, alerts and the equalizer. |
| [Focus](settings/focus.md) | Silence apps by hand or by schedule. |
| [Screen Time](settings/screen-time.md) | How long you use each app, and limits. |

**Security and people**

| Settings | What you do there |
|---|---|
| [Lock Screen](lock-and-login.md#lock-the-computer) | When it locks and what it shows. |
| [Privacy & Security](settings/privacy-and-security.md) | Location, camera, recording and other permissions. |
| [Password or Touch ID & Password](settings/password.md) | Your password and fingerprints. |
| [Users & Groups](settings/users-and-groups.md) | Accounts and their pictures. |

**What you plug in**

| Settings | What you do there |
|---|---|
| [Keyboard](settings/keyboard.md) | Repeat, modifiers, shortcuts, languages and dictation. |
| [Mouse](settings/mouse.md) | Each mouse's buttons, wheel and test, and buttons per app. |
| [Trackpad](settings/keyboard-and-pointers.md#trackpad) | Tracking, clicks, scrolling and gestures. It shows while one is connected. |
| [Game Controllers](settings/game-controllers.md) | Each controller's buttons, sticks, lights and test, and profiles per app. |
| [Printers & Scanners](settings/printers-and-scanners.md) | Printers, ink and what is printing. |

### Open a pane from the terminal

```sh
malaysia-settings x-malaysia-settings:wallpaper
```

It opens Settings at that pane, or moves the open window to it. The names are
`wifi`, `bluetooth`, `network`, `vpn`, `energy`, `general`, `software-update`,
`accessibility`, `appearance`, `menubar`, `desktop-dock`, `wallpaper`, `graphics`,
`displays`, `screen-mirroring`, `assistant`, `haibara`, `notifications`, `sound`,
`focus`, `screen-time`, `lock-screen`, `privacy`, `password`, `users`, `account`,
`internet-accounts`, `game-mode`, `keyboard`, `mouse`, `trackpad`,
`game-controllers` and `printers`. A page inside a pane has the name of the pane
first, such as `general-about`, `privacy-camera` or `accessibility-zoom`.

## How it is built

This is what happens when you turn on Automatically hide and show the Dock:

```mermaid
sequenceDiagram
  participant S as Settings
  participant P as malaysia-prefsd
  participant F as dock.domain
  participant C as Compositor
  participant D as Dock
  participant G as GTK and Qt apps
  S->>P: Write("dock", "autohide", "true")
  P->>F: lock, temporary file, rename
  F-->>P: inotify, the file changed
  P-->>C: Changed("dock", ["autohide"])
  P-->>D: Changed("dock", ["autohide"])
  Note over C,D: each reads dock.domain again
  P-->>G: SettingChanged, for keys other toolkits know
```

### Why it takes this road

Settings is an app like any other, built with
[BarrierKit](https://github.com/ES-MRT/barrierkit) (`crates/settings/src`, one
file for each pane). It writes one key and tells nobody. Whoever depends on that
key hears it from `malaysia-prefsd`. So a change from the menu bar, a script, an
AI app or a text editor does the same, and an open pane follows it. The service
and every key are in
[Configuration files](configuration.md#preferences-service).

The compositor reads again only what the changed domain touches: keys, pointer,
displays, Dock or colors (`crates/compositor/src/config/mod.rs`). GTK, Qt and
browsers do not know our files, so they get the
[Settings portal](portals.md#the-settings-portal).

### Services behind the panes

Settings keeps no copy of what the system already knows. Each pane starts its
service the first time it shows, and follows its signals.

| Pane | Works over |
|---|---|
| Your Account | AccountsService; UPower for an iPhone or iPad. The card is `~/.local/share/malaysia/me.vcf`, a vCard 4.0 file of mode 0600. Settings keeps the properties it does not know, and the words another app wrote for the gender until you choose a different one. |
| Wi‑Fi, Bluetooth, Network, VPN | NetworkManager, BlueZ and firewalld; see [Network](network.md#how-it-is-built). |
| Energy or Battery | UPower, for the level, its history and the charge limit, power-profiles-daemon and logind; the time the screen was on is in `screen-on.toml` of the data folder; UDisks2 for the disks (`ata-pm-standby`) and NetworkManager to wake over Ethernet (`802-3-ethernet.wake-on-lan` in every wired profile). |
| Game Mode | power-profiles-daemon and [GameMode](https://github.com/FeralInteractive/gamemode); the user must be in the `gamemode` group. |
| General | systemd's hostnamed, timedated and localed. The drawing of the computer follows its chassis type in DMI. Clean Up… runs `nix-env --delete-generations`, `switch-to-configuration boot` and `nix-collect-garbage` through `pkexec`, which checks again there that no version in use is deleted. [Software Update](software-update.md#how-it-is-built) uses Nix, systemd, Flatpak and snapd. |
| Displays | The compositor, and logind or [DDC/CI](displays.md#brightness-of-a-monitor) for Brightness. |
| Sound | PipeWire or PulseAudio, through `pactl`, `paplay` and `parec`. Alert sounds come from the freedesktop sound themes. |
| Privacy & Security | The desktop portal's permissions, and GeoClue, whose agent is `malaysia-prefsd`. |
| Password | The system's `passwd`, and fprintd. |
| Users & Groups | AccountsService, and `groupadd`, `gpasswd` and `groupdel` through `pkexec`. The time limits are in `/var/lib/malaysia/time-limits`, which only an administrator writes; the compositor counts the minutes with the screen on and unlocked, in `time-used.toml` of that user's data folder. |
| Internet Accounts | GNOME Online Accounts, and GVfs for the files. An iCloud account is two of them, one of mail and one of CalDAV and CardDAV, shown as one. `curl` counts the mail, people and calendars and reads the space of OneDrive, with the password or the token in its standard input; `gio` reads the space of Nextcloud and WebDAV, and Gmail tells that of Google. |
| Printers & Scanners | CUPS. |

Outside NixOS, add `org.malaysia.Preferences` to the agent whitelist in
`geoclue.conf`. For Microsoft 365, Settings uses the app id of GNOME Online
Accounts and takes the answer on `org.gnome.OnlineAccounts.OAuth2`, the name
GNOME's own handler has. For Google, `malaysia-settings google-account` opens the
window of `libgoa-backend`, which has GNOME's own app id; without that library,
Google is not offered.

### What Internet Accounts can offer

Each thing is looked for when the page opens, and shows only if it is there:

| What | How it is known |
|---|---|
| A service to add | GNOME Online Accounts answers `IsSupportedProvider`. Google also needs `libgoa-backend` to load. |
| Mail, contacts, calendars, files | The account has that interface, or its `…Disabled` property. |
| Unread mail, people, calendars | The server answers IMAP, CalDAV, CardDAV or Microsoft Graph. If one does not, the page says that the service did not answer. |
| Space in use | `gio` or Microsoft Graph gives a size. For Google, Gmail announces the IMAP extension [QUOTA](https://www.rfc-editor.org/rfc/rfc9208); iCloud's server does not. |
| Open in Fushi, Transfer Your Data | Fushi is installed. |

Not offered, because there is no official way: iCloud Drive, Photos and Notes,
which Apple has only on its website and its own systems; and the files of Google
Drive, which GNOME Online Accounts no longer asks permission for. Google and
Microsoft know the app by an OAuth identifier, and Malaysia has registered none.
For Google, GNOME's library uses its own. For Microsoft, whose sign-in Malaysia
does without that library, `crates/services/src/microsoft.rs` uses the one of
GNOME Online Accounts, which keeps the account and renews it.

### Try Internet Accounts without an account

This serves a simulated GNOME Online Accounts with an account of each service, on
a private bus. The same program answers as `curl` and `gio`, and `goa_backend`
stands for GNOME's window of Google. They are examples: no package has them.

```sh
cargo build -p settings && cargo build -p services --example online_accounts --example goa_backend
mkdir -p /tmp/lab && cp target/debug/examples/online_accounts /tmp/lab/curl
cp target/debug/examples/online_accounts /tmp/lab/gio
cp target/debug/examples/libgoa_backend.so /tmp/lab/libgoa-backend-1.0.so.2
PATH=/tmp/lab:$PATH LD_LIBRARY_PATH=/tmp/lab:$LD_LIBRARY_PATH dbus-run-session -- sh -c \
  'target/debug/examples/online_accounts --filled & sleep 1; target/debug/malaysia-settings x-malaysia-settings:internet-accounts'
```

Without `--filled` there are no accounts yet. The password is `lab-password`; any
other is refused. `LAB_STATE` chooses what goes wrong: `expired`, the sign-in ran
out; `offline`, no server answers; `full`, there is no space left.

### How the enhancements reach your ears

```mermaid
flowchart LR
  app["Apps"] --> chain["PipeWire filter-chain<br/>equalizer"] --> plugin["libmalaysia_effects.so<br/>Clarity, Ambience,<br/>Night Mode, Boost, limiter"] --> out["Selected output"]
  ui["Settings, menu bar,<br/>Control Center"] --> domain["sound.domain"] --> sound["malaysia-sound"]
  sound -->|"starts it, pw-cli"| chain
```

- **`malaysia-sound`** is a user unit that starts with the session. While the
  enhancements are on it runs PipeWire's own `filter-chain` in a process of its
  own, in front of the selected output, and starts it again when it ends. While
  they are off it runs nothing.
- **No new device.** The chain is a WirePlumber smart filter, so apps keep
  playing to the real output and nothing changes in their lists.
- **The plugin** is LADSPA, a small kind of library that PipeWire loads. It sits
  beside `malaysia-sound` or in `../lib`, works on both channels together, adds
  no delay and allocates nothing while it plays.
- **The limiter** keeps what Boost or an effect raised under −1 dBFS, just below
  the loudest a file can hold, so it does not crack. With every control at rest
  the sound leaves as it came.
- **Surround Sound** plays each speaker twice, once to each ear, through
  PipeWire's `convolver`. It uses MIT's KEMAR measurements, the four files of
  `data/surround`. Its row shows only where they are installed.

A sound that was already louder than −1 dBFS keeps its level, up to 0 dBFS, and
so does what the equalizer raised.

### Pictures of people

The characters are Google's Noto Emoji in 3D, with their eyes and mouth drawn
again for each pose. They are 324 WebP files under the OFL, in
`malaysia/characters` of a data folder, and Settings draws only the background
(`crates/people/src/characters.rs`). Malaysia's own suggestions are in
`share/pixmaps/faces`, where GNOME's Settings looks too. The list of kinds on
the left scrolls when a large text size makes it taller than its column, so
the preview and its zoom slider stay in place.

The result is saved as the account's icon through AccountsService, 512 pixels
wide, so GNOME, Plasma and the login screens show the same one. Yours is also
copied to `~/.face`, for programs that read only that. An older `~/.face` or
`~/.face.icon` is kept as `.bak`, since SDDM would show the second first.

### Connecting AI apps

The switch is `agent-control` in `privacy.domain`, and Ask Before Changing
Anything is kept inverted, as `agent-changes-without-asking`. Claude Code, Gemini
CLI and Codex are connected with their own `mcp add`. For opencode, Settings
edits `mcp.servers.malaysia` in its `opencode.json(c)` and saves the first state
as `opencode.malaysia-backup`. An app shows as connected when its own file names
`malaysia-mcp`.

### Look

- **Sidebar tiles** have one color for each pane and are drawn as macOS 27 draws
  them: lighter at the top, light on the top and bottom rows and a soft shadow.
  Their symbols are centred to the pixel. Most are blue; Energy is green,
  Appearance black, Wallpaper cyan, Notifications red, Sound pink, Assistant
  indigo and Menu Bar grey.
- **Glyphs** follow System Settings: a bell with a badge, an hourglass, a raised
  hand, a network globe, that globe on a line for VPN, a lock over four dots, and
  a half-filled circle for Appearance. Language & Region keeps the plain globe.
- **Title bar:** at rest it has the pane's color. Once the form scrolls under
  it, or the window is inactive, it is an even blurred band with a sharp end; the
  pointer over the bar of an active window fades the same band in. The
  rows that pass the search field end in a straight line at its foot.
- **Help button:** 24 points, 10 under the last card and level with its right edge.
  `crates/settings/src/help.rs` pairs each pane with a page of this guide.
- **Wallpaper's tiles** are five to a row at 108:70 with 10 points between them.

## See also

- [Daily use](daily-use.md)
- [Configuration files](configuration.md): the same settings, by hand
- On a Mac: [Customize your Mac with System Settings](https://support.apple.com/guide/mac-help/mh15217/mac)

## Limits

There is no screen saver, and a Screen Time limit does not close an app. The rest
is in the [roadmap](../ROADMAP.md#settings).
