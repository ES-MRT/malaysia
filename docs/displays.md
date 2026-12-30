# Displays

Connect several displays and work on them as one wide desktop. Settings ›
Displays arranges, rotates and mirrors them, and Malaysia remembers each setup.

![Settings, Displays](images/settings-displays.webp)

## Use it

### Connect a display

Plug it in. It lights up at the right of the others, on any connector: HDMI,
DisplayPort, USB-C, DVI, VGA or MST (several displays on one cable). Unplug it
and its windows move to the main display, keeping their relative place.

### Arrange them

Settings › Displays draws the displays where they are, each with its size, its
rotation and its wallpaper, and the main one with a white menu bar. They stay on
top while the settings under them scroll.

1. Click a display to choose it: the others fade and its name shows below. The
   rest of the pane changes that one. To choose a mirror, use the Display pop-up,
   which shows while there is one.
2. Drag a display to where it stands on your desk. It applies when dropped, with
   no sheet to confirm.
3. Drag the white menu bar to another display to make it the main one.

![Settings, Displays, with two displays](images/settings-displays-arrange.webp)

[Settings › Wallpaper](wallpaper.md#give-a-display-its-own) shows the same
displays, and you can move them there too.

While you drag, a dashed outline shows where the display will land. The displays
that stay behind close the gap it leaves.

A display lands touching the nearest edge of another along at least a quarter of
it. Dropped near the other's top, bottom or centre, it lines up with it, and with
its left, right or centre when it goes above or below.

### Read the picture

- Each display is drawn as what it is: a laptop, an all-in-one, a monitor with
  its own proportions, a television or a virtual display.
- The built-in panel is named Built-in Display. Any other has the name its maker
  gave it, with the connector after it when two have the same one.
- A monitor that rests on another display has no stand.
- A display you rotate turns on its stand, unless Reduce Motion is on.

### Move between displays

Push the pointer through the edge they share, also up and down, and drag windows
the same way. A window halfway shows on both.

| Part | On several displays |
|---|---|
| Desktops | Each display moves through them on its own: Ctrl+Left and Ctrl+Right, the swipe and a window that enters full screen change only the display under the pointer or the window. A window belongs to the display that holds its centre and is also seen, and answers clicks, on every other display it reaches, even one on another Desktop; not over a full-screen window, in Expansion or while the desktop shows. Turn off [Displays have separate Spaces](settings/desktop-and-dock.md#mission-control) and all displays move together. |
| Menu bar | One on every display. It slides down from above the top edge when the display lights. |
| Dock | On one at a time, the main one first. Hold the pointer against [its edge](dock.md#move-it-to-another-display) on another display to bring it there. |
| Expansion | Opens on every display at once, each showing its own windows, with the Spaces bar on the main one. A display that is on another Desktop than the main one keeps its windows as they are. |
| Full screen | From the green button or Ctrl+Alt+F: fills the window's own display, and its Space belongs to that display alone; the others stay where they are. With separate Spaces off the others go blank, as on macOS. |
| Split View | Stays on the main display. |
| Wallpaper, Fushi's desktop | On each display. |

### What each option does

| Option | What it does |
|---|---|
| Use as | Main display, Extended display or a [mirror](#mirror-a-display) of another. |
| Resolution | [How large everything looks](#make-things-larger-or-smaller). |
| Show all resolutions | Lists every scale, and adds Mode, the resolutions the display itself accepts. Off at first. |
| Brightness | On a built-in display or a monitor that allows it. |
| Color profile | [Matches the colors](#match-the-colors-of-your-display) of your display. |
| Refresh rate | How many times a second the picture changes. Variable follows the app, and Variable, Full Screen Only is for a display that flickers on the desktop. They show when the display can do it. |
| Rotation | [Turns the picture](#rotate-a-display). |
| HDR | [Brighter lights and more colors](#match-the-colors-of-your-display), on a display that has it. |
| Color temperature | A cooler or warmer white on that display, to match two that do not look alike. Night Shift adds to it. In the middle it changes nothing. |
| Fit the picture | [Where a smaller resolution goes](#match-the-colors-of-your-display) on the display. |
| Current signal | What the computer sends: the refresh rate, the most bits per color and the RGB range. It says only what the driver tells. |
| Advanced… | [What you rarely change](#match-the-colors-of-your-display): range, depth, saturation and contrast. |
| Night Shift… | [Warmer colors](#warm-the-colors-at-night-night-shift) at night. |

### Make things larger or smaller

- **Resolution** is a row of up to five thumbnails, from Larger Text to More
  Space.
- It is a list of the sizes the display looks like, largest first, on a display
  whose automatic scale is 1 or with Advanced… › Show resolutions as list.
- Both start with up to five choices that include the default. Show all
  resolutions lists every scale and the display's modes, and the chosen mode's
  size sets the scales and refresh rates offered.
- **Brightness** shows on a laptop's panel, and on a monitor that lets the
  computer change it. If yours does not show it, look for DDC/CI in the
  monitor's own menu and turn it on.

### Match the colors of your display

**Color profile** says how your display shows colors, so that Malaysia can
correct the picture for it. It changes at once, and only on that display.

| Choice | When |
|---|---|
| sRGB IEC61966-2.1 | The default. Colors go to the display as they are. |
| The display's name | The colors the display says it has. Try it on a display whose colors look too strong. |
| Display P3, Adobe RGB (1998) | The display's own menu is set to that mode. |
| Other… | An ICC file, from the maker of the display or from a calibration tool. Malaysia keeps a copy in `~/.local/share/icc`. |

The profiles installed in the system are in the list too. Screenshots keep the
colors of the apps, without the correction.

**HDR**, under Rotation, gives brighter lights and more colors in the
videos and games that have them. It shows only when the display, its cable and the
driver can do it. No and Yes keep it off or on. Automatic turns it on while a game
or a video in full screen has HDR, and off when you leave, so the desktop looks the
same all day. The screen can go black for a moment at each change. A game can have
its own choice in [Game Mode](settings/game-mode.md#change-one-game).

With HDR in Yes, Color profile is dimmed and Color depth is not shown: the display
does its own correction, and gets 10 bits.

**Fit the picture** is for a resolution that is not the display's own: Fill, Keep the
proportions or Center. Automatic is what the driver does by itself. It shows only
the choices of the driver, and not at all when it has none, as the open driver of
NVIDIA.

Advanced… holds what you rarely change:

![Settings, Displays, Advanced](images/settings-displays-advanced.webp)

| Setting | What it does |
|---|---|
| Show resolutions as list | Resolution is a list in place of thumbnails. Off at first. |
| RGB range | Automatic, Full or Limited. Change it when black looks gray or the shadows are lost. Automatic lets the driver choose. It shows only when the display's driver has it. |
| Color depth | Automatic, 8 or 10 bits per color. 10 bits gives smoother gradients. It shows only when the driver has it. |
| Saturation | From gray to twice the color, on that display only. It adds to the color filter of Accessibility, and does not show with Grayscale. |
| Contrast | The same setting as Display contrast in Accessibility: a change in one place shows in the other, and it changes every display. |
| Brightness of what is not HDR | How bright white is in windows, text and ordinary videos, from 80 to 500 nits, 203 at first. It shows with HDR in Yes or Automatic. |

### Rotate a display

1. Choose the display.
2. Set Rotation to Standard, 90°, 180° or 270°. It turns at once, and its menu
   bar, Dock and windows follow.
3. Press Keep.

A new resolution, refresh rate, rotation, HDR, picture fit, RGB range or color depth asks «Keep this display setting?». If
you do not answer, it goes back by itself after 15 seconds, or at once when its
display is unplugged or you leave its page, so a picture you cannot see does not
stay. Settings is what puts it back: if Settings is ended in those seconds, the
new setting stays.

### Mirror a display

Use as, shown when more than one display is plugged in, makes a display the Main
display, an Extended display or a mirror of another.

- Mirroring the main display makes its source the main one.
- Mirroring a display that is itself a mirror mirrors that one's source.
- Making a source an extended display ends the mirrors of it.
- A mirror is named on its source in Settings and left out of Shift+Super+3.

### Warm the colors at night: Night Shift

Press Night Shift… in Settings › Displays:

![Settings, Displays, Night Shift](images/settings-displays-night-shift.webp)

- **Schedule** is Off (the default), Custom, which shows from and to in time
  fields with arrows, 22:00 and 7:00 at first, or Sunset to Sunrise. That one
  follows the sun in the city of your time zone, so it needs no permission to know
  where you are; far from that city
  it can be off by some minutes, and by over an hour in a very wide zone. One that
  names no city, such as UTC, keeps the custom hours: the sheet says so and
  leaves them open to change. The zone is the one `/etc/localtime` links to or,
  where that file is a copy, the one written in `/etc/timezone`.
- **Turn on until tomorrow** warms the colors now, until the schedule's next end.
  With Schedule in Off, that is 7:00, or the hour you gave in Custom.
- **Colour temperature** goes from Less Warm (6000 K) to More Warm (2700 K), and
  starts in the middle.

[Control Center](control-center.md) and the menu bar's Display item turn it on
and off too.

### Close the lid of a laptop

- On power and with an external display lit, the built-in panel turns off. Its
  windows, the menu bar and the Dock move to the external display, which becomes
  the main one.
- Without power or an external display, the laptop sleeps, locked first.
- Unplugging the power or the last external display while the lid is closed puts
  it to sleep after 8 seconds. So does waking it with the lid still closed and
  nothing to show on.
- Opening the lid lights the panel again as an extended display to the right. The
  external display stays the main one.

On a Mac: [Displays settings](https://support.apple.com/guide/mac-help/mh40768/mac).

## How it is built

The compositor owns the displays. Settings only stores your choice and reads
back what the compositor publishes.

```mermaid
flowchart LR
  edid["Monitor<br/>EDID: vendor, name, serial"] --> drm["backend/drm.rs"]
  drm --> comp["compositor<br/>displays.rs"]
  comp -->|"what each display offers"| offers["$XDG_RUNTIME_DIR/<br/>malaysia/displays.toml"]
  offers --> pane["malaysia-settings<br/>displays.rs, arrange.rs"]
  pane --> prefsd["malaysia-prefsd"]
  prefsd --> store["displays.domain"]
  store -->|"applies live"| comp
  arr["config/arrangement.rs<br/>edges and gaps"] --> pane
  arr --> comp
  lid["libinput, logind, UPower"] --> clam["clamshell.rs"]
  clam --> comp
```

### The main and the active display

- With no saved layout, the compositor lights every connected display as one
  extended desktop, as GNOME does.
- The built-in panel (eDP, LVDS or DSI), or else the first display by name, is
  then the main display, at the top left. The others follow to its right, aligned
  at the top, each with its own scale, refresh rate and frame clock.
- The active display is the one with the keyboard focus, or else the pointer, as
  macOS's active menu bar.
- New windows open on it, centred or cascaded from the app's last window there,
  and cut to its work area when they open larger than it. Haibara and the other
  shell panels that asked for no display open on it. A dialog opens over its
  parent.
- Tiling and popups keep to the work area of their own window's display.

### Plugging in and out

`backend/drm.rs` watches the connectors. A display that finds no free CRTC, the
part of the GPU that feeds one screen, is logged and lit once another display
frees one. The windows of an unplugged one keep their relative place, as mutter
moves them.

### Places without gaps

The compositor joins displays that a layout, a rotation or a scale leaves apart
or on top of each other, because the pointer cannot cross a gap. When the
arrangement changes the windows move with their display.

Settings and the compositor share the same arithmetic
(`crates/config/src/arrangement.rs`), so a display lands where the picture shows
it. The drop applies on its own, as in GNOME and KDE.

### Rotation, scale and Night Shift

- A rotation turns that display's output at once, its places, layers and windows
  following. The compositor publishes the rotation together with the new place,
  so the picture in Settings never shows one without the other.
- `Arrangement`, in `crates/settings/src/arrange.rs`, is the drawing of both
  Displays and Wallpaper: it places, turns and drops the displays. Each device is
  drawn by `crates/settings/src/monitor.rs`, with one border for every size.
- Both panes give it to `Form::pinned`, BarrierKit's band under the title bar.
- The automatic scale comes from the panel's size and its pixels
  (`backend/scale.rs`).
- Night Shift's tint is multiplied into the
  [display filter](windows.md#display-filters), checking the clock once a minute.
  Sharing it costs one pass over the picture, not two.
- `crates/config/src/sun.rs` works out the hours of the sun for the coordinates
  that `zone.tab`, of the time zone database, gives to the zone's city. GNOME
  and KDE ask a location service instead.

### Color profiles

`crates/config/src/color_profile.rs` reads a profile, from an ICC file or from
the primaries and gamma in the EDID, and turns it into a matrix from sRGB and a
curve for each channel, with the file's calibration (`vcgt`) at the end. White
stays the display's own white, as in macOS.

- The correction is the last step of the [display filter](windows.md#display-filters),
  after Night Shift, so it shares that pass. With sRGB there is no pass at all.
- The default is sRGB, as KWin's. macOS starts with the display's own profile.
- Only profiles made of a matrix and curves work. Those made only of tables are
  left out of the list, as are files that would leave the picture dark.
- An app that says nothing about its colors is taken as sRGB.

### HDR

- `backend/edid.rs` offers HDR when the monitor's EDID has the PQ curve and
  BT.2020 colors, and reads its brightest level there. The connector also needs
  `HDR_OUTPUT_METADATA`, `Colorspace` and a `max bpc` of 10.
- `backend/signal.rs` sets those three. The picture is composed in 16-bit
  floating point, where white is 1 and an HDR highlight is more, and the last step
  of the [display filter](windows.md#display-filters) turns it into BT.2020 and PQ.
  That is one more pass over the picture, and no direct scanout, while HDR is on.
- Turning HDR off puts `Colorspace` and the metadata back as they were, so the
  monitor leaves its HDR mode. A connector that another session left in BT.2020
  is taken over at the first try.
- In Automatic, the compositor looks for a surface with the PQ curve in the window
  that fills the display, and changes the signal only when that starts or ends. What
  the Games list says of a game counts from its first frame.
  The display is told to apps as sRGB until then, except to the game of Game Mode,
  whose preferred colors are already HDR. A player that asks first, as mpv does by
  itself, therefore stays in sRGB: choose Yes for it.
- An app gives its colors with [`wp_color_manager_v1`](protocols.md#drawing-and-displays).
  Its reference white is drawn as bright as the white of the desktop, as in KWin.
- What is brighter than the display is cut there, not compressed. Without HDR
  that is at white, but apps are told the display is sRGB, so they can adapt.
- Screenshots and recordings keep the ordinary range.

### Range, depth and saturation

- `backend/signal.rs` sets the connector's `Broadcast RGB` and `max bpc`
  properties, the ones of the kernel's DRM. With 10 bits the picture is composed
  in `XRGB2101010`.
- Fit the picture is the connector's `scaling mode`, the name of the kernel for what
  the card does with a mode smaller than the panel. On Intel only built-in displays
  have it.
- The saturation is a matrix in the [display filter](windows.md#display-filters),
  before Night Shift and the color profile.
- The color temperature is a tint in the same pass, from white at 9300 K to white
  at 5000 K, multiplied with Night Shift's. In the middle there is no pass.
- `displays.toml` carries the mode's rate and the connector's `max bpc` and
  `Broadcast RGB` for Current signal. The kernel tells the most bits, not the ones
  in use, and does not say what an automatic range became, so the row leaves it out.

### Brightness of a monitor

A monitor takes its brightness over DDC/CI, a small channel in the video cable
(`crates/services/src/ddc.rs`).

- The menu bar's process asks each monitor for its brightness when it is plugged
  in and writes it in `$XDG_RUNTIME_DIR/malaysia/brightness`. Settings, Control
  Center and the brightness keys read it there, so they all show the same level.
- Changes are sent at most twice a second, as KDE does, because a monitor may
  store each one.
- The channel is `/dev/i2c-*`. The [NixOS module](install-nixos.md#what-the-module-sets-up)
  loads `i2c-dev` and lets the person at the computer use the buses of the graphics card.
- With NVIDIA's driver, which does not say which bus is whose, the monitor is
  found by its EDID.

### Mirrors

A mirror sits on its source's place at the scale that fits the source into its
panel, and draws the source's menu bar, Dock, wallpaper and windows.

It is skipped when the pointer or a new window looks for a display, so it never
holds a window of its own: the windows it had move to its source.

### Menu bars

The bars of all displays belong to one process. They share one `pactl subscribe`,
one watch of each D-Bus service and one Fushi restart loop, so a second display
does not double that work.

### The lid

This is macOS's closed-display mode, in `crates/compositor/src/clamshell.rs`.
Malaysia holds logind's `handle-lid-switch` lock to do it, follows the lid
through libinput and the power source through UPower.

### How it is stored

A monitor is known by its EDID, the card of data it gives over the cable: vendor,
name and serial (`ACM Monitor27 A1B2C3`). So its scale, mode, refresh rate
and rotation follow it to any port.

- One without a serial, or with the same serial as another lit display, adds its
  connector (`BOE 0x0a2b @eDP-1`).
- One without an EDID is its connector (`DP-1`, nested `winit` and `unseen`).

A setup is its monitors' names, sorted and joined by `+`. A `[layout."<setup>"]`
table in [`displays.domain`](configuration.md#displays) places those monitors
and picks the main one, as GNOME's `monitors.xml` keeps one configuration per set
of monitors. The main display always sits at the origin and the others keep their
place around it. Edits apply live:

```toml
[layout."ACM Monitor27 A1B2C3+BOE 0x0a2b @eDP-1"]
main = "ACM Monitor27 A1B2C3"
at = { "ACM Monitor27 A1B2C3" = [0, 0], "BOE 0x0a2b @eDP-1" = [2560, 400] }
```

- A setup with no layout takes the layout that places the most of its monitors,
  at least two, keeps their places and adds the rest at the right, as KWin reuses
  what it knows of each output. With none it gets the default arrangement.
- A mirror is written in the layout's `mirror` table
  (`mirror = { "<mirror>" = "<source>" }`), a rotation in `[rotation]` and Night
  Shift in `[night-shift]`. The color settings are in `[color-profile]`,
  `[color-range]`, `[color-depth]`, `[saturation]` and `[temperature]`.
- The compositor publishes what each display offers, its place and which one is
  the main in `$XDG_RUNTIME_DIR/malaysia/displays.toml`, which Settings reads.

### Which GPU

The compositor runs on one GPU: the boot GPU, or the first one with a connected
display when the boot GPU has none.
[Development](development.md#run-directly-on-a-display) says how to pick another.

AMD, Intel and nouveau share one path. The proprietary NVIDIA driver has its own,
in testing: it has run on one RTX 3060.

## Limits

- Displays share one list of Desktops: a new Desktop appears on every display, and each display shows its own windows of it. Unplug a display and its windows stay on the Desktop of the same number.
- The roadmap lists the open points of
  [output](../ROADMAP.md#session-hardware-and-output) and what no real hardware
  has shown yet, under [Not verified](../ROADMAP.md#hardware-and-session).
