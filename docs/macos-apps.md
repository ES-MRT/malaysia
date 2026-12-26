# macOS apps

[Darling](https://www.darlinghq.org) is a free project that runs macOS apps on
Linux. Malaysia makes its apps behave like any other: in the Dock, in Haibara
and with their menus in the menu bar.

## Use it

### Prepare it

Install Darling yourself; Malaysia does not ship it. See its [own
documentation](https://docs.darlinghq.org). Malaysia looks for the program
`darling` in `PATH` and then in `/opt/darling/bin`.

### Add your macOS apps

1. Put the `.app` bundles in `~/Applications`, or install them inside Darling.
2. In a terminal, run `malaysia-darling sync`. It prints each app it adds.
3. Open the app from [Haibara](haibara.md) or keep it in the [Dock](dock.md).

Run it again after you add or remove an app. For apps in another folder, name
it: `malaysia-darling sync <folder>`.

### Open one, or know why it does not

| Command | Does |
|---|---|
| `malaysia-darling sync [folder…]` | Reads every `.app` bundle in the folders and writes one desktop entry per app, so the Dock and Haibara list it as any other. |
| `malaysia-darling open <app> [file…]` | Starts the app with `darling open`. |
| `malaysia-darling info <app>` | Prints what the other two read and the command `open` would run. |

An app does not start when Darling is missing, or when the program has no part
this computer runs, such as an Apple silicon app on an x86_64 computer. A
notification says why, and so does the terminal.

## How it is built

```mermaid
flowchart LR
  bundle[".app bundle<br/>Info.plist, .icns, program"] -->|"sync reads"| tool["malaysia-darling"]
  tool -->|"writes"| entry["Desktop entry and icon<br/>~/.local/share"]
  entry --> shell["Dock and Haibara"]
  shell -->|"malaysia-darling open"| start["malaysia-darling"]
  start -->|"darling open"| darling["Darling"]
  darling -->|"Wayland window<br/>app_id is the process name"| compositor["malaysia-compositor"]
  start -->|"why it did not start"| notify["Notifications"]
```

`malaysia-darling` (`crates/darling/`) is a translator, not part of the shell. A
desktop entry is the file every Linux desktop already reads to list an app, so
the Dock, Haibara and the menu bar needed no change.

| File in `crates/darling/src/` | Reads or writes |
|---|---|
| `bundle.rs`, `plist.rs` | `Info.plist`, XML or binary. |
| `macho.rs` | The processors the program is built for, from its first bytes. |
| `icns.rs` | The widest PNG picture of the `.icns` file. |
| `entry.rs` | The desktop entries. |
| `launch.rs` | The command, or why there is none. |

### What sync reads and writes

- **Folders.** With none named it reads `~/Applications` and `Applications` in
  the Darling prefix (`$DPREFIX`, else `~/.darling`).
- **Entries** go into `$XDG_DATA_HOME/applications`, and the icons, as PNG
  files, into `$XDG_DATA_HOME/malaysia-darling`.
- **It takes away only its own.** It removes the entry of a bundle that is gone.
  It never replaces an entry it did not write or hides one of a system folder:
  such an app is reported and skipped.

| From `Info.plist` | Key |
|---|---|
| Name | `CFBundleDisplayName`, then `CFBundleName` |
| Program | `CFBundleExecutable`, else the bundle's own name |
| Icon | `CFBundleIconFile`, else the only `.icns` file in `Resources` |
| Also | the identifier, the version and the document kinds |

### Why the entry is named after the program

The entry is `<program>.desktop` and carries the name above. A Darling window's
`app_id`, the name a window gives the desktop, is its process name, and Darling
titles the app's own first menu with that name.

So the Dock matches the windows to the entry, Force Quit finds the process, and
the menu bar joins that menu with its own.

## Limits

Only two apps that Darling ships were tried, on arm64, with Darling in a
container of its own. A Darling installed beside Malaysia, an x86_64 computer
and other apps are not verified, and the document kinds are read but not used to
open files. See [ROADMAP.md](../ROADMAP.md).
