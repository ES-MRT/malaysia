# Portals and other toolkits

Your GTK, Qt, Firefox and Electron apps take Malaysia's look and put their menus
in the menu bar. A portal is a D-Bus service through which an app asks the
desktop for something, such as a picture of the screen or a file.

## Use it

### What each kind of app does

| Apps | Look | Menus in the menu bar |
|---|---|---|
| libadwaita | Light or dark, your accent, the window's tint and the three window buttons, live. | Its ☰ menu. |
| GTK 3 | Light or dark, the window buttons and the text size, live. | Its own menu bar. |
| Qt 5 and 6 | Palette, accent, tint, icons and font, live. | Its own menu bar. |
| Firefox | Light or dark. The buttons are an option. | An option. |
| Chromium and Electron | They run on Wayland. | Electron's menu. |

[Menu bar](menu-bar.md#where-the-menus-come-from) explains how the menus travel.

### Change it in Settings

Open Settings › Accessibility › Apps from Other Environments › freedesktop
Options. Every switch is off at first.

![Settings, freedesktop Options](images/settings-accessibility-freedesktop.webp)

| Option | What it does |
|---|---|
| Use Your Own Themes | Malaysia stops tinting GTK and Qt apps, and they take the themes you choose below. It asks first. Reopen those apps to see the change. |
| Unify Icon Pack | GTK and Qt apps share the pack chosen in Icon Pack. The shell and Malaysia's apps keep Malaysia's icons. |
| Themes Folder | Open shows the folder where your GTK themes go. |
| Show traffic lights in Firefox | Firefox's window buttons look like Malaysia's. Firefox shows the change when it restarts. |
| Show Firefox menus in the menu bar | The menus of Firefox go to the menu bar. Firefox shows the change when it restarts. |
| Go Back to Malaysia’s Themes | Shows with your own themes on. It turns them off and forgets every choice of the page but the style sheet and Firefox's two. |

These stay gray until you turn on Use Your Own Themes:

| Option | What it does |
|---|---|
| GTK 3 Theme | One of the installed themes. Adwaita at first. GTK 3 apps lose the traffic lights. |
| GTK 4 and libadwaita Style Sheet | Import… takes a CSS file of yours. Remove takes it away and brings back the one you had before. |
| Style | How Qt draws its controls: Fusion, Windows or another one installed. |
| Color Palette | The colors of Qt apps: the style's, or a color scheme you add with Import…. |
| Icons | The icons of Qt apps, while Unify Icon Pack is off. |

A style sheet stays in use when you turn your own themes off. Click Remove before
that.

An imported style sheet goes to `~/.config/gtk-4.0/gtk.css`. The one you had
before the first import waits beside it as `gtk.css.bak` (empty if you had none)
until you click Remove. The others stay there too, as `gtk.css.bak2`,
`gtk.css.bak3` and so on, so none is lost. A color scheme goes to
`~/.local/share/malaysia/qt-palettes`. The keys are in
[`other-desktops.domain`](configuration.md#other-desktops).

### Flatpak and other sandboxed apps

- They ask through the portals. The first time an app wants your wallpaper, or
  a picture of the screen without the toolbar, a question appears, and the
  answer is kept.
- Settings › [Privacy & Security](settings/privacy-and-security.md) lists what each
  app got. Only apps that ask through a portal are there.
- They do not see the [private protocols](protocols.md#private-to-malaysia), the
  screen capture protocols or the lock screen's.
- Malaysia does not install Flatpak; see [what to turn on
  yourself](install-nixos.md#turn-on-yourself).

### Opening and saving files

The window that asks for a file is Fushi's, with the look of macOS's panels.

- **Open:** your sidebar, icons or a list, and search. A file the app cannot
  take is gray. Show Options has the app's own filters and choices.
- **Save:** first a small panel with the name, the tags, the format and the
  folder. The arrow beside the folder shows all your folders and New Folder, and
  the panel stays that way the next time. It asks before it replaces a file.
- An app that saves several files at once asks for a folder; a taken name gets a
  number.
- **Attached to the app:** it opens over the window that asked, moves with it, and
  that window stays dim and takes no clicks until you answer. To have it on its
  own, turn on «Open and Save panels in a separate window» in Fushi's Settings ▸
  View ▸ Linux Extras; the next one opens that way.

Apps ask through the portal by themselves: Firefox, GTK and Qt apps, Electron
and Flatpak. An app that draws its own window for files keeps it. Without Fushi
installed the window is GTK's.

## How it is built

```mermaid
flowchart LR
  app["App (GTK, Qt, Firefox, Flatpak)"]
  portal["xdg-desktop-portal"]
  prefsd["malaysia-prefsd"]
  wallpaper["malaysia-wallpaper"]
  compositor["malaysia-compositor"]
  print["malaysia-shell print-portal"]
  fushi["fushi --panel"]
  gtk["xdg-desktop-portal-gtk"]
  keyring["gnome-keyring"]
  domain["appearance.domain"]
  app -->|"org.freedesktop.portal.*"| portal
  portal -->|"Settings"| prefsd
  portal -->|"Wallpaper"| wallpaper
  portal -->|"Screenshot, PickColor"| compositor
  portal -->|"Print"| print
  portal -->|"Secret"| keyring
  portal -->|"FileChooser"| fushi
  portal -->|"Access, the rest"| gtk
  domain --> prefsd
```

### Who serves what

| Portal | Served by | Bus name |
|---|---|---|
| Wallpaper | `malaysia-wallpaper` | `org.freedesktop.impl.portal.desktop.malaysia` |
| Settings | `malaysia-prefsd`, then gtk | `org.freedesktop.impl.portal.desktop.malaysia.prefs` |
| Screenshot and color picking | the compositor | `org.freedesktop.impl.portal.desktop.malaysia.compositor` |
| Print | `malaysia-shell print-portal`, which D-Bus starts when an app prints | `org.freedesktop.impl.portal.desktop.malaysia.print` |
| Secret | `gnome-keyring` | its own |
| FileChooser | `fushi --panel`, or gtk without Fushi | `org.freedesktop.impl.portal.desktop.fushi` |
| Every other one | the gtk portal | its own |

- `data/portal` holds `malaysia.portal`, `malaysia-compositor.portal`,
  `malaysia-prefsd.portal`, `malaysia-print.portal` and
  `malaysia-portals.conf`, which has the choices above. With
  `XDG_DESKTOP_PORTAL_DIR` set, xdg-desktop-portal reads `malaysia-portals.conf`
  from that folder.
- `fushi.portal` and the D-Bus file that starts the panel come in Fushi's
  package, which the NixOS module adds to `xdg.portal.extraPortals`.
- **Why four names:** each portal lives in the process that already owns what it
  gives. The compositor has the pixels and `malaysia-prefsd` has the settings,
  so nothing is copied between processes.

### The Settings portal

The code is in `crates/settings/src/bin/malaysia-prefsd/portal.rs`. It serves
`org.freedesktop.appearance` from `appearance.domain`, with `SettingChanged`
when the file changes:

| Key | Value |
|---|---|
| `color-scheme` | 1 for `dark` and `dark_tint`, 2 for `light`. |
| `accent-color` | The accent's control color, or out of range when no accent is chosen. |
| `contrast`, `reduced-motion` | From Accessibility. |
| `button-placement` | From `button_layout`; Malaysia's addition. |

`malaysia-portals.conf` lists `malaysia-prefsd;gtk` for Settings, so gtk keeps
serving the `org.gnome.*` keys Malaysia does not.

It gives GTK these keys itself:

| Namespace | Keys |
|---|---|
| `org.gnome.desktop.interface` | `text-scaling-factor` (`text_size`), `gtk-theme` and `icon-theme`. |
| `org.gnome.desktop.wm.preferences` | `button-layout`, the same `button_layout`, and `action-double-click-titlebar`, from Settings' choice for a double click on a title bar. |
| `org.gnome.desktop.sound` | `event-sounds`, from the interface sounds switch. |

`malaysia-session` sets `GDK_DEBUG=portals` and `GTK_USE_PORTAL=1`, so GTK 4,
libadwaita and GTK 3 read them there and move their buttons as soon as they
change.

### GTK 3

- `gtk-theme` names one of two themes prefsd writes in `$XDG_DATA_HOME/themes`,
  `Malaysia-Live-A` and `Malaysia-Live-B`: Adwaita (or Adwaita dark) with the
  macOS traffic lights on its `titlebutton`s, their glyphs as SVG files beside
  it (`gtk3.rs`).
- **Why two:** GTK 3 reads a theme's CSS only when the theme name changes. Each
  change of the appearance is written to the other theme and the name switches
  to it.
- libadwaita sets its own theme, and plain GTK 4 apps find no `gtk-4.0` there,
  so both keep theirs.
- `icon-theme` is `other-desktops`' `icon-pack`, or `Adwaita`. GTK apps keep
  Adwaita's icons while the shell and Malaysia's apps read `Malaysia` from
  `gtk-4.0/settings.ini`.
- With `own-themes` the portal's `gtk-theme` is `gtk3-theme` (or `Adwaita`,
  `Adwaita-dark` when dark) and `gtk4-css` carries no tint.

### libadwaita

The portal also serves `org.malaysia.appearance`, which [the libadwaita
fork](https://github.com/ES-MRT/libadwaita) reads: `accent-color`, the exact
accent, and `gtk4-css`, one `prefers-color-scheme` block for each scheme. The
next three ideas are what that CSS holds.

**The tint.** `--window-bg-color`, `--sidebar-bg-color` and `--popover-bg-color`
get the tinted window, sidebar and menu colors when they are tinted. With
wallpaper tinting, the window and sidebar colors are OKLab relative colors of
`--malaysia-behind`. The fork sets it on each window to the wallpaper behind it
(`limitless_focus_v1` 3) and fades it over 220 ms. A window without it gets the
wallpaper's dominant color.

**The traffic lights** on `windowcontrols`:

- They have the colors of the resolved `traffic_lights`, the glyph on hover over
  the group, the pressed fill, and the unlit gray in backdrop and for a disabled
  button.
- In dark each light carries the round glow of BarrierKit's lights, one more
  gradient over its fill. A glyph has the color BarrierKit's plus-darker blend
  leaves at its center, and brightens with its light when pressed; its edge is
  smoothed over the light, where BarrierKit's is harder.
- A pressed light grows to 16 px in GTK 4 and in Firefox, with a sharp edge.
  GTK 3 cannot scale a button and keeps it at 14.
- Each light is a 14 px disc in plain CSS with one layer at its edge, so the
  edge is smoothed once. Only its glyph is an SVG: an app without an SVG loader
  shows the light without its glyph.
- They stand 23 px apart, as far from the side as from the top of the bar, as in
  BarrierKit, on the side `button_layout` puts them. Firefox and GTK 3 get the
  same sizes.

**The window line.** libadwaita's own is dropped, since it doubled the
compositor's, except with increased contrast.

### Qt

`malaysia-prefsd` serves `org.malaysia.qt` `theme` (`qt.rs`), an `a{sv}` of
ready values:

| Values | What they are |
|---|---|
| `active-colors`, `inactive-colors`, `disabled-colors` | The 22 `QPalette` roles as `#aarrggbb` of the resolved appearance: scheme, accent, window tint and the wallpaper's dominant color, with translucent colors laid on the window color. |
| `color-scheme`, `icon-theme`, `style` | The icons are `breeze` or `breeze-dark`, or `icon-pack`; the style is `Fusion`. |
| `font`, `font-size`, `fixed-font`, `fixed-font-size` | In points scaled by `text_size`. |

With `own-themes` the style, palette and icons are `qt-style`, the file
`qt-palette` names and `qt-icons`.

- Malaysia's Qt platform theme (`data/qt-platformtheme`) reads it at start and
  on its `SettingChanged`. Then it has Qt repaint, reload icons and set the new
  font, so open Qt apps follow at once.
- **Tint by place.** With wallpaper tinting the compositor sends
  `org.malaysia.WindowTint1.Behind` (pid, `0xRRGGBB`) when the average wallpaper
  behind a window changes. The plugin of that pid reads `theme-RRGGBB` instead,
  the same values tinted by that color, as a BarrierKit app does.
- The palette is the app's: a Qt app with several windows follows the one moved
  last, and the tint changes at once instead of fading.
- **Why C++:** Qt loads a platform theme only as a C++ `QPlatformThemePlugin`
  subclass of private QPA classes, which cxx-qt does not generate. That shim is
  the one piece of C++ here and does no color math.

### Firefox

Each Firefox profile is a folder with a `prefs.js` under
`$XDG_CONFIG_HOME/mozilla/firefox` or `~/.mozilla/firefox`. The code is
`firefox.rs` in `malaysia-prefsd`.

- `firefox-traffic-lights` puts the same lights on its title-bar buttons, for
  both schemes; they follow `button_layout` by themselves. The profile gets
  `chrome/malaysia-traffic-lights.css` and an `@import` of it as the first line
  of `userChrome.css`.
- Unless `prefs.js` already enables it,
  `toolkit.legacyUserProfileCustomizations.stylesheets` goes in as a marked last
  line of `user.js`, which lets Firefox load that file.
- `firefox-global-menu` adds `widget.gtk.global-menu.enabled` and
  `widget.gtk.global-menu.wayland.enabled` to `user.js` as marked last lines,
  unless `prefs.js` already has them.

A `userChrome.css` or `user.js` that cannot be read as text is left as it is,
with a warning in the log.

Off, prefsd writes nothing and takes away only what it added: the stylesheet,
the `@import` (the whole `userChrome.css` if prefsd made it) and its `user.js`
lines with the copies Firefox keeps in `prefs.js`. Those last two wait while
Firefox runs, which would write the copy back, until prefsd's next read of the
settings.

**Why the NixOS module sets neither:** `programs.firefox` would lock the
preferences and the switch would do nothing.

### Wallpaper

An app can set the picture of the desktop, such as Fushi's Set Desktop Picture.
The first time it asks, xdg-desktop-portal shows its question, which needs
`xdg-permission-store` and the gtk Access backend. The picture is kept in
`wallpaper.domain`; a display or a Desktop with [a wallpaper of its
own](wallpaper.md#give-a-display-its-own) does not change.

Two requests are refused:

- One with `show-preview`. The portal then asks nothing and leaves the question to
  the preview, which Malaysia does not have. GNOME's Image Viewer and Files always
  send it.
- One with `set-on` at `lockscreen`. With `both`, only the desktop changes.

Only the owner of `org.freedesktop.portal.Desktop` is answered. The code is
`crates/wallpaper/src/portal.rs`.

### Screenshot

The compositor serves it on the session bus it finds at start; the name cannot
be taken over. Only the owner of `org.freedesktop.portal.Desktop` is answered;
any other caller gets `AccessDenied`.

- `PickColor` shows a loupe over the pixels under the pointer. A click picks the
  middle one and Escape cancels.
- `Screenshot` opens the [Screenshot toolbar](screenshots.md), whose next
  picture answers the request and whose closing cancels it.
- The app is told that the request was cancelled if you already had the toolbar
  open, if you press its keys while the app waits, or if it does not open within
  five seconds. The picture you take then is yours.
- A request that has `permission_store_checked` and is not `interactive` takes
  the display under the pointer instead. The picture is saved in
  `$XDG_RUNTIME_DIR/malaysia` and answered as a `file://` URI.
- The backend's `version` is 2, so the portal shows its access dialog the first
  time an app asks for a picture without the toolbar and keeps the answer.
- A request the portal closes ends: the loupe goes away, and the toolbar's next
  picture is no longer its answer.

### FileChooser

Fushi serves it from a process of its own, so a failure in the panel does not
close the desktop. D-Bus starts it with the first request, and it ends about ten
seconds after its last window closes. `malaysia-portals.conf` says `fushi;gtk`:
the portal uses gtk's only when `fushi.portal` is not installed. How it works
inside is in [Fushi's Linux
services](https://github.com/ES-MRT/fushi/blob/main/docs/linux-integration.md).

### Print

See [Printing](system-windows.md#printing).

## Limits

- The window for files has no columns view. For an app on X11, or one that does
  not say which window asks, it opens as a window of its own.
- A window that draws its own title bar cannot be dragged by it while the window
  for files is over it; drag the window for files and both move.
- The tags chosen in Save are set when the app writes the file; one that takes
  longer than nine seconds stays without them.
- Flatpak itself has not been run on Malaysia; only a small client behind its
  security context was. See [ROADMAP.md](../ROADMAP.md#not-verified).
- None of Malaysia's own portals serves ScreenCast or RemoteDesktop, which apps
  use to share the screen or to be controlled from afar.
