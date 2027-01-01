# Notifications

A notification shows as a banner at the top right, under the menu bar, and stays
in Notification Center until you clear it.

![Notification Center open over the desktop](images/notifications.webp)

## Use it

### Read a banner

1. A banner appears at the top right. A Temporary one leaves after 5 seconds, or
   later while the pointer is on it. A Persistent one stays until you act.
2. Click it to open the app or do what the notification proposes.
3. Rest the pointer on it to see its clear button and its actions: one shows as
   a button, more go under Options. The text fades out before them. Reply opens a
   field to answer in place.
4. Write and press Return, or click Send. Until then that notification stays on
   screen, whatever else arrives. Escape leaves without answering.

At most three show at a time, and only persistent ones may be more. The word
Time Sensitive marks an urgent one.

### Open Notification Center

1. Click the clock in the menu bar. The panel opens at the right.
2. Each app's notifications are stacked. Click a stack to spread it, and Show
   Less to fold it again.
3. Clear one with its clear button. On a stack, or with Option held, the button
   is Clear All. The round ✕ clears every notification.
4. Click beside the panel, press Escape or click the clock again to close it.

Under the list sit its own [widgets](widgets.md) and Edit Widgets, which opens
their gallery.

### Choose what each app may do

![Settings, Notifications](images/settings-notifications.webp)

Open Settings › Notifications. These two count for every app:

| Option | What it does |
|---|---|
| Show previews | When a notification shows its text: Always, When Unlocked, as it starts, or Never. While the screen is locked, only Always shows it. |
| Show notifications: when the screen is locked | Shows them on the [lock screen](lock-and-login.md#read-notifications-while-locked). On at first. |

Under Application Notifications is each app that has sent at least one, with what
it may do. Click it to change it:

![Settings, the notifications of an app](images/settings-notifications-app.webp)

| Option | What it does | At first |
|---|---|---|
| Allow notifications | Off, nothing from this app shows, sounds or is kept. | On |
| Desktop | Banners at the top right. An urgent one shows even with this off, unless Time Sensitive notifications is off too. | On |
| Notification Center | Keeps them there after the banner. | On |
| Lock Screen | Shows them while the screen is locked. | On |
| Alert style | Temporary banners leave by themselves; Persistent ones stay until you act. | Temporary |
| Time Sensitive notifications | Lets the app mark a notification as urgent: it stays until you act, and a [Focus](settings/focus.md) can let it through. Off, it is treated as any other. | On |
| Show badges on icons | The red count on the app's icon in the [Dock](dock.md). | On |
| Play sound for notifications | The alert sound of [Sound](settings/sound.md). | On |
| Show previews | As above, for this app. Default follows the choice for every app. | Default |
| Notification grouping | Automatic stacks the app's notifications in Notification Center. Off lists them one by one. | Automatic |

### Silence everything for a while: Focus

1. Open [Control Center](control-center.md) and click Focus, or use the Focus
   item of the menu bar when it shows.
2. Choose Do Not Disturb, or a Focus you added: Sleep, Work or Personal.
3. To end it by itself, choose For 1 hour, or Until this evening. From 19:00 on
   that one is Until tomorrow morning.
4. Click it again to turn it off.

While a Focus is on, only the apps it allows show a banner, and urgent
notifications too unless it says otherwise. The rest go straight to
Notification Center, without a sound. Settings › [Focus](settings/focus.md) adds
a Focus, chooses its apps and gives it a schedule.

On a Mac: [Change Notifications settings](https://support.apple.com/guide/mac-help/mchl205da693/mac).

## How it is built

```mermaid
flowchart LR
  app["App"] -->|"Notify"| server["malaysia-shell notifications<br/>org.freedesktop.Notifications"]
  server -->|"ActionInvoked, NotificationReplied,<br/>NotificationClosed"| app
  settings["notifications.domain<br/>focus.domain"] -->|"allowed, silenced"| server
  server -->|"glass on the Overlay layer"| compositor["malaysia-compositor"]
  clock["Menu bar clock"] -->|"Toggle<br/>org.malaysia.Notifications"| server
  server -->|"Alerted"| lock["malaysia-shell lock"]
  server -->|"EditNotificationCenter"| widgets["malaysia-shell widgets"]
```

`malaysia-shell notifications` serves `org.freedesktop.Notifications` (spec 1.3)
and draws both the banners and Notification Center. One process holds the list,
so a banner and its card in the panel are always the same notification. Linux
apps already speak this D-Bus interface, so none needs a change.

| File in `crates/shell/src/notifications/` | Does |
|---|---|
| `server.rs` | The two D-Bus interfaces, and what is read from a call. |
| `store.rs` | The list, the stacks and which banners show. |
| `view.rs` | The cards. |
| `mod.rs` | The panel, the settings, the timers and Focus. |

- **Own name or nothing.** If another program owns the name, the process ends
  with an error, so systemd tries again instead of leaving a desktop without
  notifications.
- **An app reaches only its own.** `ActionInvoked`, `NotificationReplied` and
  `NotificationClosed` go only to the program that sent the notification. While
  it runs, another program cannot close it, and one that gives that id in
  `replaces_id` gets a new notification instead.
- **Two connections.** Flatpak lets an app that may send notifications talk to
  everything on the bus connection that holds that name. So
  `org.malaysia.Notifications`, which lists, opens and dismisses them for the
  desktop, is on another connection.
- **How long a banner stays.** The app's `expire_timeout` replaces the 5
  seconds. With 0, or when it is critical (`urgency` 2), the banner stays until
  acted on.
- **How many are kept.** The newest 20 of each app and 200 in all. An app is
  told with `NotificationClosed` when one is dropped.

### What an app can send

| In the call | Result |
|---|---|
| `default` action | What a click does. Without it a click opens the app. |
| Other actions | Buttons. One sends `ActionInvoked` and removes the notification unless it is `resident`. |
| `inline-reply` | The Reply button. The answer goes out as `NotificationReplied`. |
| `image-data`, `image-path` or `app_icon` | The picture at the end of the card. |
| `suppress-sound` | No alert sound. |
| `transient` | It is not kept in Notification Center. |

A new notification plays the alert sound of Settings › Sound, unless its app has
the sound off, a Focus holds it or it asks for none. An update is silent. The
settings are in [`notifications.domain`](configuration.md#notifications).

### The panel

- Only one panel is open at a time. It closes Control Center and the menu bar's
  other panels and menus as it opens, and any of them closes it.
- While it is open, the windows behind its column are blurred softly, as behind
  Control Center's modules.
- A card is the Regular Liquid Glass of a large panel whatever its height, so
  what lies behind is always blurred.
- On a locked screen, the [lock screen](lock-and-login.md#read-notifications-while-locked)
  draws its own cards from the `Alerted` signal, which carries only what may be
  seen there.
- The `BannerShown` signal, with nothing in it, says that a new banner can be
  seen. The [game controller service](settings/game-controllers.md) hears it to
  vibrate.

### Try it

This sends one and prints what comes back:

```sh
cargo run -p shell --example notify -- <app> <title> <body> \
  [--actions N] [--reply] [--critical] [--resident] [--timeout ms] \
  [--no-default] [--picture] [--app <id>]
```

## Limits

The list is not kept across restarts, notifications sent through the portal or
`org.gtk.Notifications` are not served, and there is no swipe from the
trackpad's edge. See Notification Center in [ROADMAP.md](../ROADMAP.md#shell).
