# Settings

The place to change how your computer looks, sounds and connects. Every control
works at once, with no button to save.

![Settings, Appearance](images/settings-appearance.webp)

## Use it

### Open it and find something

1. Choose System Settings… in the system menu, at the left of the menu bar.
2. Type in the search field. It finds panes, rows and section titles.
3. Click a result to go to it.

- With nothing typed, the field shows Suggestions, the panes you visit most, and
  Recents, the last ten.
- Your account is at the top of the sidebar. A press on it opens
  [Your Account](#your-account).
- The ? at the end of a pane opens the part of this guide about it in your
  browser. The guide is in English.
- The View menu has Back, Forward, Search and one item for each pane, sorted by
  title, with a check on the one shown.

### The panes

| Pane | What you do there | More |
|---|---|---|
| Your Account | Your details, sign-in, shell, internet accounts and devices. | [below](#your-account) |
| Wi‑Fi, Bluetooth, Network, VPN | Join networks, pair devices, set up connections, VPNs and the firewall. | [Network](network.md) |
| Energy or Battery | Energy mode, sleep, and the battery's charge, health and use. | [below](#energy-and-battery) |
| General | About, Software Update, Storage, Date & Time, Language & Region, Login Items. | [below](#general) |
| Accessibility | Zoom, keys, pointer, colors, contrast and motion. | [Accessibility](accessibility.md) |
| Appearance | Light and dark, glass, colors, icons and windows. | [below](#appearance) |
| Menu Bar | The clock, Recent Items and which status items show. | [Menu bar](menu-bar.md) |
| Desktop & Dock | The Dock, widgets, tiling and Mission Control. | [below](#desktop--dock) |
| Wallpaper | Pictures, videos, Fluid Ink, the Solar System and shaders. | [Wallpaper](wallpaper.md) |
| Assistant | What AI apps may do. | [below](#assistant) |
| Haibara | What search shows and which folders it leaves out. | [Haibara](haibara.md) |
| Graphics | The card's use, its driver and libraries, and its logs. | [Graphics](graphics.md) |
| Displays | Resolution, arrangement and Night Shift. | [Displays](displays.md) |
| Game Mode | What happens while a game fills the screen. | [below](#game-mode) |
| Notifications | How each app may call you. | [Notifications](notifications.md) |
| Sound | Volume, devices, alerts and the equalizer. | [below](#sound) |
| Focus | Silence apps by hand or by schedule. | [below](#focus) |
| Screen Time | How long you use each app, and limits. | [below](#screen-time) |
| Lock Screen | When it locks and what it shows. | [Lock screen](lock-and-login.md#lock-the-computer) |
| Privacy & Security | Location, permissions and AI apps. | [below](#privacy--security) |
| Password or Touch ID & Password | Your password and fingerprints. | [below](#password) |
| Users & Groups | Accounts and their pictures. | [below](#users--groups) |
| Keyboard | Repeat, modifiers, shortcuts and languages. | [below](#keyboard-mouse-trackpad-and-controllers) |
| Mouse, Trackpad, Game Controllers | Shown while one is connected. | [below](#keyboard-mouse-trackpad-and-controllers) |
| Printers & Scanners | Printers, ink and what is printing. | [below](#printers--scanners) |

### Your Account

Press your name at the top of the sidebar.

- **Personal Information:** your picture, name, email, location and the language
  of your session, with the form of address Malaysia uses with you and your age
  range. Your card has your phone, birthday, gender and address. All of it is
  optional. Only you can read the card, and Settings shares it with nobody.
- **Sign-In & Security:** your password and fingerprints, when the lock screen
  asks for the password, and logging in by itself. They are the settings of
  [Password](#password), Lock Screen and [Users & Groups](#users--groups).
- **Shell:** the program that reads what you type in the terminal, its version
  and its configuration file, and the ones installed. In NixOS write the change
  in the system configuration too, or the next update undoes it.
- **Internet Accounts:** see [below](#internet-accounts).
- **Storage:** the page of [General](#general).
- **Devices:** this computer, which opens About, and an iPhone or iPad connected
  by cable.
- **Log Out…** asks first, as the system menu does.

### Energy and battery

The pane is called Battery on a laptop and Energy on a computer without one. It
shows only the rows your computer can carry out.

- **Low Power Mode:** a switch, or on a laptop never, always, only on battery or
  only on power adapter. If the computer also has a high performance profile, a
  laptop picks Automatic, Low Power or High Power for each power source.
- **Battery Health:** Normal, or Service Recommended below 80 % of the original
  capacity. The info button adds the capacity and the cycle count.
- **Charge Limit:** stops charging at the level UPower keeps, often 80 %.
  Charge to Full Now, in the battery's menu, lifts it once.
- **Last 24 Hours, Last 7 Days:** the level and the charge used, from UPower's
  history, and the time the screen was on, which only a laptop records, for seven
  days, in `screen-on.toml` of the data folder.
- **Slightly dim the display on battery:** to three quarters of its brightness,
  and back on the adapter unless you changed it.
- **Prevent automatic sleeping:** when off, the computer sleeps one minute after
  the display turns off. On battery it always does. It waits while an app keeps
  it awake or sound plays, and never sleeps if the
  [display](lock-and-login.md#lock-the-computer) never turns off.
- **Put hard disks to sleep:** spinning disks stop after ten minutes. It asks for
  an administrator.
- **Wake for network access:** another device can wake the computer over Ethernet
  with a Wake-on-LAN magic packet. It asks for an administrator.

### General

- **About:** the computer's name, which you can change, its chip, graphics and
  memory, the system, the kernel, when it last started, and its displays and
  disks.
- **Software Update:** newer versions of the system and of Flatpak and Snap
  apps, and going back; see [Software Update](software-update.md). While one
  waits, the sidebar says so under your name.
- **Storage:** what fills the startup disk, by kind of file. In NixOS, Previous
  System Versions counts the versions you can go back to, and Clean Up… deletes
  them. It asks for an administrator and cannot be undone. It keeps the current
  version, the one that is running, the one the computer started with and the
  one before the current.
- **Date & Time:** the 24-hour clock, whether the time sets itself, and the time
  zone.
- **Language & Region:** the language of the desktop, and the region, which sets
  how dates, numbers and currency are shown. Apps use a new region after you log
  out and log in again.
- **Login Items:** the apps that open when you log in.

### Appearance

- **Appearance:** Light, Dark or Auto, each shown over your wallpaper. Auto
  is dark from 19:00 to 7:00; other hours go in
  [`appearance.domain`](configuration.md#appearance).
- **Liquid Glass:** from clear to tinted.
- **Theme:** Color, where Multicolor lets each app choose, Text highlight color,
  Icon & widget style (Default, Dark, Clear or Tinted; Dark always draws dark
  icons) and Folder color. Each color has eight choices; + in Color, and Choose
  Color… in the other two, opens the color panel for any other.
- **Folder color** colors the folders in Fushi, the Dock and Haibara; in Fushi a
  folder with a color tag keeps the tag's. With Tinted it is the icons' and
  widgets' color too.
- **Windows:** Sidebar icon size, Tint window background with wallpaper color,
  and Window controls (Standard, Accent or Wallpaper).
- **Scroll bars:** when they show, and where a click in one goes.
- **Malaysia:** Color from wallpaper, the icons' Tone, Dark Tint, and what tints
  the windows, how much and which parts.

More in Accessibility Settings… opens [Accessibility](accessibility.md).

### Menu Bar

Recent documents, applications and servers sets how many Recent Items shows.
Below, choose the clock's parts and which status items show; see
[Menu bar](menu-bar.md#choose-what-the-bar-shows).

### Desktop & Dock

| Section | What it changes |
|---|---|
| [Dock](dock.md#change-its-size-place-and-hiding) | Size, Magnification, Position on screen, Minimize windows using Genie or Scale, Minimize windows into application icon, hiding, the opening animation, the open indicators and recent apps. |
| Dock, for windows | Double-click a window's title bar to Zoom, Minimize or Do Nothing. GTK's own title bars follow it. |
| Widgets | Show widgets on desktop, and Dim widgets on desktop. |
| Windows | The three ways of [tiling by drag](windows.md#tile-windows). |
| Mission Control | Rearrange Spaces by most recent use, go to the Space of an app when you switch to it, and drag a window to the top of the screen to open it. |

### Wallpaper

Click a tile and the desktop changes. [Wallpaper](wallpaper.md) says what every
row, option and effect does.

### Displays

A small monitor for each display shows its wallpaper and name. Below are Use as,
Resolution, Color profile, Refresh rate, Rotation, Advanced…, Night Shift… and,
on a built-in display or a monitor that allows it, Brightness.

- Resolution lists the sizes a display can look like. The automatic one is
  marked Default. When the display can do it, Refresh rate has Variable, and
  Variable, Full Screen Only for a display that flickers on the desktop.
- After a change of resolution, rate, scale or rotation, an alert asks “Keep this
  display setting?”. Revert, Escape or 15 seconds without an answer bring the old
  one back, so a black screen fixes itself.

[Displays](displays.md) explains arrangement, mirroring and Night Shift.

### Assistant

It connects AI apps with the desktop. [Tools for AI apps](ai-tools.md) says what
they can do and how you are asked.

1. Click Turn On Assistant…. The alert turns it on and connects every AI app it
   finds.
2. Choose the switches below.

| Control | What it does |
|---|---|
| Ask Before Changing Anything | Every AI app needs your yes for what may destroy something. |
| Click and Type in Other Apps | Lets them move the pointer and type. |
| Apps They Can Use | One switch for each app that offers tools. All start off. |
| AI Apps | Connect or disconnect Claude Code, Gemini CLI, Codex and opencode. Any other app gets its configuration on the clipboard. |

### Focus

Do Not Disturb is always there. Add Focus… adds Sleep, Work or Personal. For each
one, choose the apps it allows or silences, whether urgent notifications come
through, and schedules by time and weekday.

### Sound

- **Alerts:** the sound, its volume and the device it plays on.
- **Interface sounds,** such as the shutter of a screenshot, and a sound when the
  volume changes.
- **Output and input:** the devices with volume, mute, balance and the level of
  the input.

### Sound Enhancements

The row at the bottom of Sound opens an equalizer for everything that plays on
the chosen output. The same controls are in the menu bar's Sound panel and in
Control Center's Sound.

| Control | Does |
|---|---|
| The switch, with the output's name | Off at first. |
| Presets | Flat, Bass, Voice, Cinema and Night, each a curve with its own preamp. |
| Bass and Treble | Shelves at 200 Hz and 4 kHz. |
| Preamp and ten bands | From 32 Hz to 16 kHz. Moving one leaves no preset chosen. |
| Boost | From 0 to 150 % in steps of 5. |
| Ambience | A small room's reverberation, from 0 to 100 %. |
| Clarity | The treble above 3 kHz added back softly saturated, from 0 to 100 %. |
| Night Mode | Lowers loud sounds and raises quiet ones. The Night preset turns it on and another preset turns it off. |
| Surround Sound | For headphones: up to 7.1, each speaker heard from its place around your head. Cinema turns it on and another preset off. |
| Volume per App | Each app that is playing, with its volume and its output. |

- Bass, Treble, the preamp and the bands go from −12 to 12 dB in whole steps. A
  double click returns one to 0, and Reset returns the preamp and the bands.
- Import… reads a text file of Equalizer APO or AutoEq, up to 64 filters of the
  kinds PK, LSC and HSC, such as `Preamp: -6.4 dB` and `Filter 1: ON PK Fc 105 Hz
  Gain 6.5 dB Q 0.70`. The ones on a band show on its fader, and the page says how
  many do not. A file with anything else, or with a gain beyond 12 dB, is refused
  whole.
- An app sent to another output plays there without the enhancements.
- It needs PipeWire with WirePlumber 0.5 or later. On PulseAudio the page says
  so.

### Screen Time

Turn on App & Website Activity to see the time each app was in front. Then set
app limits, a downtime, and the apps always allowed. A limit only sends a
notification: it does not close the app.

### Privacy & Security

Turn Location Services on or off, take back the permissions apps got, choose what
AI apps may do, and see whether the disk is encrypted and a firewall runs.

### Password

Change your login password. With a fingerprint reader the pane is called Touch ID
& Password, and adds or removes fingerprints.

### Users & Groups

Change names, administrators and another user's password, and add or delete
users. A right-click on a user has Advanced Options, with the login shell. Groups
are made, given members and deleted here too.

The ⓘ of a user who is not an administrator has Time limits: a daily limit and a
bedtime. Five minutes before the time is up they get a notification. Then their
screen locks, and the password does not open it until there is time again.

Automatic login shows where the
login screen is GDM or LightDM.

### Choose your picture

1. In Users & Groups, click the picture.
2. Choose a kind on the left, then the picture. Move it and zoom it in the
   circle.
3. Click Save. The sidebar, the lock screen and Fast User Switching show it.

| Kind | What it offers |
|---|---|
| Characters | 27 faces, each with 12 poses and 18 backgrounds. |
| Emoji | One on a color. |
| Monogram | Your initials, in any installed font, on one of 26 colors. |
| Camera | A photo. The camera runs only while this section is open, and shows you as a mirror does. |
| Photos | The Pictures folder, or any file with Choose File… or dropped on the preview. |
| Suggestions | Twenty-four pictures drawn for Malaysia, and the ones your system has. |

For a character, choose it in Characters, its face in Pose and its background in
Style.

- **Characters:** Mouse, Octopus, Cow, Giraffe, Shark, Owl, Boar, Monkey, Robot,
  Cat, Dog, Alien, Fox, Poop, Pig, Panda, Rabbit, Rooster, Unicorn, Lion, Dragon,
  Skull, Bear, Tiger, Koala, T-Rex and Ghost.
- **Poses:** Calm, Happy, Very Happy, Proud, Wink, Tongue Out, Surprise, Kiss,
  Pout, Raised Brow, Annoyed and Angry.
- **Styles:** Light Gray, Light Purple, Light Blue, Light Pink, Light Yellow,
  Light Green, Light Red, Light Orange, Lavender, Slate Blue, Pale Teal, Magenta,
  Cyan, Mint, Stone, Sand, Sage and Dark Gray.

### Internet Accounts

They are in [Your Account](#your-account), since each user has their own. Users &
Groups leads there too. Add Microsoft 365, mail, Nextcloud and WebDAV accounts, and choose what each is
used for. The files of OneDrive, Nextcloud and WebDAV show in Fushi's sidebar.
Google Drive does not, since GNOME's services dropped it. For Microsoft 365 your
browser opens Microsoft's own page.

### Game Mode

It turns on while a game fills the screen in front. It asks for the performance
power profile, gives the game more processor time, turns on Do Not Disturb and
pauses Haibara's indexing.

**Picture** changes how every game looks:

- **On-screen information** writes the frames per second in a corner, alone or with
  the use and temperature of the graphics card.
- **Frame limit** keeps a game from drawing more frames than you need, for less
  heat and noise.
- **Scaling** enlarges a game with a lower resolution than the display. Integer
  repeats each pixel, for pixel art, with black around it. Smooth and sharp is for
  the rest.
- **Instant replay** keeps the last 30 seconds with their sound in memory. Press
  Shift+Super+6, or choose Save the Last 30 Seconds in the Game Mode menu.

**Options**, beside each game, leaves it out of Game Mode or gives it its own frame
limit, vertical sync and sharpness. Vertical sync applies to a game opened from
Malaysia, the next time it opens. For a Steam game, change it in Steam.

### Keyboard, mouse, trackpad and controllers

- **Keyboard:** Key repeat rate, Delay until repeat, Modifier Keys…, Keyboard
  Shortcuts… and up to four input sources. See
  [Keys and gestures](keys-and-gestures.md#change-a-shortcut).
- **Mouse and Trackpad:** tracking and scrolling speed, natural scrolling and
  secondary click. A mouse adds pointer acceleration, a trackpad its gestures.
- **Game Controllers:** the name, the battery level when it reports one, and a
  drawing whose buttons, sticks, triggers and D-pad follow what you press. If the
  session may not read the controller, the pane says so.

### Printers & Scanners

Each printer has its model, its supply levels and its queue, and the ones nearby
are listed to add. Printer Queue… opens [Print Center](system-windows.md#print-jobs).

### Open a pane from the terminal

```sh
malaysia-settings x-malaysia-settings:wallpaper
```

It opens Settings at that pane, or moves the open window to it. The names are
`wifi`, `bluetooth`, `network`, `vpn`, `energy`, `general`, `accessibility`,
`appearance`, `menubar`, `desktop-dock`, `wallpaper`, `displays`, `assistant`,
`haibara`, `notifications`, `sound`, `focus`, `screen-time`, `lock-screen`,
`privacy`, `password`, `users`, `account`, `internet-accounts`, `game-mode`,
`keyboard`, `mouse`, `trackpad`, `game-controllers` and `printers`.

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
| Your Account | AccountsService; `/etc/shells`; UPower for an iPhone or iPad. The card is `~/.local/share/malaysia/me.vcf`, a vCard 4.0 file of mode 0600. Settings keeps the properties it does not know. |
| Wi‑Fi, Bluetooth, Network, VPN | NetworkManager, BlueZ and firewalld; see [Network](network.md#how-it-is-built). |
| Energy or Battery | UPower, power-profiles-daemon and logind; UDisks2 for the disks (`ata-pm-standby`) and NetworkManager to wake over Ethernet (`802-3-ethernet.wake-on-lan` in every wired profile). |
| Game Mode | power-profiles-daemon and [GameMode](https://github.com/FeralInteractive/gamemode); the user must be in the `gamemode` group. |
| General | systemd's hostnamed, timedated and localed. The drawing of the computer follows its chassis type in DMI. Clean Up… runs `nix-env --delete-generations`, `switch-to-configuration boot` and `nix-collect-garbage` through `pkexec`, which checks again there that no version in use is deleted. [Software Update](software-update.md#how-it-is-built) uses Nix, systemd, Flatpak and snapd. |
| Displays | The compositor, and logind or [DDC/CI](displays.md#brightness-of-a-monitor) for Brightness. |
| Sound | PipeWire or PulseAudio, through `pactl`, `paplay` and `parec`. Alert sounds come from the freedesktop sound themes. |
| Privacy & Security | The desktop portal's permissions, and GeoClue, whose agent is `malaysia-prefsd`. |
| Password | The system's `passwd`, and fprintd. |
| Users & Groups | AccountsService, and `groupadd`, `gpasswd` and `groupdel` through `pkexec`. The time limits are in `/var/lib/malaysia/time-limits`, which only an administrator writes; the compositor counts the minutes with the screen on and unlocked, in `time-used.toml` of that user's data folder. |
| Internet Accounts | GNOME Online Accounts, and GVfs for the files. |
| Printers & Scanners | CUPS. |

Outside NixOS, add `org.malaysia.Preferences` to the agent whitelist in
`geoclue.conf`. For Microsoft 365, Settings uses the app id of GNOME Online
Accounts and takes the answer on `org.gnome.OnlineAccounts.OAuth2`, the name
GNOME's own handler has.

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
(`crates/settings/src/characters.rs`). Malaysia's own suggestions are in
`share/pixmaps/faces`, where GNOME's Settings looks too.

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
  it, or the window is inactive, it is an even blurred band with a sharp end. The
  rows that pass the search field end in a straight line at its foot.
- **Help button:** 24 points, 10 under the last card and level with its right edge.
  `crates/settings/src/help.rs` pairs each pane with a heading of this guide.
- **Wallpaper's tiles** are five to a row at 108:70 with 10 points between them.

## Limits

There is no screen saver, and a Screen Time limit does not close an app. The rest
is in the [roadmap](../ROADMAP.md#settings).
