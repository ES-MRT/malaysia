# Accessibility

Make the screen easier to see and the keyboard and pointer easier to use.
Everything here is in Settings › Accessibility and is off until you turn it on,
except Shake mouse pointer to locate and Display pressed keys on screen, which
only shows while Sticky Keys is on.

![Settings, Accessibility](images/settings-accessibility.webp)

## Use it

Command is Super and Option is Alt on a keyboard that is not Apple's.

### Zoom the screen

![Settings, Zoom](images/settings-accessibility-zoom.webp)

1. Open Settings › Accessibility › Zoom.
2. Turn on Use keyboard shortcuts to zoom, Use scroll gesture with modifier keys
   to zoom, or both.
3. Zoom with the keys or the wheel below. Every display is enlarged around the
   pointer, which stays where it is.

| Input | What happens |
|---|---|
| Alt+Super+8 | Go to the last zoom, twice at first, or back to none. |
| Alt+Super+=, Alt+Super+- | Zoom in or out, 1.25 times a step. + zooms in too where it has its own key. |
| Ctrl+wheel up, down | Zoom in or out. No other modifier may be held. |

| Option | What it does | At first |
|---|---|---|
| Use keyboard shortcuts to zoom | Turns the three shortcuts on. The page lists their keys while they are on. | Off |
| Use scroll gesture with modifier keys to zoom | Turns the wheel on. Modifier key for scroll gesture says which key to hold, always Control. | Off |
| Maximum zoom | How far you can zoom in, from 1 to 20 times. | 10 |
| Minimum zoom | How far you can zoom out, from 1 to 20 times. Above 1 the screen stays enlarged. | 1 |

### Press one key at a time

![Settings, Accessibility Keyboard](images/settings-accessibility-keyboard.webp)

Sticky Keys is for shortcuts without holding two keys. Turn it on in Settings ›
Accessibility › Keyboard.

- Tap Shift, Control, Option or Command: it stays down through the next key or
  click.
- Tap it twice: it stays down until you tap it a third time.
- Hold it with another key: it works as usual.

With Display pressed keys on screen, tiles at the top right of the main display
show which ones are down. One that stays is drawn inverted. With Press the Shift
key five times to toggle Sticky Keys, five quick taps of Shift turn it on or off.

### Ignore short presses

Slow Keys, in the same page, makes a key count only after you hold it for the
Acceptance delay, from 0.1 to 2 seconds, 0.25 at first. A key you brush by accident does
nothing.

### Move the pointer with the keyboard

![Settings, Pointer Control](images/settings-accessibility-pointer.webp)

Turn on Mouse Keys in Settings › Accessibility › Pointer Control. Its keys stop
typing while it is on.

| Number pad | Letters | What it does |
|---|---|---|
| 7 8 9, 4 6, 1 2 3 | 7 8 9, U O, J K L | Move the pointer that way, diagonals included. |
| 5 | I | Click. With Control, the secondary click. |
| 0 | M | Hold the button down, to drag. |
| period | period | Let the button go. |

A press moves the pointer a little at once. After the Initial delay, from 0.1 to
2 seconds, it speeds up to the Maximum speed, from 100 to 3000 points a second.
They start at half a second and 1000 points. Keys held with Command or Option, or with Control other
than the click, stay shortcuts. With Press the Option key five times to toggle
Mouse Keys, five quick taps of Option turn it on or off.

### Change the colors

These are in Settings › Accessibility › Display, [shown
below](#make-things-clearer), and change every display.

- **Invert colors** turns light into dark.
- **Display contrast** makes light and dark differ more, from Normal to Maximum.
  It is the same setting as Contrast in [Displays](displays.md).
- **Color filters** help tell colors apart. Turn them on, then choose the Filter
  type and the Intensity while you look at the fourteen colored pencils above the
  switch: they show what the filter does.
- **Displays**, at the end, opens that pane, where the saturation is. The filters
  go on top of it.

| Filter type | For |
|---|---|
| Grayscale | No color at all. It works with Invert colors. |
| Red/Green filter | Protanopia. |
| Green/Red filter | Deuteranopia. |
| Blue/Yellow filter | Tritanopia. |
| Color Tint | One color, chosen in Tint. |

Invert colors and a filter that shifts hues turn each other off.

### Make things clearer

![Settings, Accessibility, Display](images/settings-accessibility-display.webp)

| Control | What it does |
|---|---|
| Increase contrast | Stronger borders and text. It reduces transparency too. |
| Reduce transparency | Plain surfaces in place of glass and blur. |
| Differentiate without color | States are told by more than their color. |
| Show toolbar button shapes | Toolbar buttons get a border. |
| Text size | Opens a page with Preferred reading size: six steps, from Default to twice the size, for apps and GTK. |
| Menu bar size | Default, or Large, which sets the menus' titles and the clock at 15 points. |

![Settings, Text size](images/settings-accessibility-text-size.webp)

Under Motion are two more:

| Control | What it does |
|---|---|
| Reduce motion | Animations end at once, except a spinner or a bar that shows work going on, and a moving wallpaper stays still. |
| Prefer non-blinking cursor | The insertion point stays lit. |

![Settings, Accessibility, Motion](images/settings-accessibility-motion.webp)

### Find the pointer

These are in Settings › Accessibility › Display too.

- **Pointer size** goes from 1 to 4 times.
- **Pointer outline color** and **Pointer fill color** change every pointer but
  the wait ball, the arrow with the ball, help, zoom, the context menu and the
  crosshair of a screenshot. Reset Colors goes back to black with a white
  outline. An app that draws its own pointer keeps its colors.
- **Shake mouse pointer to locate:** move the pointer quickly from side to side
  and it grows until you stop.

### Turn features on and off anywhere

![Settings, Accessibility Shortcut](images/settings-accessibility-shortcut.webp)

Press Alt+Super+F5, or Accessibility Shortcuts in
[Control Center](control-center.md). A window shows one switch for each feature
you chose in Settings › Accessibility › Shortcut, under Vision and Motor. Tab and
Space work in it. Done, Escape or a click outside closes it.

There are nine to choose from, all chosen at first: Zoom, Invert colors, Color
filters, Increase contrast, Reduce transparency, Reduce motion, Sticky Keys, Slow
Keys and Mouse Keys.

- With one feature chosen, the keys turn it on or off without the window.
- With none chosen, they open that page of Settings.
- Zoom's switch turns its keyboard shortcuts on, not the zoom itself.

### Apps made for other desktops

Icons, themes and Firefox's buttons are in Settings › Accessibility › freedesktop
Options; see [Portals and other toolkits](portals.md#change-it-in-settings).

### While the screen is locked

| Feature | While locked | So |
|---|---|---|
| Zoom | Works. | you can enlarge the lock screen too. |
| Sticky Keys, Slow Keys | Work, but the tiles are hidden and five taps do nothing. | the keys of a password are not shown, and typing one changes no setting. |
| Mouse Keys | Off: every key types, and a button held down is let go. | a password can hold any letter or digit. |
| Accessibility Shortcuts | Does nothing. | unlock first. |

On a Mac: [Change Accessibility settings](https://support.apple.com/guide/mac-help/mchlp1400/mac).

## How it is built

```mermaid
flowchart LR
  keys["Keys typed by hand"] --> assist["Slow, Mouse and<br/>Sticky Keys"] --> short["Shortcuts, then the app"]
  prefs["accessibility.domain"] --> assist
  prefs --> filter
  frame["Frame in a texture"] --> filter["Zoom, color matrix,<br/>invert, contrast"] --> display["Display"]
  frame --> shots["Screenshots and<br/>screen sharing"]
  apps["GTK, Qt and<br/>BarrierKit apps"] --> atspi["AT-SPI bus"] --> tool["malaysia-accessibility"]
```

### Keys

The compositor changes the keys, so every app gets the result without knowing
(`crates/compositor/src/assisted_keys.rs`, `mouse_keys.rs`). Only keys typed by
hand pass through: a virtual keyboard or an [AI app](ai-tools.md#agent-input)
already sends what it means. Five taps count when less than a second passes
between two of them. They write the setting, so Settings shows it.

Mouse Keys press a button through the same code as a real mouse, so a drag, a
click on a title bar and a double click work alike. The first step is 4 points,
and the speed rises to its maximum in one second.

### Zoom and filters

`crates/compositor/src/zoom.rs` and `display_filter.rs` share one pass. The
compositor draws the frame into a texture of the display's size and then to the
display, enlarged and through one color matrix, invert and contrast. With no
filter and no zoom that pass is left out, so they cost nothing while off.

- The matrix works in linear light, where adding colors matches how light adds.
  The three color-blindness filters use the method of Android's daltonizer, and
  [Night Shift](displays.md#warm-the-colors-at-night-night-shift) is folded into the same matrix.
- The pointer sits at the same fraction of the display and of the enlarged
  picture. That is why it stays in place while you zoom.
- Screenshots and screen sharing get the frame before this pass, because the
  person who receives it did not ask for your filter. The tiles of Sticky Keys
  are left out too.
- The colored pencils have no code of their own: the filter covers the whole
  display, the pencils included.

### Shortcuts window

The compositor hears Alt+Super+F5 and starts `malaysia-shell
accessibility-shortcuts` (`crates/shell/src/windows/accessibility_shortcuts.rs`),
which turns the only feature on or off, opens Settings when none is chosen, or
shows the window. If the window is already open, the compositor brings it
forward. What turns each feature on lives in
`crates/config/src/accessibility.rs`, so Settings and the window follow the same
rule.

### Contrast, motion and text size

They are keys of the `appearance` domain that BarrierKit's apps read themselves.
GTK, Qt and browsers get them through the
[Settings portal](portals.md#the-settings-portal). The compositor reads them too, for window
borders, glass and animations. Every key is in
[Configuration files](configuration.md#accessibility).

### What apps say about themselves

Apps describe their windows on AT-SPI, the accessibility bus of Linux desktops:
each element with its role, name, state, actions and place. GTK and Qt do it on
their own, and BarrierKit's apps, the menu bar and the Dock through AccessKit.
Popups, the open menus among them, are not there yet. The NixOS module turns the
bus on (`services.gnome.at-spi2-core.enable`).

`malaysia-accessibility` reads that bus so an AI app can use a window by its
elements instead of a picture of it. It lists only elements that show, up to 300
at a time, and starts only when it is called. What an AI app may do with it is
in [Tools for AI apps](ai-tools.md#app-control).

## Limits

Zoom fills the whole screen only and takes no other modifier than Control, and
Sticky Keys makes no sound. Invert colors inverts pictures too. The
[roadmap](../ROADMAP.md) lists the rest.
