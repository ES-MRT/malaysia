# Configuration files

Every setting of the desktop, by file and key: what it takes and what it starts
as. [Settings](settings.md) writes these files for you; this page is for doing it
by hand or from a script.

## Use it

### Change a setting by hand

1. Open `~/.config/malaysia/<domain>.domain` in a text editor. It is a TOML
   file: `key = value`, one on each line.
2. Change or add a key and save. It applies at once, unless a table says
   otherwise.
3. To go back to the default, delete the line.

- A missing file or key takes its default.
- A value that does not parse, or is not a number where one is due, falls back
  alone to its default. A number outside its range goes to the nearest limit.
- A key written `a.b` is the key `b` of the table `[a]`.

### Change a setting from the terminal

`malaysia-prefsd` follows macOS's `defaults`:

```sh
malaysia-prefsd domains
malaysia-prefsd read [domain [key]]
malaysia-prefsd write dock autohide true
malaysia-prefsd delete dock autohide
```

A script should use it and not edit the file, since it writes safely while
other programs do the same.

## Domains

### `accessibility`

| Key | Values | Default |
|---|---|---|
| `shake-to-locate` | `true`, `false`: the pointer grows while shaken | `true` |
| `pointer-size` | 1 to 4 | `1` |
| `pointer-outline-color`, `pointer-fill-color` | `[r, g, b]` | `[1, 1, 1]`, `[0, 0, 0]` |
| `invert-colors`, `color-filters` | `true`, `false` | `false` |
| `color-filter` | `grayscale`, `red-green`, `green-red`, `blue-yellow`, `color-tint` | `grayscale` |
| `color-tint` | `[r, g, b]` | `[1, 0, 0]` |
| `color-filter-intensity`, `display-contrast` | 0.15 to 1; 1 to 2 | `1`, `1` |
| `zoom-scroll` | `true`, `false`: Control and the wheel zoom the screen | `false` |
| `zoom-minimum`, `zoom-maximum` | 1 to 20 times | `1`, `10` |
| `sticky-keys` | `true`, `false`: a tapped modifier stays down until the next key | `false` |
| `sticky-keys-shortcut` | `true`, `false`: five presses of Shift turn `sticky-keys` on or off, never while locked | `false` |
| `sticky-keys-display` | `true`, `false`: show the keys held down | `true` |
| `slow-keys`, `slow-keys-delay` | `true`, `false`; 0.1 to 2 seconds | `false`, `0.25` |
| `mouse-keys` | `true`, `false`: the number pad and some letters move the pointer | `false` |
| `mouse-keys-shortcut` | `true`, `false`: five presses of Option turn `mouse-keys` on or off, never while locked | `false` |
| `mouse-keys-delay`, `mouse-keys-speed` | 0.1 to 2 seconds; 100 to 3000 points a second | `0.5`, `1000` |
| `shortcut-features` | a list of `zoom`, `invert-colors`, `color-filters`, `increase-contrast`, `reduce-transparency`, `reduce-motion`, `sticky-keys`, `slow-keys` and `mouse-keys`: what the accessibility shortcut turns on and off | all |

[Accessibility](accessibility.md) says what each one does. The zoom shortcuts are
in `keyboard`, and contrast, motion and text size in `appearance`. A pointer,
invert, contrast or filter key missing here is read from its old snake_case name
in `appearance`.

### `appearance`

| Key | Values | Default |
|---|---|---|
| `color_scheme` | `light`, `dark`; `dark_tint` reads as `dark` with `dark_tint` on | `light` |
| `dark_tint` | `true`, `false`: dark is Dark Tint, kept while light is shown | `false` |
| `automatic_scheme`, `automatic_dark_from`, `automatic_dark_until` | `true`, `false`; hours from 0 to 23, followed within a minute | `false`, `19`, `7` |
| `accent_color` | `[r, g, b]` | unset: Multicolor |
| `highlight_color` | `[r, g, b]` | unset: the accent's |
| `wallpaper_accent` | `true`, `false` | `false` |
| `reduced_motion` | `true`, `false`: springs land at once and a wallpaper video pauses | `false` |
| `contrast` | `true`, `false`: Increase Contrast, which also reduces transparency | `false` |
| `reduce_transparency` | `true`, `false` | `false` |
| `differentiate_without_color`, `show_borders`, `prefer_non_blinking_cursor` | `true`, `false` | `false` |
| `text_size` | `1.0`, `1.15`, `1.3`, `1.5`, `1.75` or `2.0`; the nearest is used | `1.0` |
| `text_sizes.barrierkit` | a text size for BarrierKit's apps alone | unset: `text_size` |
| `wallpaper_tinting`, `wallpaper_tinting_in_light` | `true`, `false`: windows take the wallpaper's color; also in light | `true`, `false` |
| `tint_strength` | `subtle`, `normal`, `strong`, `intense` | `normal` |
| `tint_parts` | a list of `sidebars`, `window`, `groups`, `controls`, `menus`, `bars`: what is tinted | all but `bars` |
| `window_color` | `neutral`, `accent` | `neutral` |
| `sidebar_icon_size` | `small`, `medium`, `large` | `medium` |
| `scroll_bars` | `automatic`, `when_scrolling`, `always` | `automatic` |
| `scroll_bar_click` | `next_page`, `clicked_spot` | `next_page` |
| `traffic_lights` | `standard`, `accent`, `wallpaper` | `standard` |
| `button_layout` | GNOME's `button-layout`: which window buttons show and on which side, for the compositor's title bar and for GTK, libadwaita and Qt | `close,minimize,maximize:` |
| `icon_style` | `default`, `dark`, `clear`, `tinted` | `default` |
| `icon_tone` | `light`, `dark`, `automatic`: for every style but `default` | `automatic` |
| `icon_color` | `[r, g, b]`: Settings' Folder color, for folders and `tinted` icons | unset: the icon theme's folders, and the accent for icons |
| `mac_key_labels` | `true`, `false`: menus show ⌃ ⌥ ⇧ ⌘; the desktop writes it from the keyboard in use | `false` |
| `NSGlassTintAmount` | `0` clear to `1` tinted: app glass, alerts, the Dock, menus and popovers; `liquid_glass_tint` is read while it is missing | `0.5` |

BarrierKit reads this domain in every app, so its keys keep the kit's
snake_case. A hand edit that breaks the file keeps the last good values.

### `control-center`

| Key | Values | Default |
|---|---|---|
| `modules` | tables of `control`, `size` (`small` 1×1, `medium` 2×1, `large` 2×2, `wide` 4×1 cells) and an optional `cell`, `[column, row]` | macOS 27's: Wi‑Fi, Now Playing, Bluetooth, AirDrop, Stage Manager, Screen Mirroring, Dark Mode, Dock hiding, Focus, Display, Sound |
| `pages` | Control Center's further pages, each a list shaped as `modules` | `[]` |

### `displays`

| Key | Values | Default |
|---|---|---|
| `refresh` | a table of monitor to `variable`, `variable-full-screen` or a rate in millihertz | `variable` when offered, else the fastest rate |
| `mode`, `rotation` | tables of monitor to `[width, height]` in pixels, and to `0`, `90`, `180` or `270` degrees | the monitor's own, `0` |
| `color-profile` | a table of monitor to `srgb`, `display` (its own), `display-p3`, `adobe-rgb` or the path of an ICC file | `srgb` |
| `color-range`, `color-depth` | tables of monitor to `automatic`, `full` or `limited`, and to `0` (the driver's), `8` or `10` bits | `automatic`, `0` |
| `saturation` | a table of monitor to 0 gray to 2 twice the color | `1` |
| `temperature` | a table of monitor to -1 cooler to 1 warmer | `0` |
| `hdr`, `sdr-brightness` | tables of monitor to `true`, `false` or `automatic` (on while what fills the display has it), and to the nits of white in what is not HDR, 80 to 500 | `false`, `203` |
| `image-fit` | a table of monitor to `automatic` (the driver's), `fill`, `aspect` or `center` | `automatic` |
| `resolutions-as-list` | `true`, `false`: Settings lists every resolution instead of a few sizes | `false` |
| `scale` | a table of monitor to a scale such as `1.25` | mutter's rule with KWin's floor at 1.2; nested, the host's |
| `layout` | a table of setup to `main` (a monitor), `at` (a table of monitor to `[x, y]` in logical pixels) and `mirror` (a table of monitor to the one it copies) | the main display at the top left, the others to its right |
| `night-shift.scheduled`, `night-shift.from`, `night-shift.to` | `true`, `false`; minutes of the day | `false`, `1320`, `420` |
| `night-shift.sunset-to-sunrise` | `true`, `false`: the schedule follows the sun in the time zone's city instead of `from` and `to` | `false` |
| `night-shift.warmth` | 0 less warm to 1 more warm | `0.5` |
| `night-shift.manual-on`, `night-shift.manual-until` | Night Shift turned on or off by hand, and when that ends, in seconds since 1970; the desktop keeps them | `false`, `0` |

The compositor publishes what each display offers in
`$XDG_RUNTIME_DIR/malaysia/displays.toml`.
[Displays](displays.md#how-it-is-stored) says how monitors and setups are named.

### `dock`

| Key | Values | Default |
|---|---|---|
| `persistent-apps` | desktop entry ids, in order | `["org.malaysia.Fushi", "org.malaysia.Apps", "foot", "org.malaysia.Settings"]` |
| `persistent-others` | folders shown before the Trash, in order: `path` (`~/` for home), `sort` (`added`, `name`, `modified`, `created`, `kind`), `display-as` (`stack`, `folder`), `view` (`automatic`, `fan`, `grid`, `list`) | `~/Downloads`, `added`, `stack`, `automatic` |
| `recent-apps` | desktop entry ids; the Dock writes it | `[]` |
| `switch-on-activate` | `true`, `false`: activating an app shows the Desktop that holds its window | `true` |
| `mru-spaces` | `true`, `false`: that Desktop first moves beside the current one | `true` |
| `separate-spaces` | `true`, `false`: each display switches Desktops and full-screen Spaces on its own; off, all displays move together | `true` |
| `top-window-drag` | `true`, `false`: a window held at the top edge opens Expansion | `true` |
| `tile-by-edge-drag`, `tile-by-menu-bar-drag` | `true`, `false`: a window dragged to a side edge or a corner tiles, one dragged to the menu bar fills the screen | `true` |
| `tile-by-option-drag` | `true`, `false`: with Alt held, a window tiles before it reaches the edge | `true` |
| `tilesize` | 16 to 128 points | `64` |
| `magnification`, `largesize` | `true`, `false`; 16 to 128 points | `false`, `128` |
| `orientation` | `left`, `bottom`, `right` | `bottom` |
| `mineffect` | `genie`, `scale`, `suck` | `genie` |
| `action-on-double-click` | `zoom`, `minimize`, `none`: what a double click on a title bar does | `zoom` |
| `minimize-to-application` | `true`, `false` | `false` |
| `autohide`, `autohide-delay`, `autohide-time-modifier` | `true`, `false`; seconds; seconds of the slide, 0.5 is 280 ms | `false`, `0.2`, `0.5` |
| `launchanim`, `show-process-indicators`, `show-recents` | `true`, `false` | `true` |

### `energy`

| Key | Values | Default |
|---|---|---|
| `low-power-mode` | `never`, `always`, `on-battery`, `on-adapter` | `never` |
| `high-power-mode` | `never`, `always`, `on-battery`, `on-adapter`: when High Power is on; `low-power-mode` comes first | `never` |
| `prevent-sleep-on-adapter` | `true`, `false`: `false` sleeps a minute after the display turns off, as on battery | `true` |
| `dim-on-battery` | `true`, `false` | `true` |
| `profile-before-low-power` | the power profile to restore when Low Power Mode or High Power ends; the desktop keeps it | none |
| `brightness-before-battery`, `charging-to-full` | the brightness to restore on the adapter, and whether the charge limit is lifted until the battery is full; the desktop keeps them | none, `false` |

### `expansion`

[Expansion](windows.md#see-everything-expansion)'s own look.

| Key | Values | Default |
|---|---|---|
| `domains` | `horizontal`, `vertical`: domains are beside each other, or one under another | `horizontal` |
| `color`, `custom-color`, `background`, `transparency` | as in [`screen-frame`](#screen-frame), for the bar with the domains | `automatic`, unset, `blurred`, `0` |

### `focus`

| Key | Values | Default |
|---|---|---|
| `manual`, `manual-until` | the Focus turned on by hand and when it ends, in seconds since 1970; the desktop keeps them | none |
| `modes.<focus>` | for `do-not-disturb`, `sleep`, `work` or `personal`: `apps`; `silences` (`apps` are the silenced ones instead of the allowed ones); `urgent`; `schedules`, tables of `on`, `from` and `to` (minutes of the day) and `days` from Sunday | none, `false`, `true`, one that is off, from 9:00 to 17:00 every day |

### `game-mode`

| Key | Values | Default |
|---|---|---|
| `mode` | `automatic`, `on`, `off` | `automatic` |
| `performance-profile`, `silence-notifications`, `pause-indexing` | `true`, `false` | `true` |
| `overlay` | `none`, `frames`, `card`, `chosen`: what is written over the game | `none` |
| `overlay-frames`, `overlay-lows`, `overlay-card`, `overlay-processor`, `overlay-memory` | `true`, `false`: the figures of `chosen` | `true` |
| `frame-limit` | the most frames per second, `0` for no limit | `0` |
| `battery-frame-limit` | the most without power, when it is lower than the limit of the game; `0` adds none | `0` |
| `background-frame-limit` | the most while another window is in front, `0` for no limit | `0` |
| `scaling` | `none`, `whole`, `sharp`: how a game smaller than the display is enlarged | `none` |
| `instant-replay` | `true`, `false`: keep the last seconds of the game | `false` |
| `replay-seconds` | how many seconds it keeps, `5` to `120` | `30` |
| `graphics-card` | `automatic`, or the PCI address of the [card that runs the games](graphics.md#choose-the-card-for-games) | `automatic` |
| `fast-response` | `true`, `false`: show each frame of a game as soon as it is ready; it changes nothing until a display [offers it](settings/game-mode.md#frames) | `false` |
| `tell-television` | `true`, `false`: marks the signal as a game while one plays | `false` |
| `games.<id>` | `name`, `icon`, `on`, `frame-limit`, `vertical-sync` (`automatic`, `on`, `off`), `sharpness` (`none`, `medium`, `high`), `scaling` and `graphics-card` (as above, or `general`), `hdr` (`true`, `false`, or `automatic` for the display's); the desktop adds each game | `on` `true`, `hdr` `automatic`, the rest as in Game Mode |
| `active`, `silenced` | whether it is on now, and whether it silenced notifications; the desktop keeps them | `false` |

### `haibara`

| Key | Values | Default |
|---|---|---|
| `excluded` | absolute folders never indexed; a change rebuilds the index | `[]` |
| `paused` | `true`, `false`: no crawl, live changes still apply | `false` |
| `apps`, `calculator`, `files`, `folders`, `actions`, `system-settings` | `true`, `false`: the results Haibara shows | `true` |
| `apps-view` | `grid`, `list`: how the Apps view shows the apps | `grid` |

### `internet-accounts`

| Key | Values | Default |
|---|---|---|
| `space-notice` | `true`, `false`: notify when an account with files has less than a tenth of its space free | `true` |

### `keyboard`

Its keys, values and defaults are in [Change Keyboard settings](settings/keyboard.md#how-it-is-built).

### `lock-screen`

| Key | Values | Default |
|---|---|---|
| `idle-timeout-seconds` | seconds without input before the screen locks, `0` never; read while `password-delay-seconds` is unset | `600` |
| `password-delay-seconds` | seconds from the display turning off to the lock, `-1` never; a display that never turns off never locks | unset |
| `display-sleep-battery-seconds` | `display-sleep-seconds` on battery | the same |
| `show-user`, `show-message`, `message`, `show-power-buttons` | what the lock screen shows | `true`, `false`, empty, `false` |
| `show-large-clock`, `clock-typeface`, `clock-weight` | the date and the [large clock](lock-and-login.md#change-the-large-clock): `true`, `false`; `soft`, `rounded`, `stencil`, `serif`, `slab`, `rail`; `1` to `1000` | `true`, `soft`, `700` |
| `display-sleep-seconds` | seconds without input before the display turns off, `0` never; directly on a display | `600` |
| `customized` | `true`, `false`: the lock screen follows `custom` | `false` |
| `custom` | the table that [Edit on Screen…](lock-and-login.md#make-it-yours) writes, with the keys below | none |

| Key of `custom` | Values | Default |
|---|---|---|
| `clock-font` | a font family that has every digit, in place of `clock-typeface` | unset |
| `clock-stretch`, `clock-size` | `1` to `2.5`, only with `soft`, `rounded` and `stencil`; `0.7` to `1.5` | `1`, `1` |
| `clock-solid`, `clock-color` | `true`, `false`; `[red, green, blue]` | `false`, unset |
| `clock-side`, `clock-at` | `left`, `center`, `right`; `[x, y]` in points: its middle and its top, over `clock-side` | `center`, unset |
| `date`, `beside-date` | `short`, `full`, `hidden`; `nothing`, `forecast`, `batteries`, `up-next` | `short`, `nothing` |
| `user-size`, `user-at` | `0.7` to `2`; `[x, y]` as in `clock-at` | `1`, unset |
| `center-notifications`, `hide-personal` | `true`, `false` | `false` |
| `row`, `row-at-foot` | up to four places of widgets, each `{kind, size: circle or rectangle}`; `true`, `false` | `[]`, `false` |
| `loose`, `desktop-widgets` | widgets as in [`widgets`](#widgets), each with its `at`; `true`, `false`: show the desktop's too | `[]`, `false` |
| `widget-style` | `{look: light, dark, clear or tinted, tone: light, dark or automatic, color}` | unset: Appearance's |
| `song`, `song-at`, `song-vinyl`, `song-tints` | `hidden`, `top-right`, `center`; `[x, y]`; `true`, `false`; `true`, `false`: the open song colors the wallpaper | `hidden`, unset, `false`, `true` |
| `displays."ID"` | `like-main`, `over-song`, `clock`, `wallpaper`, `player`, `continued` | `like-main` |
| `player` | `spread`, `vinyl`, `wide-waveform`, `tinted` and the `pieces` moved by hand | together, artwork, small, tinted |

### `logs`

| Key | Values | Default |
|---|---|---|
| `keep` | `true`, `false`: [Malaysia keeps its logs](graphics.md#keep-malaysias-logs) | `false` |
| `since` | When Settings turned them on, in seconds since 1970 | `0` |

### `menubar`

| Key | Values | Default |
|---|---|---|
| `wifi`, `tiling`, `stage-manager`; `battery`, `haibara`, `wallpaper` | `true`, `false` | `false`; `true` |
| `bluetooth`, `vpn`, `graphics`, `keyboard-brightness`, `fast-user-switching`, `battery-percentage` | `true`, `false` | `false` |
| `graphics-card` | `busiest`, or the PCI address of the card that Graphics shows | `busiest` |
| `focus`, `display`, `sound`, `now-playing`, `timer` | `when-active`, `always`, `never` | `when-active` |
| `fast-user-switching-shows` | `full-name`, `account-name`, `icon` | `full-name` |
| `clock-day-of-week`, `clock-date`, `clock-am-pm`, `clock-24-hour` | `true`, `false` | `true`, `true`, `true`, `false` |
| `recent-items` | 0 to 50: the apps, documents and servers each part of Recent Items shows | `10` |
| `large-text` | `true`, `false`: the menus' titles and the clock at 15 points (Settings › Accessibility › Display › Menu bar size) | `false` |

### `mouse` and `trackpad`

Both:

| Key | Values | Default |
|---|---|---|
| `tracking-speed`, `scroll-speed` | -1 to 1; 0.25 to 1.75 | `0`, `1` |

`mouse`:

| Key | Values | Default |
|---|---|---|
| `natural-scrolling`, `acceleration` | `true`, `false` | `false`, `true` |
| `secondary-click` | `right`, `left`: the button that opens menus | `right` |

`trackpad`:

| Key | Values | Default |
|---|---|---|
| `swipe-between-desktops`, `mission-control` | `off`, `three`, `four` fingers | `three` |
| `tap-to-click`, `natural-scrolling` | `true`, `false`; directly on a display | `true` |
| `secondary-click` | `two-fingers`, `bottom-right-corner` | `two-fingers` |

### `notifications`

| Key | Values | Default |
|---|---|---|
| `previews` | `always`, `when-unlocked`, `never` | `when-unlocked` |
| `lock-screen` | `true`, `false`: notifications show while the screen is locked | `true` |
| `apps.<id>` | `name` and `icon`, which the desktop writes; `allow`, `desktop`, `center`, `lock-screen`, `urgent`, `badge`, `sound`; `style` (`temporary`, `persistent`); `previews` (`default` or as above); `grouping` (`automatic`, `off`) | the switches `true`, `temporary`, `default`, `automatic` |

### `other-desktops`

| Key | Values | Default |
|---|---|---|
| `firefox-traffic-lights` | `true`, `false`: prefsd adds the traffic lights to each Firefox profile, and takes away what it added when it is `false` | `false` |
| `firefox-global-menu` | `true`, `false`: prefsd turns on Firefox's global menu in each Firefox profile, and takes away what it added when it is `false` | `false` |
| `own-themes` | `true`, `false`: GTK and Qt apps take the themes below instead of Malaysia's tinted ones, and GTK 3 apps lose the traffic lights, which only Malaysia-Live-A/B draw | `false` |
| `icon-pack` | an icon theme GTK and Qt share; empty gives GTK Adwaita and Qt Breeze | empty |
| `gtk3-theme`, `qt-style`, `qt-palette`, `qt-icons` | with `own-themes`: the GTK 3 theme, the Qt style, a Qt color scheme file (`[ColorScheme]` with `active_colors`, `inactive_colors` and `disabled_colors`) and Qt's icon theme; empty is Adwaita, Fusion, the style's palette and Breeze | empty |

### `person`

| Key | Values | Default |
|---|---|---|
| `address` | `feminine`, `masculine`, `neutral`: how Malaysia speaks to you, in Spanish | `neutral` |
| `age-range` | `child`, `teen`, `adult`, `not-set`; nothing reads it yet | `not-set` |

The tools AI apps use leave this domain out.

### `printing`

| Key | Values | Default |
|---|---|---|
| `last-printer`, `last-used`, `presets` | the print dialog writes them: the queue used last, its settings and the saved presets by name | empty |
| `show-sidebar`, `show-everyones-jobs`, `show-completed-jobs` | `true`, `false`: what [Print Center](settings/printers-and-scanners.md#change-what-print-center-shows) shows | `false` |
| `show-printer-icons` | `true`, `false`: the drawings of its sidebar | `true` |
| `job-rows` | `large`, `compact`: its rows | `large` |

`last-used` and each preset hold `copies`, `color`, `sides`, `paper`,
`paper-type`, `tray`, `quality`, `pages-per-sheet`, `direction`, `border`,
`reverse-orientation`, `mirror`, `collate`, `sheets`, `reverse`, `fit`, `cover`,
`bin` and `finishing`.

### `privacy`

| Key | Values | Default |
|---|---|---|
| `location-services` | `true`, `false` | `false` |
| `agent-control` | `true`, `false`: AI apps may use the apps' tools | `false` |
| `agent-changes-without-asking` | `true`, `false`: tools that may destroy run without the alert | `false` |
| `agent-apps.<id>` | `name`, `icon`, `comment` (its `.desktop` entry's); `allowed`. `malaysia-mcp` adds an app the first time it lists its tools | `allowed` `false` |
| `input-control-apps` | the programs that may move the pointer and type for an AI app | `[]` |

### `screen-frame`

| Key | Values | Default |
|---|---|---|
| `shown` | `true`, `false`: a frame with round inner corners goes around each display | `false` |
| `dock` | `part-of-frame`, `independent`: the Dock joins the frame, or keeps its own glass a little further in | `part-of-frame` |
| `color` | `automatic` (a neutral gray), `light`, `dark`, `accent`, `wallpaper`, `custom` | `automatic` |
| `custom-color` | `[r, g, b]`, for `custom`; unset: the accent's | unset |
| `background` | `blurred`, `solid` | `blurred` |
| `transparency` | `0`–`0.9`, for `solid`: how much of what is behind shows through | `0` |

### `screen-time`

| Key | Values | Default |
|---|---|---|
| `app-activity` | `true`, `false`: record which app is in front, for seven days, in `screen-time.toml` of the data folder | `false` |
| `limits` | a table from an app's id to its minutes a day | none |
| `downtime`, `downtime-from`, `downtime-to` | `true`, `false`; minutes of the day | `false`, `1320`, `420` |
| `always-allowed` | app ids that downtime leaves out | `[]` |

### `screenshot`

| Key | Values | Default |
|---|---|---|
| `location` | `desktop`, `documents`, `clipboard` (screenshots only) or the path of a folder | `desktop` |
| `timer` | `0`, `5` or `10` seconds before a capture or a recording | `0` |
| `floating-thumbnail`, `remember-selection` | `true`, `false` | `true` |
| `show-pointer`, `microphone` | `true`, `false` | `false` |
| `mode`, `selection` | what the toolbar did last and the portion selected, `[x, y, width, height]`; the toolbar keeps them | `screen`, none |

### `software-update`

| Key | Values | Default |
|---|---|---|
| `check` | `true`, `false`: look for updates when Software Update opens | `true` |
| `download` | `true`, `false`: prepare an update as soon as it is found, without installing it | `false` |
| `flatpaks` | `true`, `false`: update the Flatpak apps once a day, except on a metered network | `false` |
| `flake` | the folder of the NixOS configuration, with an optional `#name`: `/home/ana/nixos#laptop`. Only by hand | empty: `/etc/nixos` |

### `sound`

| Key | Values | Default |
|---|---|---|
| `alert-sound` | a sound of an installed sound theme | `bell` |
| `effects-output` | the device alerts play on | the selected output |
| `alert-volume` | 0 to 1 | `1` |
| `interface-sounds`, `volume-feedback` | `true`, `false` | `true`, `false` |
| `enhancements.enabled` | `true`, `false` | `false` |
| `enhancements.preset` | `flat`, `bass`, `voice`, `cinema`, `night`, `custom` | `flat` |
| `enhancements.bass`, `enhancements.treble` | −12 to 12, in dB | `0` |
| `enhancements.preamp` | the preamp of the `custom` preset, −12 to 12, in dB | `0` |
| `enhancements.equalizer` | the filters of the `custom` preset, at most 64: tables of `type` (`peaking`, `low-shelf`, `high-shelf`), `frequency` (20 to 20000 Hz), `gain` (−12 to 12 dB) and `q` (0.1 to 10) | ten flat `peaking` bands |
| `enhancements.boost`, `enhancements.clarity`, `enhancements.ambience` | 0 to 150, 0 to 100 and 0 to 100, in percent | `100`, `0`, `0` |
| `enhancements.night`, `enhancements.surround` | `true`, `false` | `false` |

### `stage-manager`

[Stage Manager](stage-manager.md#choose-how-it-works) says what each one does.

| Key | Values | Default |
|---|---|---|
| `enabled` | `true`, `false` | `false` |
| `welcomed` | `true`, `false`: it was turned on once, so the welcome window does not open again | `false` |
| `recent-apps`, `widgets` | `true`, `false` | `true` |
| `desktop-items` | `true`, `false` | `false` |
| `app-windows` | `all-at-once`, `one-at-a-time` | `all-at-once` |
| `wallpaper-click` | `always`, `only-in-stage-manager`: when a click on the wallpaper shows the desktop | `always` |

### `tiling`

A domain is one Desktop on one display.

| Key | Values | Default |
|---|---|---|
| `automatic` | `true`, `false`: domains start with `layout`; off, they start as `floating` | `false` |
| `layout` | `main-and-stack`, `columns`, `grid`, `spiral`, `ribbon`, `tabs`, `floating-tabs`, `one-at-a-time` | `main-and-stack` |
| `main-width` | 0.3 to 0.75 of the width, in `main-and-stack` and `tabs` | `0.55` |
| `main-beside-tabs` | `true`, `false`: in `tabs`, a main window stays beside them | `true` |
| `new-windows` | `at-the-end`, `as-main`, `after-active` | `at-the-end` |
| `chosen-by` | `general`, `individual`, `rules`: who chooses a domain's layout | `individual` |
| `own-layouts` | with `individual`, the domains with a layout of their own: `display` (its id), `desktop` (its number) and `layout`, also `floating`; the desktop keeps it as domains move | `[]` |
| `rules` | with `rules`, the same three; without `display` or `desktop` a rule covers them all, and the most precise one wins | `[]` |
| `window-gap`, `edge-gap` | 0 to 40 points between windows, and to the edges, the frame included | `10`, `18` |
| `lone-window-without-gaps` | `true`, `false` | `true` |
| `border`, `border-width`, `border-color` | `true`, `false`; 1 to 8 points; `[r, g, b]`, unset: the accent's | `true`, `3`, unset |
| `dim-inactive`, `focus-follows-pointer` | `true`, `false` | `false` |
| `title-bars`, `window-buttons` | `true`, `false`: tiled windows keep the title bar that Malaysia draws; the windows of a domain that tiles, loose ones too, keep their buttons | `true` |
| `tab-bar` | `above`, `below` | `above` |
| `tab-buttons` | `fixed` (at the left end of the bar, for the group), `active-tab` (for its window) | `fixed` |
| `apps` | rules for one app, each with `app`, its id or the program or file of its command, and any of `loose` (it never tiles), `border`, `border-color`, `window-buttons` and `title-bar`; what is missing is as in the others | Settings, `org.gnome.Calculator` and `org.kde.kcalc`, `loose` |

### `wallpaper`

[Wallpaper](wallpaper.md) says what each kind shows.

| Key | Values | Default |
|---|---|---|
| `picture` | the path of a picture, a video or a `.frag` file | unset |
| `color` | `[red, green, blue]`, 0 to 255; shown instead of `picture` | unset |
| `fluid-ink.shown` | `true`, `false`: Fluid Ink shows instead of both | `false` |
| `fluid-ink.palette` | `seven-to-three`, `nanami`, `black-flash`, `lagoon`, `ember`, `orchard`, `dusk`, `custom` | `seven-to-three` |
| `fluid-ink.inks`, `fluid-ink.background` | the `custom` palette: one to six `[red, green, blue]` colors (more are dropped, none shows Lagoon), and one color that takes the place of the paper when it is light and of the night when it is dark | none |
| `fluid-ink.appearance` | `automatic`, `light`, `dark`: paper or glow; a custom background decides on its own | `automatic` |
| `fluid-ink.same-colors` | `true`, `false`: every display has the same palette | `true` |
| `fluid-ink.displays."ID"` | with `same-colors` off, the `palette`, `inks` and `background` of one display, by its identity | none |
| `fluid-ink.speed` | 0.25 to 2 | `1` |
| `fluid-ink.swirl`, `fluid-ink.amount`, `fluid-ink.lasting` | 0 to 1 | `0.5` |
| `fluid-ink.follows-pointer` | `true`, `false` | `false` |
| `fluid-ink.detail` | `automatic`, `low`, `medium`, `high` | `automatic` |
| `fluid-ink.flow` | `continuous`, `separate`, `same` | `continuous` |
| `fluid-ink.crossing` | `blend`, `carry`, `cut` | `blend` |
| `fluid-ink.blend-width` | 0 to 1 | `0.5` |
| `fluid-ink.behind-gap` | `true`, `false` | `false` |
| `fluid-ink.gap` | 0 to 1 | `0.3` |
| `fluid-ink.now` | `drop`, `clear`; the wallpaper removes it | unset |
| `solar-system.shown` | `true`, `false`: the Solar System shows instead of all of them | `false` |
| `solar-system.place` | `whole-system`, `sun`, `mercury`, `venus`, `earth`, `mars`, `jupiter`, `saturn`, `uranus`, `neptune`, `moon`, `from-the-moon`, `asteroid-belt` | `whole-system` |
| `solar-system.displays."ID"` | what one display has of its own, by its identity: `place`, `camera`, `turn`, `tilt`, `zoom` and `flown`, or `palette`, `sky`, `dots`, `orbits`, `orbit-color`, `orbit-colors`, `names` and `craft` | none |
| `solar-system.palette` | `space`, `bone`, `ember`, `harbor`, `phosphor`, `custom` | `space` |
| `solar-system.sky`, `solar-system.dots` | the two inks of the `custom` palette, each `[red, green, blue]` | those of `bone` |
| `solar-system.camera` | `still`, `drift`, `orbit`, `free` | `drift` |
| `solar-system.turn`, `solar-system.tilt` | −3.2 to 3.2 and −1.5 to 1.5, in radians | `0` |
| `solar-system.zoom` | −2 to 3; each step is twice as close | `0` |
| `solar-system.flown` | how far the `free` camera is from its place, `[right, up, ahead]`, in times the usual distance; a new place puts it back | `[0, 0, 0]` |
| `solar-system.orbits` | `multicolor`, `white`, `single`, `custom`, `hidden` | `hidden` |
| `solar-system.orbit-color` | the color of the `single` orbits, `[red, green, blue]` | white |
| `solar-system.orbit-colors` | the `custom` orbits from Mercury to Neptune, each `[red, green, blue]` | `[]` |
| `solar-system.names` | `always`, `hover`, `hidden` | `hover` |
| `solar-system.speed` | `0`, `0.25`, `0.5`, `1`, `2`, `5`, `10`, `20` | `1` |
| `solar-system.craft`, `solar-system.events`, `solar-system.notices` | `true`, `false` | `true` |
| `solar-system.natural` | `true`, `false`: only comets, novas, lightning, flares, probes, constellations and eclipses | `true` |
| `solar-system.often` | `few`, `normal`, `many` | `normal` |
| `solar-system.lasting` | `half`, `normal`, `double`, `quadruple` | `normal` |
| `solar-system.event-options.EVENT` | what one event has of its own, such as `comet`: `on` (`true`, `false`), `often` and `lasting` | none |
| `solar-system.scenes` | `everywhere`, `from-each-place`, `main-display` | `everywhere` |
| `solar-system.explore` | `true` covers the desktop to move the camera; the wallpaper removes it | unset |
| `solar-system.now` | an event to play, such as `comet` or `solar-eclipse`; the wallpaper removes it | unset |
| `appearance` | `automatic`, `light`, `dark`: which picture of a light and dark wallpaper shows | `automatic` |
| `scale` | `fill`, `fit`, `stretch`, `center`, `custom` | `fill` |
| `crop` | with `custom`, the part of the picture shown, as `[x, y, width, height]` fractions | unset |
| `paused` | `true`, `false`: what moves is held still | unset: `true` for Fluid Ink and the Solar System with no `shader` over them, `false` for the rest |
| `shader` | what is drawn over the wallpaper: `none`, `snow`, `rain`, `black-hole`, `sun` or the path of a [shader](shaders.md) | `none` |
| `snow.detail` | `automatic`, `low`, `medium`, `high` | `automatic` |
| `snow.weather` | `changing`, `flurries`, `snowfall`, `storm` | `changing` |
| `snow.changes` | how often a changing weather goes on: `calm`, `normal`, `quick` | `normal` |
| `snow.least-amount` | 0 to 1, the fewest flakes | `0` |
| `snow.amount`, `snow.wind` | 0 to 1; `amount` is the most flakes | `0.5` |
| `snow.kind` | `dry`, `normal`, `wet` | `normal` |
| `snow.melting` | `fast`, `slow`, `never` | `slow` |
| `snow.settles`, `snow.with-windows`, `snow.follows-pointer` | `true`, `false` | `true` |
| `rain.detail` | `automatic`, `low`, `medium`, `high` | `automatic` |
| `rain.weather` | `changing`, `drizzle`, `steady`, `downpour` | `changing` |
| `rain.amount`, `rain.size`, `rain.fall`, `rain.wind`, `rain.drying` | 0 to 1; a `size` of 0 is half as wide and 1 twice as wide | `0.5` |
| `rain.fog` | 0 to 1 | `0.6` |
| `rain.settles`, `rain.runs-down-sides`, `rain.follows-pointer` | `true`, `false` | `true` |
| `rain.over-windows` | `true`, `false` | `false` |
| `black-hole.weather` | the effect drawn in front of the black hole: `none`, `snow`, `rain` | `none` |
| `black-hole.behind` | `wallpaper`, `stars`, `full-sky`, `vortex`, `black` | `wallpaper` |
| `black-hole.light` | the gas, `[red, green, blue]`, 0 to 255 | unset: the color of the wallpaper, or `[255, 204, 153]` when it has none or is not seen |
| `black-hole.size`, `black-hole.density`, `black-hole.bend` | 0 to 1 | `0.5`, `0.5`, `0.6` |
| `black-hole.tilt` | 0 from below, 0.5 level with the disc, 1 from above | `0.525` |
| `black-hole.disc-shown` | `true`, `false` | `true` |
| `black-hole.disc`, `black-hole.brightness` | 0 to 1 | `0.64`, `0.5` |
| `black-hole.beamed` | `true`, `false`: the side that comes closer is brighter | `false` |
| `black-hole.living`, `black-hole.unstable`, `black-hole.grain` | how much the rings move, the light flickers and the gas breaks into chunks, 0 to 1 | `0.7`, `0`, `0` |
| `black-hole.path` | `still`, `wander`, `stay-on-screen`, `bounce` | `still` |
| `black-hole.speed` | of the path, 0 to 1 | `0.4` |
| `black-hole.place` | its middle, `[across, down]` from the top left, 0 to 1; of all the displays together with `spread = "together"` | `[0.5, 0.47]` |
| `black-hole.holes` | when there are several, up to 99 tables of `id`, `place` and, for one with a look of its own, `own` with the keys above from `light` to `speed` | `[]` |
| `black-hole.spread` | `same`, `together`, `own` | `same` |
| `black-hole.displays."ID"` | with `spread = "own"`, the keys above from `behind` to `holes` for one display | none |
| `black-hole.hidden-on` | the displays without a hole, by their identity | `[]` |
| `black-hole.cinematic` | the black hole appears from a star that grows and bursts, instead of right away | `false` |
| `black-hole.now` | `birth` once to see it being born; the wallpaper removes it | unset |
| `shader-options.sun`, `shader-options."Name.frag"` | the [options](shaders.md#make-its-options-menu) chosen for the sun or for an added shader, by the name of each constant | none |
| `photos`, `folders` | the pictures and folders added in Settings, as paths | `[]` |
| `collections` | tables of `name`, `folders` and `images` | `[]` |
| `custom-colors` | the colors added in Settings, each `[red, green, blue]` | `[]` |
| `shuffle` | `photos`, `colors`, `folder:` and a path, or `collection:` and a name | unset |
| `shuffle-every` | `login`, `hourly`, `daily` | `daily` |
| `shuffled-at` | the time of the last pick; the wallpaper writes it | unset |
| `own-on-lock` | `true`, `false`: the lock screen shows [its own wallpaper](lock-and-login.md#give-it-a-wallpaper-of-its-own), kept in `lock` and in `lock.display."ID"` with the keys of the row below | `false` |
| `desktop.N`, `display."ID"`, `desktop-display.N."ID"` | `picture`, `color`, `fluid-ink`, `solar-system`, `appearance`, `scale`, `crop`, `paused`, `shader`, `snow`, `rain`, `black-hole`, `shader-options`, `shuffle`, `shuffle-every` and `shuffled-at` of [Desktop N, of one display, or of that display on Desktop N alone](wallpaper.md#give-a-display-its-own) | none |

The Solar System wins over everything. Without it, Fluid Ink shows when
`fluid-ink.shown` is on. Then `color` wins over `picture`. With none of them, the
[default wallpaper](wallpaper.md#what-it-shows-first) shows.

### `widgets`

| Key | Values | Default |
|---|---|---|
| `on-desktop` | `true`, `false` | `true` |
| `dim` | `automatically`, `always`, `never` | `automatically` |
| `notification-center` | a list of the tables below | none |
| `displays` | tables by display identity, each such a list with `at` | none |

| Key of one widget | Values |
|---|---|
| `kind` | `battery`, `calendar`, `date`, `clock`, `city`, `city-digital`, `world-clock`, `photos`, `album`, `forecast`, `daily-forecast`, `weather-details`, `sunrise-and-sunset`, `uv-index`, `next-hour-rain`, `air-quality`, `symbol`, `watchlist`, `news`, `podcasts`, `now-playing`, `top-albums`, `movies`, `up-next`, `events`, `reminders`, `note`, `notes`, `quick-note`, `contact`, `journal`, `reading-list`, `shortcuts`, `screen-time`, `tips` |
| `size` | `small`, `medium`, `large`, `extra-large` |
| `cities` | for a clock or a forecast, four time zones; a single city is the first |
| `source` | what it shows: a folder in Pictures, a file's name, a news site, or symbols joined by commas |

### `wifi`

| Key | Values | Default |
|---|---|---|
| `ask-to-join-networks` | `off`, `notify`, `ask` | `notify` |

[Be told about networks](network.md#be-told-about-networks) says what each does.

## Environment variables

| Variable | Effect |
|---|---|
| `WAYLAND_DISPLAY` | When set and no device is given, the compositor runs nested. |
| `DISPLAY` | The display of X11 apps. The compositor sets it; see below. |
| `MALAYSIA_CONFIG_DIR` | Moves the configuration folder. |
| `MALAYSIA_DATA_DIR` | Moves the data folder, `~/.local/share/malaysia` when unset. |
| `MALAYSIA_RUNTIME_DIR` | Moves `displays.toml`, `desktop`, `wallpaper.png`, `brightness`, `session-display` and `session.log`, the files the compositor, the wallpaper, the menu bar and `malaysia-session` write for the rest, from `$XDG_RUNTIME_DIR/malaysia`. |
| `XKB_DEFAULT_LAYOUT`, `XKB_DEFAULT_VARIANT` | Keyboard layout, for example `es`, and its variant. When the layout is unset, `malaysia-session` and `dev.sh` take localed's X11 layout. |
| `MALAYSIA_DISABLE_TRIPLE_BUFFERING` | When set, a display keeps one frame in flight even when rendering takes longer than a refresh. |
| `MALAYSIA_GPU_DRIVER` | The name of a DRM driver to treat the GPU as, for example `nvidia-drm` to try the NVIDIA path on another GPU. Not read when nested. |
| `RUST_LOG` | Log level per module, for example `smithay=debug`. While it is set, the logs are written even with [Keep Logs](graphics.md#keep-malaysias-logs) off. `malaysia_compositor::frames=debug` logs, once a second while frames are drawn, how many were drawn, their mean and longest render time and how many took a whole refresh or more. |
| `XDG_CURRENT_DESKTOP=malaysia:X-Malaysia` | Set by `malaysia-session`. `malaysia` makes xdg-desktop-portal read `malaysia-portals.conf`; `X-Malaysia` shows the entries marked `OnlyShowIn=X-Malaysia`. |
| `MALAYSIA_WALLPAPER` | The picture or video shown instead of the [default wallpaper](wallpaper.md#what-it-shows-first) while none is chosen in Settings. |
| `MALAYSIA_WALLPAPER_DESKTOP`, `MALAYSIA_WALLPAPER_DISPLAY`, `MALAYSIA_WALLPAPER_ON_LOCK` | Set by `malaysia-wallpaper` for the process that draws [the wallpaper of one Desktop, of one display or of the lock screen](wallpaper.md#one-display-or-desktop-alone). |
| `MALAYSIA_NESTED_SECOND_OUTPUT` | Adds a second display of that size, such as `1600x900`, when [nested](development.md#a-second-display). |
| `CUPS_SERVER` | The CUPS socket, or its host and port, to [print](system-windows.md#how-it-prints) to. |

For X11 apps the compositor claims the first free display (`/tmp/.X<n>-lock`)
and listens on `/tmp/.X11-unix/X<n>` and its abstract twin. It starts
`xwayland-satellite :<n>` on those sockets when the first X11 app connects, and
`malaysia-session` exports `DISPLAY`. Without `xwayland-satellite` in `PATH`
there are no X11 apps.

## How it is built

```mermaid
flowchart LR
  person["Settings, the menu bar,<br/>a script"] -->|"Write"| prefsd["malaysia-prefsd<br/>org.malaysia.Preferences1"]
  hand["Your text editor"] --> files["*.domain files"]
  prefsd --> files
  files -->|"inotify"| prefsd
  prefsd -->|"Changed(domain, keys)"| all["Compositor, shell,<br/>wallpaper, apps"]
  prefsd -->|"SettingChanged"| portal["GTK, Qt, browsers"]
  files -->|"read"| all
```

### Where each default lives

`crates/config/src` has one file for each domain, with its keys, defaults, ranges
and a sentence for each key. Settings, the compositor and the tools for AI apps
read those same tables, so they cannot disagree. `appearance` lives in
BarrierKit's `ctappearance`, because apps outside Malaysia read it too.

An AI app reads and changes settings through the same tables. It never sees
`privacy`, so it cannot give itself permission, and it cannot write the keys that
the desktop keeps nor the lock screen's times; see
[Tools for AI apps](ai-tools.md).

### Preferences service

`malaysia-prefsd` is the one writer of these files, as `cfprefsd` is on macOS.
With several writers, two programs that save at the same moment would lose one
of the changes. It owns `org.malaysia.Preferences1` on the session bus, at
`/org/malaysia/Preferences1`:

| Member | Does |
|---|---|
| `Read(domain) → s` | The domain's TOML text. |
| `Domains() → as` | The domains. |
| `Write(domain, key, value)` | `key` is a TOML key, dotted for a nested table (`'"night-shift".scheduled'`), and `value` a TOML value literal. |
| `Delete(domain, key)` | Removes the key. |
| `ShowWindowButtons(shown)` | The compositor publishes an empty `button-layout` with it while a browser fills the screen; nothing is written to a file. |
| `Changed(domain, keys)` | Signal: the top-level keys whose values changed, after a write or a hand edit, which it reads from inotify on the folder. |
| `Appearance` (`a{sv}`, with `PropertiesChanged`) | How the desktop looks now; see the next table. |

| Key of `Appearance` | Holds |
|---|---|
| `dark`, `accent` | Whether dark shows now; the accent as `#rrggbb`. |
| `tint_neutral`, `reduce_transparency`, `increase_contrast`, `reduce_motion` | The switches after every rule. |
| `domain` | The text of `appearance.domain`. |
| `dominant`, `bar_luma` | The wallpaper's main color, and its brightness under the menu bar. |

It is evaluated once, with `ctappearance`'s rules, and changes when the hour of
the automatic scheme turns. Apps in a sandbox may read, but `Write`, `Delete` and
`ShowWindowButtons` refuse them.

### How a write stays safe

- Writes go one at a time and one key each: a lock, a temporary file, `fsync` and
  `rename`. A power cut leaves the old file or the new one, never half.
- A control in Settings whose write fails goes back to the stored value.
- The pick of a wallpaper shuffle is written only while that shuffle is still
  chosen, so a choice you make meanwhile is kept.

### Who reads

Every Malaysia program reads, writes and follows the settings through
`ctappearance::preferences`, BarrierKit's client, and none watches the folder
itself. Where the service cannot run (another desktop, macOS, tests), that client
reads and writes the files on its own, with a lock and its own inotify, through
the same calls. That is why the same app works on any desktop.
