# Greetings and the lock screen

Greetings sets up your account the first time you log in. The lock screen keeps
the computer closed while you are away, with your apps still open behind it.

![The Hello screen of Greetings](images/greetings.webp)

## Use it

### Set up your account with Greetings

It opens by itself at your first login. Continue, the arrow or Return goes on,
and the round button at the top left goes back.

| Step | What you do |
|---|---|
| 1. Hello | Nothing yet: the word is written in several languages over the wallpaper, which moves until you go on and then [stays still](wallpaper.md#keep-a-scene-you-like). |
| 2. Language | Choose Español or English. Greetings starts again in that language. |
| 3. Country or Region | Choose it in the list, which leads with the one of the system or of your time zone. It needs an administrator. On NixOS this step does not show, as the configuration holds it. |
| 4. Transfer Your Data | Say where your files are, or set up as new. [Bring your files](#bring-your-files) tells the steps that follow. It shows only with Fushi, the file manager, which copies them at the end. |
| 5. Languages and Keyboard | See the language, the region and the keyboard Malaysia found. Choose Another Keyboard opens the list. On NixOS it says that the configuration includes the region, or shows the line to add. |
| 6. Term of Address | Choose whether Malaysia speaks to you in the feminine, the masculine or the neutral. The Welcome screen uses it, in Spanish. Set Up Later is the neutral. |
| 7. Accessibility | Open Vision for text size, contrast, transparency and pointer size, or Cognitive to reduce motion. Not Now goes on. Motor and Hearing have no setting yet. |
| 8. Wi‑Fi Network | Click a network. A locked one asks for its password in a sheet; an open one joins with Continue. Other Network Options joins a network that is not in the list. Continue with none chosen goes on without internet. The step shows only with a Wi‑Fi device and no connection, a cable included. A saved password that no longer works is asked for again. |
| 9. Data & Privacy | Read that Malaysia is open source, collects no usage data, and which features use the internet. |
| 10. Age Range | Press Child, Teenager or Adult. It is only kept for now, with your user details. |
| 11. Your Account | See the account you are in and choose its picture: a character, or the plus for your own. On NixOS it also says what your configuration declares. From here you can [create another account](#create-another-account). |
| 12. Terms and Conditions | Read Malaysia's license, the MIT one. Agree asks again in an alert; Disagree goes back. |
| 13. Personalize Your Look | Choose Light, Dark or Auto. The whole system changes at once. Customize More opens [Choose Your Colors](#choose-your-colors). |
| 14. Location Services | Turn it on or not. Continue without it asks again in an alert. |
| 15. Select Your Time Zone | Choose a zone in the list, or the automatic switch, which is only kept for now. A new zone asks for an administrator. On NixOS it does not show when the configuration declares the zone. |
| 16. Assistant | Decide whether AI apps may control Malaysia. Set Up Later changes nothing. |
| 17. Liquid Glass | Slide from clear to tinted, over a live preview. Accessibility opens its step and returns here. |
| 18. Welcome | Press Get Started. The desktop fades in. |

Everything here can be changed later in [Settings](settings.md).

A person who gets an account on a computer already in use sees the same steps
without the country and the time zone, which belong to the computer.

### Set up a computer that has no account

When a computer starts with no account, Greetings opens before the login screen
and asks in two parts.

1. First, what belongs to the computer: the language, the country, the keyboard,
   Accessibility, the Wi‑Fi and the time zone. If it finds no keyboard or no
   mouse, it starts by looking for them over Bluetooth.
2. Then Create Your Account. This account can administer the computer. If a
   folder with that name is left from another installation, you choose whether to
   use it, with its files, or to take another name.
3. Continue logs in to the new account by itself, and the rest of the steps
   follow there: Transfer Your Data, how Malaysia speaks to you, your age range,
   the look, the assistant and Liquid Glass. If it cannot log in, a button takes
   you to the login screen and the steps follow after your password.

If the first account is for a child or a teenager, Greetings warns that it can
change the whole computer. On NixOS, Your Account shows the lines that declare
the account. What you chose before the account existed is copied to it.

[Install on NixOS](install-nixos.md#a-computer-with-no-account) tells how to
turn it off.

### Bring your files

| Step | What you do |
|---|---|
| Transfer Your Data | Choose a computer with Linux, a backup or a disk; a Windows PC; an iPhone or iPad; or set up as new. |
| Choose Where From | Connect the disk or the phone and choose it. Disks are opened only for reading. An iPhone has to be unlocked and trust the computer. |
| Whose Files Are They? | Choose the person. It shows only when the disk has several accounts, or one that cannot be read. |
| Choose What to Bring | Check the folders. Downloads starts unchecked. The bar compares what they weigh with the free space, and Continue waits until it fits. |

Later, Settings › your name › Transfer Your Data to This Computer opens these
steps again.

The files go to your folders of the same kind, whatever language their names are
in. A disk with no account goes to a folder with its name inside Documents, and
the photos of an iPhone to one inside Pictures. The copy starts when Greetings
ends, in Fushi, which never replaces a file without asking.

The configuration of an old NixOS or Home Manager comes too, to Documents ›
Previous Configuration. It is a guide: it does not replace the new one.

### Your apps and your NixOS lines

At the end of the copy, a notification opens one last window.

- **On NixOS** it shows the lines to add to `configuration.nix` and `home.nix`:
  the region and the account, when they are not declared, and the apps of the old
  NixOS disk, each in the file where it was. Copy the Lines copies them.
  Malaysia does not write your configuration.
- **With Flatpak** it lists the Flatpak apps of the old disk and installs the
  ones you leave checked.

### Choose your colors

This screen shows only if you press Customize More in Personalize Your Look. A
small desktop at the top shows each choice as you make it, and the whole system
changes too.

| Row | What you choose |
|---|---|
| Color | The color of buttons, switches and selections. |
| Window controls | The three round buttons of a window: standard, or in the accent or the wallpaper color. |
| Tint windows with | The wallpaper color, the accent color, or nothing with the switch off. The wallpaper color shows only in the dark look. |
| Icon & widget style | Default, Dark, Clear or Tinted, which uses your color. The last three also have a tone: light, dark or automatic. |

The rows are those of Settings › Appearance, which has more: a color of your own,
how strong the tint is and where it goes.

### Create another account

1. In Your Account, press Create Another Account. On NixOS it is Create
   Temporary Account, and it asks if you are sure: the new account stays out of
   your NixOS configuration.
2. Choose a picture, then type the full name, the account name, the password
   twice and, if you want, a hint.
3. Press Create Account. An administrator's password is asked for, over
   Greetings.
4. Log out to use the new account, or keep using yours. On NixOS the screen
   shows the lines that declare the account in your configuration.

When the NixOS configuration fixes the accounts (`users.mutableUsers = false`)
the button does not show, and the step says why.

### Lock the computer

![The lock screen](images/lock.webp)

- Press Ctrl+Super+Q, or choose Lock Screen in the system menu.
- Or leave the computer idle: it locks by itself, and it locks before it sleeps.
- An open menu closes when the screen locks.
- Once locked, the display turns off after 30 seconds without input.

Settings › Lock Screen has these:

![Settings, Lock Screen](images/settings-lock-screen.webp)

| Option | What it does |
|---|---|
| Turn on customization | The lock screen [as you make it](#make-it-yours). Off, it is plain, and yours is kept. Edit on Screen… opens the editor. |
| Clock | The [large clock](#change-the-large-clock): whether it shows, its typeface and its weight. |
| Use the same wallpaper as the desktop | Off, the lock screen has [its own](#give-it-a-wallpaper-of-its-own). |
| Displays, Full player | With customization on, [what each display shows](#choose-what-each-display-shows). |
| Turn display off when inactive | How long you can be away: from 1 minute to 3 hours, or Never. It starts at 10 minutes. A laptop has one time for the battery and one for the adapter. With Never the screen does not lock by itself while the computer is on, so lock it yourself; Never can also shorten the life of the display, and it holds while locked. |
| Require password after display is turned off | Immediately, 5 seconds to 8 hours later, or Never. It counts from the display turning off. |
| User name and photo | Yours, on the lock screen. |
| Message | A text of your own, such as who to call if you lose the computer. Set… writes it. |
| Sleep, Restart, and Shut Down buttons | The buttons work without unlocking. |
| Restore Defaults… | Goes back to the plain lock screen with the desktop's wallpaper, after a question, and forgets what you customized. Your message, your photos, your typefaces and when it locks stay. |

![The message of the lock screen](images/settings-lock-screen-message.webp)

The preview at the top stays there while you scroll. Press a part of it to go to
its options. With several displays, Show All Displays adds the others, and View
Larger shows all of them in a sheet.

![The displays of the lock screen, View Larger](images/settings-lock-screen-displays.webp)

On a Mac: [Change Lock Screen settings](https://support.apple.com/guide/mac-help/mh11784/mac).

### Change the large clock

1. Open Settings › Lock Screen, or press Clock Appearance… in Settings ›
   Wallpaper.
2. Choose a typeface by its «12»: Soft, Rounded, Stencil, Serif, Slab or Rail.
3. Drag Weight to make the digits thinner or thicker. The «12» change with it.
   Rail has one weight, so it is dimmed.
4. Show large clock › Never hides the date and the clock.

![Clock Appearance, in Settings › Wallpaper](images/settings-wallpaper-clock.webp)

The lock screen has it the next time it locks. The preview shows it at once, over
your wallpaper. With customization on, drag the handle under its clock to change
how tall the digits are.

#### Use a typeface of your own

1. With customization on, press + beside the six typefaces. Later, press Choose
   Another… in Your Typeface.
2. Choose one in the list, which has those with all ten digits and the colon. It
   says whether each has one weight or several.
3. Press Use.

![Your Typeface for the Clock](images/settings-lock-screen-font.webp)

Add File… adds a TTF, OTF or TTC file to your fonts, in `~/.local/share/fonts`, so
other apps see it too.

### Give it a wallpaper of its own

1. In Settings › Lock Screen, turn off Use the same wallpaper as the desktop.
   Settings › Wallpaper has the same switch.
2. Press Choose Wallpaper…. The options of [Wallpaper](wallpaper.md) slide in,
   all of them, only for the lock screen.
3. Choose one and press Done. The desktop does not change.

![Lock Screen Wallpaper](images/settings-lock-screen-wallpaper.webp)

It starts as a copy of the desktop's. With several displays it goes on all of
them; press one in the preview to change only that one. Use the Desktop's, or the
switch, shares the desktop's again; yours is kept for the next time.

### Make it yours

In Settings › Lock Screen, turn on customization and press Edit on Screen…. The
lock screen opens in front of everything, without locking, and what you change
shows there at once. Done keeps it; Cancel or Escape leaves it as it was. The
switch for the desktop's wallpaper counts from Done.

![The editor of the lock screen, with a vinyl, a calendar and the menu of widgets](images/lock-editor.webp)

| Part | What you can do |
|---|---|
| Clock | Drag it anywhere, stretch it by its lower edge and resize it by its corner. |
| Under the clock | Up to four places: a round widget takes one and a wide one two. They can go to the foot. |
| Widgets | Those of the [desktop](widgets.md), anywhere. |
| Photo, name and password | Drag and resize them together. |
| Song | Drag it when it is in the middle. A press opens it with its controls. |

The menu of the editor holds the widgets and five pages:

| Page | Option | What it does |
|---|---|---|
| Large Clock | Show large clock, Typeface, Weight | As [in Settings](#change-the-large-clock). |
| Large Clock | Height, Size | The same as pulling the clock. Only Soft, Rounded and Stencil get taller. |
| Large Clock | Finish, Color | Glass or Solid; white, a color of the list or your own. |
| Large Clock | Position | Left, Center or Right. By Hand is there once you drag it. |
| Large Clock | Date | Short, Full or Do Not Show. |
| Large Clock | Beside the date | Nothing, the Forecast, the Batteries or the next event (Up Next). |
| Wallpaper | Use the same wallpaper as the desktop | Off, Choose Wallpaper… saves the changes and opens [Settings](#give-it-a-wallpaper-of-its-own). |
| What Is Shown | User name and photo, Size | Whether they show, and how large they and the password are. Put It Back undoes the move. |
| What Is Shown | Notifications | Top Right, or In the Center while they fit. They keep clear of your widgets; when no room is left, the widgets under them hide until you unlock. |
| What Is Shown | Message; Sleep, Restart, and Shut Down buttons | As in Settings. You write the message there. |
| Widget Options | Place | The widgets under the clock go Below the Clock or At the Bottom. |
| Widget Options | Hide personal data | Keeps events, reminders and shortcuts covered until you unlock. |
| Widget Options | Show the desktop's widgets | Adds those you already have, at their size. |
| Widget Options | Follow the style of Appearance | Off, the widgets have a Style of their own: Light, Dark, Clear or Tinted. The last two have a Tone, and Tinted a Color. |
| Now Playing | Song | Do Not Show, Top Right or In the Center. |
| Now Playing | Looks like | In the center, its Artwork or a Vinyl. |
| Now Playing | Tint the background when it opens | In the center, colors the wallpaper with those of the artwork. |
| Now Playing | Back to the Center | Undoes the move of the song. |

![The editor, Large Clock](images/settings-lock-screen-editor-clock.webp)

![The editor, Wallpaper](images/settings-lock-screen-editor-wallpaper.webp)

![The editor, What Is Shown](images/settings-lock-screen-editor-shown.webp)

![The editor, Widget Options](images/settings-lock-screen-editor-widgets.webp)

![The editor, Now Playing](images/settings-lock-screen-editor-song.webp)

A knob stays with the pointer as far as its piece can follow, and back where you
took it the piece is as it was. The menu of the editor moves by its top edge,
and Hide leaves only the lock screen. On a short screen the menu is shorter, to
leave free the clock or the part you select. Arrow keys move what is selected,
Space opens its options and Return is
Done.

### Choose what each display shows

With customization on, Displays has one choice for each:

| Choice | Shows |
|---|---|
| Clock and widgets | The whole lock screen, with the password. Only the main display has this choice. |
| Same as «main display» | What the main display shows, password included. It is what every other display does until you change it. |
| Clock and widgets, with the song's background | The clock and your widgets over the colors of the song that plays, with the password only on the main display. Without music, your wallpaper. |
| Only the wallpaper and the clock, Only the wallpaper | Nothing else. Notifications show with the clock. |
| Full player | The artwork or a turning vinyl, the title, the controls and the waveform. |
| Continues «display» | The rest of the player of the display before it: its background and its waveform go on. It can be chosen once that one shows the player. |

The main display has the first, the one with the song's background and the full
player. When another display has the player and the main one shows the song too,
Remove It from «main display» leaves the song in one place.

![The full player with the vinyl](images/lock-player.webp)

Arrange on Screen… moves the pieces of the player, also from one display to the
next, and resizes the wide waveform by its edges. Its bar opens where it covers
the least; drag it elsewhere. When nothing plays, that display shows the
wallpaper and the clock. The bar has these:

| Option | What it does |
|---|---|
| Arrangement | With a player over several displays, keeps its pieces Together or Spread Out. |
| The player looks like | Artwork or Vinyl. |
| Waveform size | Small or Large. |
| Player background | Tinted Background, with the colors of the song, or Your Wallpaper. |

### Unlock it

1. Type your password. The field shows a blinking cursor and a dot for each character.
2. Press Return, or the round arrow that appears.

The field dims while the password is checked and shakes when it is wrong. It also
shakes when your [time limit](settings/users-and-groups.md#limit-someones-time) is up, which the screen
says. The cursor blinks for 30 seconds after the last key or a wrong password and
then stays lit, so a locked screen that nobody touches is drawn again only when
the minute changes.

### What works while locked

![The status items of the lock screen, with the music open](images/lock-music.webp)

- The volume, brightness and track keys, and the sleep key.
- **The top right of the menu bar.** The language the keyboard types in, the
  battery and Wi‑Fi. Look there first when a right password is refused: the keys
  of [another input source](settings/keyboard-and-pointers.md) may be on, and its
  shortcut changes it here too. They only show; a click opens nothing.
- **Music.** Nothing shows until you turn it on in Edit on Screen… › Now
  Playing: a pill beside those items, or the song in the middle. Click it for
  the buttons. The Now Playing, Vinyl and Artwork widgets have theirs too. No
  other widget answers a click. The buttons answer a click and a screen reader,
  not the keyboard: Return and Space always go to the password, also after Tab.
- **Power.** The Sleep, Restart and Shut Down buttons, if you turned them on in
  Settings › Lock Screen. Restart and Shut Down ask for a second press. One that
  needs an administrator does not show.

### Read notifications while locked

They show at the top right, or in the middle if you chose it, on every display
with a clock, one card per app. Later ones of the same app stack on its card, as
«N notifications» when previews are off, and move it to the top.

To hide them, turn off notifications on the lock screen in Settings ›
Notifications, for one app or for all. With previews off a card shows only the
app's name and «Notification». A [Focus](notifications.md#silence-everything-for-a-while-focus)
holds back what it silences.

### Several people on one computer

Each person has an account, with its own files, look and Greetings. Settings ›
[Users & Groups](settings/users-and-groups.md) adds and removes them, and there a
press on the picture changes it. The lock screen shows the picture and the name
of the account that locked it.

## How it is built

### Lock screen

```mermaid
flowchart LR
  user["Ctrl+Super+Q, idle,<br/>before sleep"] --> compositor["malaysia-compositor<br/>holds input, draws wallpaper"]
  logind["systemd-logind"] <-->|"Lock, Unlock,<br/>LockedHint"| compositor
  compositor -->|"starts, and again<br/>if it dies"| lock["malaysia-shell lock"]
  lock -->|"ext-session-lock-v1"| compositor
  lock -->|"password"| pam["PAM<br/>malaysia-lock"]
  notify["malaysia-shell notifications"] -->|"Alerted"| lock
  mpris["Music player"] -->|"MPRIS"| lock
```

Two programs share the work. The compositor owns the lock: it holds the
keyboard, the pointer and the screen. The client, `malaysia-shell lock`, only
draws the clock and the field and asks PAM, the Linux login service, whether the
password is right.

| Code | Does |
|---|---|
| `crates/compositor/src/lock.rs` | The state of the lock, the watch and the fades. |
| `crates/compositor/src/logind.rs`, `idle.rs` | Sleep, idle and logind. |
| `crates/shell/src/lock/` | The screen: `scene.rs` draws it for the lock and for the editor, `status.rs` the status items and the pill, `song.rs` and `player.rs` the music, `editor/` the editor. |
| `crates/shell/src/shared/status/greeting.rs` | The short menu bar that the lock screen and Greetings share. |
| `crates/services/src/lock_clock.rs`, `numerals.rs` | The large clock, which Settings draws small too, and the shapes of its digits, also stretched. |
| `crates/services/src/lock_layout.rs` | Where each piece goes. |
| `crates/config/src/lock_custom.rs` | What was customized. |
| `crates/shell/src/shared/base/pam.rs` | The password check. |

#### Why it stays locked if its process dies

A lock screen that is only a window opens the session when it crashes. Here the
client can only ask to unlock; its end is not an unlock. The compositor holds
input at once, before the client draws, and keeps the screen covered whatever
happens to the client.

```mermaid
sequenceDiagram
  participant P as Person
  participant C as Compositor
  participant L as malaysia-shell lock
  P->>C: lock
  C->>C: holds input, covers with the wallpaper
  C->>L: starts it
  L->>C: ext-session-lock
  C-->>L: locked, once the wallpaper covers all
  Note over L: the client crashes
  C->>C: still locked, input still held
  C->>L: starts a new one, checking each second
  L->>C: ext-session-lock
  C-->>L: locked
  P->>L: password, right for PAM
  L->>C: unlock_and_destroy
  C->>C: the wallpaper fades out
```

- **It fails closed.** Every second the compositor looks whether a live client
  holds the lock, and starts one until it does.
- **Only its own client.** A lock asked by another program is refused, and so is
  a second one while the first is alive.
- **The password** is checked with PAM's `malaysia-lock` service, for the user
  of the client's uid. The right one unlocks also when it has expired and must be
  changed (`PAM_NEW_AUTHTOK_REQD`), as in GNOME and KDE: the session is already
  open. An account that has expired or is denied stays locked.

#### What happens to the rest

- While locked, popup grabs end, no key reaches an app, and Ctrl+Alt+Backspace
  does not quit; only the VT switch works.
- Color picks and portal screenshots are refused, and [recordings
  end](screenshots.md#telling-that-the-screen-is-captured).
- Notifications arrive through the `Alerted` signal of the notifications
  process, which sends only what may be shown here.

#### What it draws

- It is macOS 26's: the desktop's own wallpaper, the short date and the large
  time at the top, and the account's picture or symbol, full name and a Liquid
  Glass password field at the bottom.
- **The wallpaper** is still the compositor's (pictures, HEIC and video alike),
  so it moves and matches the desktop. It fades in for `LOCK_FADE_MS`, over
  `DURATION_BASE` with Reduce Motion, and at once before sleep. The clock, the
  picture and the password fade in with it from their first frame, and end when
  it does. If that frame comes too late they take `DURATION_BASE`.
- **The client** hears that the session is locked from the first frame the
  wallpaper fully covers, when the desktop is no longer drawn. Unlocking fades
  the wallpaper out over `DURATION_BASE`.
- **Each display** holds its own lock surface at its size, and the keys go to
  the one under the pointer. One without a password field passes them to the
  main display's.
- **Every key is the password's.** The scene hears each key wherever the focus
  is, but a focused button would take Return and Space first, so behind the lock
  the music's buttons (`Press` in `shared/player/music.rs`) stay out of the Tab order.
  Tab still reaches the sliders of an open song, where the arrows move them.
- **The status items** are the menu bar's own, without their menus: the color
  over the wallpaper and the battery's percentage are the bar's, but white over
  the song's background or a wallpaper of the lock's own. The input source
  is the active group of the keyboard, which `wl_keyboard` tells.
- **One layout** serves the lock, its editor and the preview in Settings:
  `place` takes the size of the display and the settings and gives the
  rectangle of each piece. A widget another piece covers goes to the nearest free
  place while the rest stay, and hides if there is none, which the editor says.
  The clock stops growing where the password begins, and an open song shrinks
  the clock and hides the widgets it would cover.
- **The clock's glass** is one mask over the digits, the date and the small
  widgets. A solid clock leaves the mask and is painted. A color is painted
  thin over the glass.
- **A clock in a font of your own** has its digits turned into outlines once
  for each time it shows; every draw until the minute changes reuses them.
- **The editor** is `malaysia-shell lock --edit`, a layer surface named
  `lock-editor` on every display. While it is open the compositor draws only it
  and the wallpaper of the lock screen. It holds no lock and asks for no
  password, and only one can be open. A knob sits on the corner of its piece
  that moves and sizes it by the pointer's travel along that corner's path. The
  clock's glass is made of everything drawn inside its area, so its frame and
  knobs are drawn just outside that area, and the ring of a round widget just
  inside its own. The
  menu takes the larger band under or over the clock, or the selected part, when
  that band has its least height.
- **The lock's own wallpaper** is drawn by a
  [process of its own](wallpaper.md#one-display-or-desktop-alone), and the
  compositor shows it only while locked or in the editor.
- **Over the song's background** there is no wallpaper to blur, so the widgets
  take the solid cards of Reduce Transparency.
- **The glass** of the field, the banners and Now Playing is the compositor's
  limitless glass, shaped by the client with per-shape radii. Banners are 344
  points wide. A click on Now Playing opens the menu bar's panel under it.

[`lock-screen.domain`](configuration.md#lock-screen) keeps the choices.

#### Sleep, idle and logind

Directly on DRM, the kernel's display interface, the compositor:

- answers logind's `Lock` and `Unlock` for its session (`loginctl lock-session`,
  the menu bar's Lock Screen) and keeps the session's `LockedHint`;
- holds a logind delay inhibitor, so that the screen is locked before the system
  sleeps;
- locks the screen and turns the display off (DPMS through KMS) after the idle
  times. Any input turns it back on;
- turns a locked display off after 30 seconds without input, or sooner if the
  chosen time ends first. The computer still sleeps no sooner than the chosen
  time would let it.

An app can hold both off while a video plays: with the idle inhibitor of a
window in view, or with a cookie from `Inhibit` on
`org.freedesktop.ScreenSaver`. The compositor owns that name at
`/org/freedesktop/ScreenSaver` and `/ScreenSaver`. A cookie ends with
`UnInhibit` from the client that took it or when that client leaves the bus. The
gtk Inhibit portal uses it.

### Greetings

```mermaid
flowchart LR
  target["malaysia-session.target"] --> greetings["malaysia-shell greetings"]
  target --> few["Menu bar, wallpaper,<br/>sound, polkit agent"]
  greetings -->|"each step"| prefsd["malaysia-prefsd<br/>.domain files"]
  greetings -->|"networks"| nm["NetworkManager"]
  greetings -->|"SetTimezone"| timedate["systemd-timedated"]
  greetings -->|"picture, new account"| accounts["AccountsService"]
  greetings -->|"Get Started"| done["greetings-done"]
  greetings -->|"plan"| fushi["fushi --bring"]
  fushi -->|"notification"| restore["malaysia-shell restore"]
  done -->|"malaysia-desktop.path"| desktop["Dock, notifications,<br/>widgets and the rest"]
```

- **When it shows.** `malaysia-session.target` starts it at every login, over
  the menu bar's display. It shows only while
  `$XDG_STATE_HOME/malaysia/greetings-done` (`~/.local/state/…`) is missing, and
  writes that empty file at Get Started.
- **The rest waits.** Until then the Dock, the notifications and the others do
  not start, so nothing shows or asks behind it. They start when the file
  appears.
- **Each step is saved** through `malaysia-prefsd` when Continue is pressed, as
  Settings saves it, and Greetings itself is drawn with the choices as they are
  made. The code is `crates/shell/src/greetings/`.

| Step | Where it is kept |
|---|---|
| Language | `language` in `language.domain` |
| Country or Region | the `LC_*` formats of systemd-localed, as Settings saves them |
| Keyboard | `input-sources` in `keyboard.domain` |
| Term of Address, Age Range | `address` and `age-range` in `person.domain` |
| Your Account | the picture in AccountsService and `~/.face`, as Settings saves it |
| Accessibility | `appearance.domain`, and the pointer size in `accessibility.domain` |
| Look, Choose Your Colors | `appearance.domain`, as each choice is made |
| Location | `location-services` in `privacy.domain` |
| Assistant | `agent-control` in `privacy.domain`; each app is allowed in Settings › Assistant |
| Liquid Glass | `NSGlassTintAmount` in `appearance.domain` |
| Automatic time zone | `automatic_time_zone` in `greetings.domain`; nothing reads it yet |

- **The steps** are chosen in `route.rs`, from who opens Greetings: the user that
  sets up a computer with no account, that account at its first login, another
  person whose account came later, or anyone else.
- **The first account.** `malaysia-first-account.service` starts greetd, a login
  service, before the login screen while there is no account. It opens a Malaysia
  session as `malaysia-setup`, a system user with no password whose home is
  `/var/lib/malaysia-setup`. Greetings writes the new login in its `account` file,
  creates it through AccountsService and gives the password to greetd over
  `GREETD_SOCK`, so the keyring opens too. The password stays in memory and is
  erased after that. `malaysia-session` copies the `.domain` files the new home
  lacks the first time it logs in. A polkit rule lets `malaysia-setup` create
  accounts and set the region, the keyboard, the time zone and the network, only
  in its own session, where the lock screen does not start, as that user has no
  password to unlock with. The service runs on VT 7 at boot or when started by
  hand, never from `nixos-rebuild switch`, and is skipped without graphics. It
  runs again while the account has no password yet, and writes
  `/var/lib/malaysia-setup/done` once a finished account exists; without that
  file the next boot checks again. Another distribution installs greetd, runs
  sysusers and tmpfiles, and enables the unit.
- **Bringing files.** `old_disk.rs` finds the people, their folders and the old
  configuration, and follows a link only inside that disk. Greetings mounts it
  read-only through UDisks and writes a plan with the UUID of the disk and the
  folders; Fushi copies it.
- **The apps of an old NixOS** are the ones with an icon in its last profile whose
  package is also written in its `.nix` files, so no dependency is listed.
- **The last window** is `crates/shell/src/greetings/restore.rs`. It reads
  `$XDG_STATE_HOME/malaysia/restore.json`, which Greetings writes at the end.
- **Hello** is one joined stroke per word, as macOS writes it.
- **After Language** the step is a left-aligned column on a white card over the
  blurred wallpaper, with Liquid Glass capsules at its bottom. Terms has no
  round back button. The three looks are small desktops with a window and a
  Dock; Auto is both halves.
- **Choose Your Colors** is drawn with the theme's own colors: the windows take
  the tint, and the Dock's icons the style, that the real ones take. Its rows are
  `crates/people/src/look.rs`, which Settings › Appearance shows too.
- **On NixOS** the declared users are read from `/var/lib/nixos/declarative-users`
  or userborn's list, and Home Manager from its profile or its system service.
  Nothing there is written, and a `~/.face` that links to the Nix store is left
  as it is.
- **The country** starts on systemd-localed's region. Without one, the time zone
  gives it, through `zone.tab`, with the language chosen. On NixOS
  `/etc/locale.conf` comes from `i18n`: anything but `LANG=en_US.UTF-8`, its
  default, counts as declared, and nothing is written.
- **A new account** is made by AccountsService, with the password already hashed
  by libcrypt. The compositor shows the administrator's panel over Greetings.
- **Missing services.** Without AccountsService there is no account step. A note says when GeoClue, the location service, is not
  running. The time zones are systemd-timedated's, and setting one asks polkit.
- **Changing the language** restarts Greetings. The compositor keeps its last
  picture, blur and card included, and fades to the next step once that is
  drawn.
- **At the end** the compositor keeps the wallpaper and the menu bar until the
  Dock is on screen, at most `duration.greetings-desktop-wait-max`. Then it
  fades into the desktop over `duration.greetings-fade` (330 ms, as macOS 27
  does it).

#### Try it again

`malaysia-shell greetings --preview` shows every step, Wi‑Fi included, and can
be run again and again. It joins no network, leaves no mark and writes no
setting but the look and the colors, which it puts back when it ends. Join and Continue go
on to the next step.

The account step saves no picture, and Create Account goes on without creating
one. With `--simulate` too, it shows a made-up account on NixOS, lists made-up
networks, finds Location Services
available and offers a short list of time zones, so those steps can be seen
where NetworkManager, GeoClue or timedated are missing. `--as=setup`,
`--as=owner`, `--as=installer` and `--as=newcomer` choose whose steps to see. In
tests, the wallpaper behind it is passed with `MALAYSIA_WALLPAPER`.

## Limits

- Apple Account, iCloud, Siri, Analytics, Updates, Screen Time and FileVault have
  no step.
- Nothing in Malaysia reads the age range yet, and the password hint is kept but
  the lock screen does not show it.
- The keyboard list is the system's or yours: what is printed on the keys cannot
  be detected. Languages and Keyboard has no row for Dictation, which is turned on
  in [Keyboard](settings/keyboard.md#dictation).
- Transfer Your Data does not open encrypted disks or the disk of a recent Mac,
  and from an iPhone it brings only photos and videos.
- Apps installed with dnf, apt or pacman are not listed, as their names change
  from one distribution to another.
- A fingerprint does not unlock, and a second factor is not asked.
- A computer whose accounts come from a network directory may look as if it had
  none, and AccountsService does not list an account whose shell is not in
  `/etc/shells`. There, turn `programs.malaysia.firstAccount.enable` off or mask
  the unit.

The rest is in [ROADMAP.md](../ROADMAP.md#session-hardware-and-output).
