# Widgets

Widgets are small cards that show the weather, your events, a clock or your
notes at a glance. They sit on the desktop, under every window, and in
[Notification Center](notifications.md).

![Widgets on the desktop](images/widgets.webp)

## Use it

A display that was never edited shows the three widgets a new Mac shows: the
small Calendar and Weather over a medium Photos. Notification Center starts with
none.

### Add a widget

1. Right-click any widget and choose Edit Widgets…, or press Edit Widgets at the
   foot of Notification Center. The gallery opens over the Dock.
2. Look in All Widgets, in the page of an app, or type in the search field.
3. Click a widget to add it, or drag it to its place.
4. Press Done or Escape, or click the desktop, to leave. Escape first puts back
   what the pointer holds and clears the search.

Opened from Notification Center, the gallery stands beside the panel's column,
which has its own Done at the foot. There a click adds to the column. A drag
goes to the column or the desktop, or from one to the other, and the column
makes room where it would land.

An extra large widget is wider than the column, so it only goes on the desktop.

### Move or remove one

- **Move:** drag it at any time. It lands on the nearest free cell of the
  [display's grid](#how-many-fit), which an outline shows. Moved a little, it
  goes back to its cell.
- **Remove:** right-click it and choose Remove Widget. In the gallery's edit
  mode, its minus button does the same.
- **Hide them all:** turn off Show widgets on desktop in Settings › Desktop &
  Dock.
- **With the keyboard,** in edit mode: the arrow keys move the focused widget one
  cell, Delete removes it and Space opens its menu.

### How many fit

Widgets measure the same on every display. Each display counts how many cells of
164 points, 16 apart, fit in it, without the menu bar and the Dock: a small
widget takes one, a medium one two across, a large one two by two and an extra
large one four by two.

| Display, in points | Small widgets across |
| --- | --- |
| 1280 | 7 |
| 1470 | 8 |
| 1920 | 10 |
| 2560 | 14 |

The left half of the columns starts at the left edge and the right half ends at
the right one, both with a margin of 16. What is left over stays between the
halves, and under the last row. On a smaller display, or with a larger Dock, a
widget whose cell is gone shows in the nearest free one, and returns to its own
afterwards.

### Change what it shows

Right-click it. Its menu has the sizes, the city or what it shows, Open Folder
when it reads [your files](#fill-them-with-your-own-data), and Data from «name»,
a link to the source of what it downloads.

### Choose one

The kinds are those of macOS whose data Malaysia has.

| Widget | Sizes | Shows |
| --- | --- | --- |
| Batteries | small, medium, large | the computer and its accessories, from UPower: up to four, and six in large |
| Month | small, medium | the month, with today marked |
| Date | small | the weekday and the day |
| Clock | small | this computer's time |
| City, City Digital | small | a city's time; the dial is dark from 18:00 to 6:00 |
| World Clock | small, medium | the time of four cities |
| Featured | small, medium, large, extra large | a photo of the Pictures folder and its subfolders, another each hour |
| Album | small, medium, large, extra large | the same, from one folder of Pictures |
| Forecast | small, medium, large, extra large | a city's weather now and today's extremes; the next hours from medium, the next days from large |
| Daily Forecast | small | the weather now and the next three days |
| Details | small | the chance of rain, the wind, the UV index and what it feels like |
| Sunrise and Sunset | small | the next one and the sun's place in the day |
| UV Index | small | the index now, on its scale |
| Next-Hour Rain | small | the rain of the next hour, each quarter |
| Air Quality | small | the European index in Europe and the United States' elsewhere |
| Symbol | small, medium | the last daily close of an index or a currency pair, its change and its last weeks |
| Watchlist | medium, large, extra large | the same for those checked in its menu |
| News | small, medium, large, extra large | the headlines of one site: BBC News, DW, El País, NPR or The Guardian |
| Podcasts, Top Albums, Top Movies | medium, large, extra large | Apple's charts of the locale's country |
| Now Playing | small, medium | what plays over MPRIS, with its buttons |
| Vinyl, Artwork | small, medium, large | the song that plays, as a record that turns or as its artwork; the title and the buttons from medium |
| Up Next | small, medium, large | the events of the next week |
| List | medium, large, extra large | the events of the next month |
| Reminders | small, medium, large, extra large | one list or all; a click checks a reminder off |
| Note | small, medium, large | the latest note or a chosen one |
| Notes | medium, large, extra large | the notes, the latest first |
| Quick Note | small | opens a new note |
| Contact | small, medium, large | one person, three or six, the chosen one first; a click calls, or writes to who has no telephone |
| Journal | small, medium | a question for the day, another with a click, a button that opens today's entry and the days in a row |
| Reading List | medium, large, extra large | the saved links |
| Shortcuts | small, medium, large | the scripts, each run with a click |
| Screen Time | small, medium, large | the last seven days, and how long each app was in front today |
| Tips | small, medium | one tip about Malaysia a day |

### Fill them with your own data

Malaysia has no accounts for them, so the personal widgets read plain files, in
folders of Documents that any app or synchronizer can fill.

1. Add the widget, right-click it and choose Open Folder. That creates the
   folder.
2. Put your files in it. The widget follows.

| Folder | Files |
| --- | --- |
| `Calendars` | `.ics`; daily, weekly, monthly and yearly repetitions are followed |
| `Reminders` | text files with lines like `- [ ] Buy milk`; each file is a list |
| `Notes` | text files |
| `Journal` | one text file a day, `2026-12-31.md` |
| `Contacts` | `.vcf` |
| `Reading List` | links: `.desktop`, `.url` or `.webloc` |
| `Shortcuts` | executable files, started through systemd |

### Choose their color

Widgets show full color on the bare desktop, and one color on Liquid Glass while
a window is focused. Settings › Desktop & Dock's Dim widgets on desktop makes
that always or never.

In full color, Batteries, Clock, Contacts and Shortcuts are Liquid Glass too:
the wallpaper shows through their card, smoked in the dark appearance and almost
clear in the light one. The other cards are solid. With Reduce Transparency they
are all solid.

The Clear and Tinted icon styles always show one color; Dark draws them dark.
The [lock screen](lock-and-login.md#make-it-yours) can show these widgets too, in
that style or in one of its own, and has small round and wide ones for its clock.

Notification Center shows the same cards, always in full color but for those two
styles.

### Know what uses the network

The Weather, Stocks, News, Podcasts, Top Albums and Top Movies widgets do, at
most every half hour and only while one is placed or in the open gallery. A
first session already asks for the forecast, since a new display shows Weather.
They send the city's coordinates and time zone, the names of the symbols or the
locale's country, nothing about you.

| Data | From |
|---|---|
| Weather and air | [Open-Meteo](https://open-meteo.com/) |
| Indexes | [FRED](https://fred.stlouisfed.org/) |
| Currencies | the European Central Bank through [Frankfurter](https://frankfurter.dev/) |
| Charts | [Apple](https://rss.marketingtools.apple.com/) |

What was downloaded stays in `~/.cache/malaysia` and is shown without a network,
a forecast for up to five days. A new weather widget shows the city of the
computer's time zone when it is in the list, and New York otherwise.
Temperatures are in Fahrenheit and the wind in miles where the locale's country
uses them.

## How it is built

```mermaid
flowchart LR
  gallery["Edit Widgets<br/>widgets --edit"] -->|"Edit, EditNotificationCenter<br/>org.malaysia.Widgets"| widgets["malaysia-shell widgets"]
  widgets <-->|"places, sizes"| domain["widgets.domain<br/>by display identity"]
  docs["Documents<br/>.ics, .vcf, .md"] --> widgets
  web["Weather, stocks,<br/>news, charts"] -->|"curl"| cache["~/.cache/malaysia"]
  cache --> widgets
  bus["UPower, MPRIS"] -->|"D-Bus"| widgets
  widgets -->|"one layer surface<br/>per display"| compositor["malaysia-compositor"]
  domain --> center["malaysia-shell notifications"]
  center -->|"the same cards<br/>in its column"| compositor
```

`malaysia-shell widgets` (`crates/shell/src/widgets/`) draws the desktop's
widgets, and Notification Center draws the same cards in its own process. So the
cards are in `crates/shell/src/shared/`, not in either of the two.

| File | Holds |
|---|---|
| `widgets/desktop.rs` | Places, drags, edit mode and the D-Bus calls. |
| `widgets/gallery.rs` | The gallery. |
| `shared/edit/` | What the three editors share: the frame of the gallery, its rows, what it offers, its search, the badges and what the pointer holds. |
| `shared/cards/` | The cards, in the files below. |
| `mod.rs`, `lists.rs`, `tiles.rs`, `light.rs` | The card, its colors and its edge light. |
| `menu.rs`, `place.rs` | The context menu and where a card fits. |
| `files.rs`, `events.rs`, `agenda.rs` | What reads Documents. |
| `net.rs`, `feed.rs`, `weather.rs`, `stocks.rs` | What reads the network. |
| `usage.rs` | Screen Time. |

### Where they live

- They are drawn above the wallpaper and Fushi's icons, on a layer surface of
  their own per display. Only the widgets take the pointer: a click beside one
  goes to what lies under it, so the desktop stays Fushi's.
- Switching Desktops draws them once on each Desktop in view, so they travel
  with it as the menu bar does.
- [`widgets.domain`](configuration.md#widgets) keeps Notification Center's
  widgets, and those of each display by the display's identity, so they come
  back with it. On a smaller display they are drawn inside it and apart, without
  changing what is stored.

### The gallery

`malaysia-shell widgets --edit` calls `Edit` of `org.malaysia.Widgets` and
returns at once. The gallery hides the windows and opens on every display,
against the bottom edge of the screen and over the Dock. A click adds a widget
at the top left, going down. Notification Center uses `EditNotificationCenter`.

### When they redraw

They redraw when what they show changes, and look again every minute. Clock,
City and World Clock move their second hand once a second, in full color only.

### Data

- **Files instead of accounts.** A folder of plain files works with any
  synchronizer and needs no server.
- **Calendars.** A repeated event is followed by day, week, month or year, as RFC
  5545 says. The name of its time zone is looked for among the system's, then
  among the rules the file carries (`VTIMEZONE`), the only place that explains
  Outlook's names, such as `Romance Standard Time`. An event whose zone is in
  neither shows at the hour written in it. Not followed: extra dates (`RDATE`), and
  rules by the hour, by week number, by day of the year, or by year with a weekday
  or a day of the month but no month.
- **`curl` instead of a library.** Downloads are few and small, so `net.rs`
  starts `curl` and keeps the answer in the cache. A failed one is tried again
  after five minutes at the soonest.
- **Screen Time** counts only while Settings › Screen Time's App & Website
  Activity is on and the session is not locked, nor idle for two minutes. It
  keeps the seconds of each app for seven days in
  `~/.local/share/malaysia/screen-time.toml`, readable by its owner only.

### Look

- **Light.** Each card has macOS 27's light along its top and bottom edges,
  which fades inward, thins out around the corners and ends down the sides. It
  deepens the color of a colored card instead of whitening it, and a white card
  does not show it. On glass, the glass has its own.
- **Dark appearance.** Calendar, Reminders and Stocks go from dark gray to
  black. Photos without a photo is black. Clock's cities, Reading List and
  Screen Time are a lighter gray. Batteries, Contacts and Shortcuts are
  flat. Notes have a yellow band and Tips a yellow card.
- **Dimmed in dark.** The glass is darkened with a veil and the ink is three
  quarters of white. The labels of a plain card are fainter than a sky's or a
  dial's, as macOS 27 does.
- **Calendar.** Up Next and List show today's date in large and each event in
  its calendar's color, those of the whole day in a rounded row with a star.
  Month writes Saturday and Sunday in gray.
- **Large Up Next** is a timetable of the next four hours and of tomorrow, with
  a red line at the current time.
- **Clocks.** City writes the hours of difference inside the dial. City Digital
  has the seconds as marks around its edge, darkest at the current one.
- **Lists.** Notes writes each note's day and first words under its title,
  Reminders how many are left. Podcasts, Top Albums and Top Movies show the
  first of the chart in large.
- **Stocks and Weather.** Stocks draws the last weeks' closes filled down to a
  dotted line. The large Weather lists the five days after today, their bars
  colored by warmth.
- **Photos.** Featured and Album write the folder and the year of the photo's
  file over it, and their button opens the photo.
- **Remove button.** Light gray with a darker line, in both appearances.
- **Shortcuts and Contacts.** Shortcuts are colored tiles, one that fills the
  small card when it is the only one, and Contacts round initials.

## Limits

Home and Find My are missing, for want of a service that holds their data. A
city is chosen from a list, not searched, and Stocks shows daily closes only.
What else differs from macOS is in [ROADMAP.md](../ROADMAP.md#shell).
