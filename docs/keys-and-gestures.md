# Keys and gestures

Every shortcut and gesture of the desktop, and how to change them. On an Apple
keyboard Super is the Command key and Alt is Option.

![Settings, Keyboard](images/settings-keyboard.webp)

## Use it

### Desktops and Expansion

Expansion shows every window and Desktop at once: it is Malaysia's Mission
Control.

| Input | What happens |
|---|---|
| Ctrl+Left, Ctrl+Right | Slide to the previous or next Desktop or Space. While you hold a window by its bar, it comes along. |
| Ctrl+Up, Mission Control key | Open or close Expansion. |
| Ctrl+Down, Ctrl+Mission Control key | App Exposé: the front app's windows. In Expansion, close it. |
| Super+F11, Alt+Mission Control key, a click on the wallpaper | Show Desktop: every window moves off the display, or comes back. Meanwhile a dim, rounded frame goes around the wallpaper, or [your own frame](tiling/frame.md) turns darker. In [Stage Manager](stage-manager.md#see-the-desktop) the click empties the center. |
| Escape | Close Expansion or App Exposé, or cancel a drag. |
| Ctrl+digit, Alt+click a thumbnail | In Expansion, go to that Desktop and stay. |
| Ctrl+1, Ctrl+2, Ctrl+3 | Go to that Desktop. Off until you turn them on in Keyboard Shortcuts. |
| Space | In Expansion, enlarge the window under the pointer, or return it. |

### Apps

| Input | What happens |
|---|---|
| Super+Space, search key | Open or close [Haibara](haibara.md), also over Expansion. |
| Super+Tab, Shift+Super+Tab | Open the [app switcher](dock.md#app-switcher) and go on, or back. |
| Super+key above Tab, with Shift | The next or previous window of the front app on this Desktop. |
| Super+M | Minimize into the Dock, or into the strip of Stage Manager. |
| Super+H, Alt+Super+H | Hide the front app, or the others. |
| Super+Q | Quit the front app, through its own Quit item when it has one. |
| Shift+Super+? | Search the menus: opens the Help menu, and shows a hidden menu bar. |
| Alt+Super+Escape | Force Quit. |
| Alt+Super+D | Turn the Dock's hiding on or off. |

### Keyboard focus

| Input | What happens |
|---|---|
| Ctrl+F2, Ctrl+F8 | Give the keyboard to the [menu bar](menu-bar.md#use-it-from-the-keyboard), or to its status items. |
| Ctrl+F3 | Give the keyboard to the [Dock](dock.md#use-it-from-the-keyboard). |
| Ctrl+F4 | Return to the active window, or go to the next window of any app that shows. |
| Ctrl+F5 | Move the focus to the window's toolbar. Only in Malaysia's own apps. |
| Ctrl+F6, Ctrl+Shift+F6 | The first or next floating window, such as the color panel or Fushi's view options, or the previous one. |
| Ctrl+F7 | Turn [Keyboard navigation](settings/keyboard.md#the-pane) on or off. |
| Ctrl+Return | Open the contextual menu of the focused element. Only in Malaysia's own apps. |
| Ctrl+F1 | Turn Ctrl+F2 to F6 and Ctrl+F8 off, so that apps get those keys, or on again. |

A key with nothing to act on goes to the app: Ctrl+F5 and Ctrl+Return in a GTK
or Qt app, Ctrl+F6 with no floating window.

### Windows

| Input | What happens |
|---|---|
| Ctrl+Super+F, C, R | Fill the display, centre, return to the previous size. |
| Ctrl+Super+arrow | Tile the window to that half. In a Domain that [tiles by itself](tiling/controls.md#keys), go to the window on that side. |
| Ctrl+Shift+Super+arrow | Tile the window to that half and the one below to the other. In a Domain that tiles by itself, move the window to that side. |
| Ctrl+Alt+F | Enter or leave full screen. |
| Ctrl+Alt+Left, Ctrl+Alt+Right | Make a Split View with the window below. |
| Ctrl+Super+drag inside a window | Move it from any point. |
| The same with the secondary or middle button | Resize it toward the third of the window the pointer is in: a corner, an edge, or nothing from the middle. |

Ctrl+Super+drag does nothing in full screen, in Split View and on a sheet.

### Screenshots and accessibility

- Shift+Super+3, 4 and 5 and the Print key take pictures and record. All of them
  are in [Screenshots](screenshots.md#take-a-picture).
- Alt+Super+F5 opens Accessibility Shortcuts, and Alt+Super+8, = and − or
  Ctrl+wheel zoom the screen once you turn that on. See
  [Accessibility](accessibility.md#zoom-the-screen).

### System

| Input | What happens |
|---|---|
| Ctrl+Super+Q | Lock Screen. |
| Shift+Super+Q, Alt+Shift+Super+Q | Log Out, with or without the alert. |
| Sleep key | On an Apple keyboard, where it is F6, Do Not Disturb on or off. On any other, suspend. |
| Ctrl+Alt+Backspace | Quit the compositor, and the session with it. Every app is asked to end first (`SIGTERM`) and has half a second. |
| Ctrl+Alt+F1 to F12 | Go to another text console (VT). Only directly on a display. |
| Ctrl+Space, Ctrl+Alt+Space | The previous or the next input source; also while locked. With fn set to Change Input Source, fn pressed and released alone goes to the next one. |

### Volume and brightness

| Input | What happens |
|---|---|
| Volume keys, mute | A sixteenth louder or quieter, which also ends a mute; mute and back. |
| Brightness keys, F14 and F15, keyboard light keys | A sixteenth brighter or dimmer; the main display, or the built-in one when the main one cannot. |
| Previous, play or pause, next | Control the player that Now Playing follows. |

A glass capsule at the top right shows the key's symbol and one segment for each
of the sixteen steps, for 1.5 seconds after the last press. The display never
goes below its lowest lit step. While Sound is not in the menu bar, the Control
Center icon turns into the speaker with its level for that time.

### Trackpad and pointer

| Input | What happens |
|---|---|
| Three fingers up, down, sideways | Open Expansion, close it, slide the Desktops. With Domains [one under another](tiling/domains.md#one-under-another) up and down slide them, and a fourth finger opens Expansion. Only directly on a display. |
| Pointer at the top edge, in full screen | Shows the menu bar, with the window's title bar right under it as one piece. |
| A window held at the top edge | After 180 ms, opens Expansion. |

Settings › Trackpad changes the three fingers to four, or turns each gesture
off.

### While the screen is locked

These still work: volume, brightness, keyboard light, mute, track and sleep
keys, the zoom shortcuts and wheel, the input source shortcuts, and Ctrl+Alt+F1
to F12. Every other shortcut
does nothing, Ctrl+Alt+Backspace included.

### Change a shortcut

1. Open Settings › Keyboard › Keyboard Shortcuts… and choose a group.
2. Click the keys of an action and press the new ones. It works at once, and
   every menu shows the new keys.
3. Clear an action's checkbox to turn it off. Restore Defaults returns the group
   shown.

A warning marks two actions with the same keys and names their groups.

- **No keys at first:** Show Apps, Show Notification Center, Turn Do Not Disturb
  On/Off, Zoom, the four quarters, Arrange in Quarters and the three that zoom
  the screen. They stay off until they get some.
- **Allowed keys:** a shortcut needs Control, Alt or Super, unless its key is a
  function key or Print. Any other does nothing, so it cannot take a letter from
  your apps.
- **Fixed:** volume, brightness, track, search and sleep keys, the gestures,
  Ctrl+Alt+Backspace and Ctrl+Alt+F1 to F12.

### Mac and other keyboards

- Menus and Settings show ⌃ ⌥ ⇧ ⌘ while the keyboard used last is Apple's, and
  Ctrl, Alt, Shift and Super on any other. Settings › Keyboard forces one of the
  two.
- Settings › Keyboard › Modifier Keys… changes what Caps Lock, Control, Option
  and Command do.
- With an Apple keyboard, «Use F1, F2, etc. keys as standard function keys»
  swaps F1 to F12 with the features printed on them.
- Coming from a Mac: window keys put Super where macOS has fn, and Alt where it
  has Command. Super+Space, Super+Tab, Super+M, the app menu keys, the system
  menu keys and the screenshot keys sit in the same place as Command.

## How it is built

```mermaid
flowchart LR
  key["Key from libinput"] --> remap["Modifier Keys,<br/>function row"] --> assist["Slow, Mouse and<br/>Sticky Keys"] --> table["Shortcut table"]
  domain["keyboard.domain"] --> table
  table -->|"no shortcut"| app["App with the focus"]
  table -->|"windows, Spaces,<br/>screenshots"| comp["Compositor"]
  table -->|"D-Bus call"| shell["Haibara, Dock,<br/>menu bar, switcher"]
  table -->|"D-Bus call"| media["org.malaysia.MediaKeys"]
```

### One table for the keys

`crates/config/src/shortcuts.rs` holds each shortcut once: its action, its name
in the settings, its group and its default keys. The compositor, the menus and
Settings read that table, so what a menu shows is what the key does.
`keyboard.domain` stores only what you changed, so a new default reaches anyone
who left that shortcut alone.

### From the key to the action

- `crates/compositor/src/keys.rs` applies Modifier Keys and compares the key
  with the table. Digits and the key above Tab go by their place on the
  keyboard, so Shift+Super+3 works on layouts where Shift+3 types something
  else. Other keys go by what they type.
- `input.rs` decides whether the action may run now: locked, in Expansion,
  or with a panel that holds the keyboard.
- The compositor does windows, Spaces and quick screenshots itself. For the rest
  it sends one D-Bus call and never waits for the answer, so a slow program
  cannot hold a key back (`shell_call.rs`).

### Volume and brightness keys

`malaysia-shell media-keys` answers `org.malaysia.MediaKeys`, does the change
and draws the capsule. It works while the screen is locked, as in GNOME and KDE.

### Recording a new shortcut

While the sheet in Settings records, the desktop's own shortcuts reach it as
plain keys through `zwp_keyboard_shortcuts_inhibit_manager_v1`, the Wayland
protocol made for remote desktops and virtual machines. Lock Screen and Force Quit are kept out,
so no app can take away the way to leave it.

### Which keyboard is Apple's

A keyboard counts as Apple's when the kernel lists it as a full keyboard with
Apple's Bluetooth vendor, with Apple's USB vendor over Bluetooth, or with a name
that starts with «Apple». A USB keyboard that only borrows Apple's vendor number
does not. The compositor swaps the function row itself and never writes `/sys`,
which would need the administrator.

The Mission Control key is `XF86LaunchA`, what Linux reads from a Mac keyboard's
F3. The search key is `XF86Search` or `XF86LaunchB`.

## Limits

Trackpad gestures and VT keys work only when the compositor runs directly on a
display, not nested in another desktop. What is not verified on real hardware is
in the [roadmap](../ROADMAP.md).
