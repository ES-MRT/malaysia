# System windows

These are the small windows Malaysia opens itself: about this computer, apps
that stopped answering, shutting down, administrator passwords and printing.

![The Force Quit Applications window](images/force-quit.webp)

## Use it

### See what computer this is

Choose About This Computer, the first item of the system menu at the left of the
menu bar. It shows the model, the screen size, the processor, the memory, the
startup disk, the serial number, the system and Malaysia's version.

To see who makes an app, open its own menu and choose About «app».

### Close an app that does not answer

1. Press Alt+Super+Escape, or choose Force Quit… in the system menu.
2. Click the app in the list.
3. Press Force Quit or Return. What was not saved in it is lost.

For Fushi the button reads Relaunch, since the desktop needs it.

Apps that share one process close together: a web app closes with its browser. If
nothing could be closed, a notification says so; log out to close that app.

### Restart, shut down or log out

1. Choose Restart…, Shut Down… or Log Out «name»… in the system menu.
2. Confirm in the window. If you do nothing, it goes on by itself after 60
   seconds.

With Option held as you choose, it acts at once. Sleep never asks.

### Answer a password request

When something needs an administrator, such as changing the time zone, a window
says what asks.

1. Read its title. If you did not start that, press Don't Allow.
2. Choose the account if it is not yours, type its password and press Allow or
   Return.

A wrong password clears the field, shakes the window and tells why. Escape is
the same as Don't Allow.

### Print

![The print dialog with its preview](images/print.webp)

1. Choose Print in the app. The left side shows the pages as they will come out.
2. Choose the printer, the copies and the pages. With Selection, each page has a
   check mark.
3. Press Print.

To print again with the same choices, use Presets: Last Used Settings, or one
you kept with Save Current Settings as Preset…. The PDF button opens, saves or
mails the document instead of printing it. To add a printer, see
[Settings](settings.md).

A row exists only when the printer offers it:

| Group | Options |
|---|---|
| Always near the top | Copies, pages, color, two sides, paper size and orientation. |
| Media & Quality | Tray, paper type, quality. |
| Layout | Pages per sheet, direction, border, reversed orientation, flip. |
| Paper Handling | Collate, odd or even sheets, order, fit to the paper. |
| Cover Page | None, or one of the standard ones. |
| Finishing Options | Staples, punch, output bin. |
| Printer Info | Its state, with the supply levels. |

### Print jobs

While a job waits or prints, the menu bar shows a capsule with a printer. Click
it: its panel lists each job with its printer and page, and a button that
cancels it. Click a job to open [Print Center](#print-center).

| Beside the printer | Means |
|---|---|
| A ring that fills | The pages printed so far. |
| A yellow exclamation mark | The printer needs attention or the job failed. |
| A pause sign | The job or the printer is paused. |

### Print Center

The window of a printer: its name, its state and, one per row, the jobs that
wait. A job shows its first page in small, or a sheet of paper when the document
cannot be read. The buttons at the end of a row pause or resume that job and
remove it.
The ones of the title bar show the printer's information, with its supply
levels, and pause the printer.

The button beside the title shows the sidebar, which is hidden at first. It
lists all the jobs and each printer with a drawing, its location and its state;
its + opens Printers & Scanners settings. The Printer menu also makes a printer
the default one, and Delete removes the selected jobs.

What the window shows is chosen in
[Printers & Scanners settings](settings/printers-and-scanners.md#change-what-print-center-shows).
| A green check mark, for five seconds | It ended. |

## How it is built

```mermaid
flowchart LR
  menu["Menu bar<br/>system menu"] -->|"starts"| windows["malaysia-shell<br/>about, force-quit, power"]
  windows -->|"Reboot, PowerOff"| logind["systemd-logind"]
  polkit["polkitd"] <-->|"system bus"| auth["malaysia-shell auth<br/>polkit agent"]
  auth -->|"starts, request on stdin"| ask["malaysia-shell authenticate"]
  ask -->|"password"| helper["polkit's helper<br/>agent-helper.socket"]
  app["App"] -->|"Print portal"| bar["Menu bar process<br/>malaysia.print"]
  bar -->|"starts"| print["malaysia-shell print"]
  print -->|"IPP"| cups["CUPS"]
  bar -->|"IPP, the jobs"| cups
```

Each window is a component of `malaysia-shell`, started when it is needed and
gone when it closes. Nothing stays in memory, and one that fails takes no other
part of the desktop with it.

### About

- `malaysia-shell about` (`crates/shell/src/windows/about/`,
  `org.malaysia.About.desktop`) reads the model from DMI or the device tree, the
  screen size from the built-in panel's EDID, and the system from `os-release`.
  The serial number shows when DMI, hostnamed or the device tree give one.
- The compositor keeps it out of the Dock, Expansion and the menu bar. With the
  window already open, choosing it again brings it forward.
- `malaysia-shell about-app <app-id>` is the standard About panel of an app, as
  macOS's `orderFrontStandardAboutPanel`. The menu bar puts About «app» first in
  every app menu, using the app's own About when it exports one.
- That panel shows the icon, the name, the desktop entry's `Comment` and the
  latest AppStream release, developer, licence and homepage. They come from
  `metainfo`, a Flatpak's own `share` or a Snap's `snap.yaml`.

### Force Quit

`malaysia-shell force-quit` (`crates/shell/src/windows/force_quit.rs`,
`org.malaysia.ForceQuit.desktop`) lists the running apps by name. Opened again,
it comes forward.

It kills the chosen app's processes, as Force Quit in the Dock's menu does
(`force_quit` in `crates/shell/src/shared/base/apps.rs`):

- The process of each of its windows, which the compositor tells in
  [`list_windows`](ai-tools.md). This finds an app whatever its `Exec` says, such
  as a Flatpak or one without a desktop entry.
- For an app with a desktop entry, those of this session that run its `Exec`, and
  those whose program is named as the entry, which finds an app that a launcher
  left running. To know a process is of this session it reads `WAYLAND_DISPLAY`
  and `XDG_RUNTIME_DIR` in its environment.

It leaves `malaysia-compositor`, `malaysia-shell` and `xwayland-satellite` alone,
save a window of the shell's own, such as About. The satellite shows the windows
of every X11 app, so an X11 app is found only by its desktop entry. While a
system alert waits for an answer the compositor lists no windows, and every app
is found only by its entry.

### Power alerts

`malaysia-shell power restart|shut-down|log-out`
(`crates/shell/src/windows/power_alert.rs`) is the alert with the
60-second countdown. Then `shared/base/power.rs` asks systemd-logind, so Malaysia
needs no privilege of its own.
Each alert shows its symbol in white on a grey disc, the same in light and dark:
a triangle, the power symbol and a person.

### Password requests

polkit is the Linux service that decides who may do an administrator's task. It
asks through an agent, a program of the session, and `malaysia-shell auth` is
Malaysia's (`crates/shell/src/auth/`).

```mermaid
sequenceDiagram
  participant P as Program
  participant K as polkitd
  participant A as malaysia-shell auth
  participant W as authenticate window
  participant H as polkit's helper
  P->>K: may I do this?
  K->>A: BeginAuthentication, cookie, accounts
  A->>W: starts it, request on stdin
  W->>H: login, cookie, password
  H->>H: checks it with PAM
  H->>K: this cookie is right
  H-->>W: SUCCESS
  W-->>A: exits
  A-->>K: done
  K-->>P: allowed
```

- **Start.** `malaysia-session.target` runs it as `malaysia-shell@auth.service`.
  It registers for the session that logind gives the name `auto`, the caller's
  or the user's graphical one, or `XDG_SESSION_ID` when that is set. It
  registers again when polkitd restarts.
- **Without it,** whatever needs an administrator fails with «interactive
  authentication required»: `systemctl` on system units, UDisks mounts,
  `pkexec`, a time zone or a hostname.
- **The password** goes only to polkit's helper, through
  `/run/polkit/agent-helper.socket` (polkit 127 and later), and is zeroed after
  use. So the shell never decides if it is right. Each try starts a new helper.
- **Don't Allow,** Escape or polkit's `CancelAuthentication` close the window
  and answer `Cancelled`.
- **What it shows.** A black padlock in a white circle, badged with the action's
  icon when polkit names one, and polkit's message as the title. Under it,
  «Enter your password to allow this.», or an administrator's name and password
  when your own account cannot answer.
- **The accounts** are those polkit allows, the person's own first, then `root`.
  Allow and Don't Allow stand one above the other. The password field has the
  keys when the window opens, with its focus ring and insertion point.

### The alert window

The password request, the power alerts and the [assistant's
alert](ai-tools.md#permissions) share one window
(`crates/shell/src/shared/look/panel.rs`), so a question of the system always looks the
same:

- the glass and the corner of an alert, the shadow and lines of a window, as
  wide as an alert and as tall as its content;
- centred with a quarter of the free height above it, with no title bar and no
  zoom; it moves by dragging where it has no control;
- above the other windows and not listed among them, with the desktop behind it
  not dimmed.

AI agents get no pointer and no keys while it shows, so none can answer for you.

### Printing

`malaysia-shell print <file> <title>` (`crates/shell/src/print/`) is the dialog.
An app that prints through the desktop portal gets it, and the command opens the
same one for a file.

- **The portal** is a process of its own, `malaysia-shell print-portal`
  (`print/portal.rs`), so a long document is never copied by the menu bar. D-Bus
  starts it the first time an app prints. It serves
  `org.freedesktop.impl.portal.desktop.malaysia.print` only to the owner of
  `org.freedesktop.portal.Desktop`, and tells the menu bar when a dialog closes
  (`PrintingChanged` on `org.malaysia.SystemMenu`).
- **A real preview.** `PreparePrint` answers at once with the default paper. The
  dialog opens at `Print`, when the app has handed over the document, so its
  pages are the real ones for every app. They are drawn as they will come out,
  with the paper, the pages per sheet, their border and the flip, and in gray
  without color.
- The last settings and the saved presets are in
  [`printing.domain`](configuration.md#printing).

### How it prints

- **CUPS,** the Linux print service, is spoken to directly over IPP, its own
  protocol, by `crates/services/src/ipp.rs` and `cups.rs`. The dialog asks a
  printer what it offers with `Get-Printer-Attributes`, so it never shows an
  option that does nothing.
- **Where CUPS is.** The socket or the host and port of `CUPS_SERVER`, then the
  `ServerName` of `client.conf`, and otherwise CUPS's own socket.
- **The capsule** follows macOS 27.3's Print Center Live Activity
  (`crates/shell/src/menubar/printing.rs`). It asks CUPS for the jobs every 2
  seconds while one prints and every 10 at rest.
- **Print Center** is `malaysia-shell print-center [queue]`
  (`crates/shell/src/print_center/`), after macOS 27.3's. A second start
  brings the open window forward, on that queue. The View menu, the button and
  Settings write the same keys of `printing.domain`, so they always agree.
- **A job's first page** (`crates/shell/src/print_center/previews.rs`) comes from the
  document CUPS keeps, asked with `CUPS-Get-Document`, so it does not matter
  which app printed it. CUPS hands it only to the person who sent the job or to
  an administrator. The sandbox of the print dialog's preview draws it, and
  BarrierKit's `icon_mode` gives it the look of a file in Fushi.
- **A printer's drawing** (`crates/services/src/printer_pictures.rs`) is an
  office copier, a fax, a laser, an ink tank or an inkjet printer, told by
  `printer-type`, `marker-types` and the model. The maker in the model picks the
  color of its details; an unknown one keeps them gray. The drawings are
  Malaysia's own and carry no logo.

To try it without a printer, this serves two simulated printers whose jobs
advance by themselves; start the shell with `CUPS_SERVER=<socket>`:

```sh
cargo run -p services --example printers -- <socket> <folder>
```

While they are in the folder, the file `jam-Studio_Color` jams that printer,
`fail` makes the jobs fail and `refuse` rejects new ones. Each document stays
there as `job-N` beside its options.

## Limits

Printing was never tried with a real CUPS or printer, and the password request
never with the real polkit. A CUPS server that requires encryption is refused,
and a fingerprint does not answer a request. See
[ROADMAP.md](../ROADMAP.md#shell).
