# Fushi

Fushi is Malaysia's file manager, what Finder is on macOS. It shows your files
in windows, draws the icons on the desktop, and lives in [its own
repository](https://github.com/ES-MRT/fushi).

![A Fushi window with its sidebar and files](images/fushi.webp)

## Use it

In Fushi and other Malaysia apps, the shortcuts of a menu use Ctrl. Each menu
shows its keys.

### Open a window and move around

1. Click Fushi in the Dock, or a folder on the desktop. **New Fushi Window** is
   Ctrl+N and **New Tab** is Ctrl+T.
2. Double-click a folder to open it, or press Ctrl+Down. Ctrl+Up goes to the
   folder that holds it.
3. Back is Ctrl+[ and Forward is Ctrl+].

**Go to Folder…** (Ctrl+Shift+G) takes a path. The Go menu also has Recents,
Documents, Desktop, Downloads, Home, Computer, Network, Applications and
Utilities.

### Choose a view

| View | Keys | Good for |
|---|---|---|
| as Icons | Ctrl+1 | Placing files freely |
| as List | Ctrl+2 | Comparing dates, sizes and kinds |
| as Columns | Ctrl+3 | Going deep into folders |
| as Gallery | Ctrl+4 | Looking at pictures |

- **Use Groups** (Ctrl+Super+0) puts headings between kinds, dates or tags, and
  **Sort By** orders them.
- **Show View Options** (Ctrl+J) changes the icon size, the text size and what a
  view shows.
- **Show Preview** (Ctrl+Shift+P), **Show Path Bar** (Ctrl+Alt+P) and **Show
  Status Bar** (Ctrl+/) add parts to the window.

### The sidebar

| Section | Holds |
|---|---|
| Recents | The files you opened last. |
| Favorites | Applications, Desktop, Documents, Downloads and folders you add with **Add to Sidebar** (Ctrl+Super+T). |
| Locations | Disks, servers, cloud accounts, iPhones and the Trash. The button beside a name ejects it. |
| Tags | Your tags. Click one to see everything that has it. |

Settings ▸ Sidebar in Fushi chooses what shows.

### Work with files

| To | Do |
|---|---|
| Make a folder | Ctrl+Shift+N |
| Rename | Select the item and press Return. With several, **Rename** changes them all at once. |
| Copy | Ctrl+C, then Ctrl+V |
| Move | Ctrl+C, then Ctrl+Alt+V (**Move Item Here**) |
| Duplicate | Ctrl+D |
| Copy the path | Ctrl+Alt+C |
| Move to the Trash | Ctrl+Backspace |
| Empty the Trash | Ctrl+Shift+Backspace |
| Take back the last step | Ctrl+Z; Ctrl+Shift+Z does it again |

- A drag moves within a disk and copies to another one. Alt copies, Ctrl moves,
  and both together make an alias, a file that points to another.
- Undo covers copying, moving, renaming, the Trash, new folders, tags and
  turning a picture, across every window. Compress and Make Alias end what Undo
  remembers.

### Copy something big

The **Copy** window shows the time left and a Stop button. When a name is
already there, Fushi asks: Replace, Keep Both, Skip, Stop or, for folders,
Merge, with **Apply to All** for the rest.

A stopped copy can be kept. **Keep Resumable Copy** leaves the part already
copied, and **Resume Copy** in that item's menu goes on from there.

### Look without opening: Quick Look

Select a file and press Space; the arrows go to the next one. Alt+Space fills
the screen.

- It shows pictures, HEIF among them, text, PDFs and movies.
- PDFs have pages, a search and the question for a password.
- Movies play without sound.

### See and change details: Get Info

Press Ctrl+I. The window has the kind, size, place and dates, the name and
extension, comments, tags, permissions and a preview. In **Open with**, choose
another app; **Change All…** uses it for every file of that kind.

### Tags

There are seven colors: Red, Orange, Yellow, Green, Blue, Purple and Gray.

- Click a dot in the item's menu, or press Super+1 to Super+7. Super+0 removes
  all.
- **Tags…** adds a tag with a name of your own. You can also drop files on a tag
  in the sidebar.
- A folder takes the color of its last tag. **Customize Folder…** gives it a
  figure or an emoji.

### Search

1. Press Ctrl+F and type. Results show as you type, from names and contents.
2. Choose **This Computer** or the current folder.
3. Press + to add conditions, such as kind or date.
4. **Save** keeps the search as a smart folder.

Words such as `kind:`, `tag:`, `name:`, `modified:` and `created:` narrow it.
[Haibara](haibara.md) searches from anywhere, and Super+Return there shows a
result in Fushi.

### The desktop and Stacks

The icons are the items of your Desktop folder, plus the disks Fushi's Settings
▸ General chooses: external disks and CDs at first.

- Right-click the wallpaper for **Change Wallpaper…**, **Edit Widgets…**, Sort
  By, Clean Up and **Show View Options**.
- **Use Stacks** piles files by kind; **Group Stacks By** changes how. Click a
  stack to open or close it, with Alt all of them.
- A click on an empty part of the wallpaper moves the windows aside, and
  another brings them back.

### Open archives

Double-click a `.zip`, `.tar`, `.tar.gz`, `.tar.bz2` or `.tar.xz`. It expands
beside the archive: as its one item, or as a folder with the archive's name.
**Compress** makes a `.zip`.

### Connect to a server

1. Choose Go ▸ **Connect to Server…** (Ctrl+K).
2. Type an address: `smb://`, `sftp://`, `davs://` or `ftp://`. A bare name
   means `smb://`.
3. Type the user and password. Fushi asks each time and stores neither.

The server shows in Locations. The window keeps the last ten and your favorites.

### Cloud accounts

Add the account in Settings › [Internet
Accounts](settings.md#internet-accounts). The files of OneDrive, Nextcloud and
WebDAV accounts then show in Locations. If you eject one, it returns when Fushi
starts again. Google Drive is not available.

### iPhone and iPad

1. On NixOS, [turn on `usbmuxd`](install-nixos.md#turn-on-yourself) first.
2. Connect the device with its cable. It must already trust this computer: Fushi
   does not pair new ones.
3. Click it in Locations.

Its page checks for new software, makes a backup with **Back Up Now**, shows the
storage and, in **Files**, what its apps share. Photos and other media can be
copied off, not onto the device. A known device also shows over Wi-Fi.

### Two folders side by side

Finder has no such view, so it is off at first. Turn on Settings ▸ View ▸ Linux
Extras ▸ **Enable Split View** in Fushi, then press F3.

## How it is built

```mermaid
flowchart LR
  haibara["Haibara and other apps"]
  dock["Dock"]
  mcp["malaysia-mcp"]
  subgraph process ["fushi.service"]
    fushi["Fushi<br/>org.malaysia.Fushi"]
    bk["BarrierKit"]
  end
  compositor["Compositor"]
  index["haibarad"]
  gvfs["GVfs"]
  udisks["UDisks2"]
  usbmuxd["usbmuxd"]
  bwrap["fushi --render<br/>in bwrap"]
  haibara -->|"FileManager1"| fushi
  dock -->|"desktop entry"| fushi
  mcp -->|"Tools1"| fushi
  fushi --- bk
  bk -->|"Wayland"| compositor
  fushi -->|"search"| index
  fushi -->|"gio mount"| gvfs
  fushi -->|"disks"| udisks
  fushi -->|"iPhone"| usbmuxd
  fushi -->|"thumbnails"| bwrap
```

### Its modules

Fushi is one Rust program. These paths are in its repository, under `src/`:

| Files | What they do |
|---|---|
| `main.rs`, `window.rs` | The app's windows and what one window holds. |
| `views.rs`, `sidebar.rs`, `toolbar.rs`, `bars.rs`, `menus.rs` | The four views and what is around them. |
| `desktop.rs` | The desktop's grid and Stacks. |
| `ops.rs`, `progress.rs`, `resume.rs`, `zip.rs` | Copying, Undo, the Copy window and archives. |
| `search.rs`, `tags.rs`, `info.rs` | Search, tags and Get Info. |
| `quick_look.rs`, `pdf_view.rs`, `movie.rs` | Quick Look. |
| `connect.rs`, `idevice/`, `device_page.rs` | Servers, iPhone and iPad. |
| `tools/` | The [tools for AI apps](ai-tools.md#fushi). |
| `platform/` | Everything that talks to Linux. |

### How it draws

- Fushi has no toolkit of its own. Its windows, sidebar, tables, menus and
  panels come from `bk`, BarrierKit's client library, which draws with Skia; see
  [Libraries](libraries.md).
- **Why:** when Fushi needs a control BarrierKit lacks, it is written in Fushi
  first and then moved to BarrierKit. Settings and every other app get it too.

### How it runs

- `fushi.service` starts with the graphical session and owns
  `org.malaysia.Fushi`. It has no Quit, as Finder has none, because it also
  draws the desktop.
- If it stops, systemd starts it again after a failure, and the menu bar asks
  D-Bus to start it (`crates/shell/src/menubar/bus.rs`).
- With no window in front, the menu bar shows Fushi's menus
  (`crates/shell/src/menubar/focus.rs`).
- Its settings are in `org.malaysia.Fushi.domain`, beside Malaysia's
  [configuration files](configuration.md).

### Names on D-Bus

| Name | For |
|---|---|
| `org.malaysia.Fushi` | The app itself: opening folders and its menus. |
| `org.freedesktop.FileManager1` | The common way for any app to say «show this file»: `ShowFolders`, `ShowItems`, `ShowItemProperties`. |
| `org.malaysia.Fushi.Tools` | The tools for AI apps. |

### The desktop layer

```mermaid
sequenceDiagram
  participant F as Fushi
  participant C as Compositor
  participant P as /proc
  F->>C: layer surface «desktop» on the Bottom layer
  C->>P: which program is this client?
  P-->>C: its executable
  C->>C: is it the fushi beside my own program?
  alt it is
    C-->>F: a surface over the whole display
  else it is not
    C-->>F: closed
  end
```

- A layer surface is a Wayland surface that is not a window: it has a fixed
  place in the stack. Fushi opens one for each display on the Bottom layer,
  above the wallpaper and under every window.
- Each layer belongs to one program: Bottom to Fushi, except the widgets',
  which is `malaysia-shell`'s (`crates/compositor/src/layers.rs`).
- The check is in `crates/compositor/src/protocols/sibling.rs`: the client has
  no sandbox and its program is the same file as `fushi` in the compositor's
  folder.
- **Why:** any app can call itself Fushi, but it cannot run from that file.
  Without this check any app could cover the desktop and read what you click
  there.
- A click on the empty wallpaper goes to the compositor through
  `limitless_focus_surface_v1`, which moves the windows aside.

### Files, disks and servers

- Open folders update by themselves through inotify, the kernel's notice of a
  change in a folder.
- Disks are mounted and ejected through UDisks2.
- Servers and cloud accounts are mounted by GVfs with `gio mount`, which gives
  each one a folder. The password goes to its standard input. `accounts.rs` in
  `platform/` reads the accounts from GNOME Online Accounts.
- **Why GVfs:** a mounted folder works in every app, not only in Fushi.
- The Trash, the tags (`user.xdg.tags`, the ones Dolphin reads) and the
  thumbnails' folder follow the freedesktop rules, so other file managers see
  the same.

### Search

It asks `haibarad`, [Haibara's index](haibara.md). Without it, Fushi reads the
folders' names, and contents come from LocalSearch, GNOME's index, if it is
running. A smart folder is a `.savedSearch` file.

### iPhone and iPad, inside

`usbmuxd` carries the connection over USB. The rest is Fushi's own client in
`idevice/`, which also finds known devices on the Wi-Fi network. Malaysia's
NixOS module does not turn `usbmuxd` on.

### Thumbnails in a sandbox

- A picture, PDF or movie comes from anywhere, and the code that reads it is a
  usual way into a computer. So Fushi never reads PDFs and movies itself: it
  starts a child of its own program (`--render`, `--render-pdf`, `--media`) in
  `bwrap`.
- That child has no network, sees only that file and is stopped after 30
  seconds. The sandbox's code is in BarrierKit's `simple`.
- Without a working `bwrap`, only pictures and text get a thumbnail; other kinds
  keep their icon.

### Who opens it

| From | How |
|---|---|
| Haibara | Opens a folder with Fushi's desktop entry; Super+Return calls `ShowItems` and Super+I `ShowItemProperties` (`crates/shell/src/haibara/mod.rs`). |
| Dock | The Trash, Empty Trash, Open in Fushi and Show in Fushi (`crates/shell/src/dock/menu.rs`). |
| Fushi to the Dock | **Add to Dock** calls `org.malaysia.Dock.AddFolder`. |
| Force Quit | Offers Relaunch for Fushi, as macOS does for Finder. |

### How Malaysia pins it

- `flake.nix` names one exact commit of Fushi, so a build always gets the same
  program, with Malaysia's own `nixpkgs`.
- The [NixOS module](install-nixos.md#fushi-and-the-icons) links it as
  `bin/fushi` in Malaysia's package. That puts it beside the compositor, which
  is what the check above looks for.
- The price: each new Fushi builds Malaysia's own crates again.

Fushi's own documents go deeper:
[desktop](https://github.com/ES-MRT/fushi/blob/main/docs/desktop.md), [Linux
services](https://github.com/ES-MRT/fushi/blob/main/docs/linux-integration.md),
[iPhone and
iPad](https://github.com/ES-MRT/fushi/blob/main/docs/ios-devices.md).

## Limits

- **The open panel in other apps is not Fushi's yet.** Fushi has one (`fushi
  --panel`, for opening files, not for saving), but it installs no file that
  offers it to the portal. Other apps show GTK's window; see
  [Portals](portals.md#opening-and-saving-files).
- A `.zip` that would pass 4 GB is refused, and there is no Compress with a
  password.
- iPhone: no restoring, no music or photo sync. It was measured on one iPhone 4
  with iOS 7.1.2.
- Connect to Server has no Browse and saves no passwords.
- Quick Look plays no audio files and has no Markup.
- An `.app` bundle shows as a folder.
- Stacks close when Fushi restarts.

More is in [ROADMAP.md](../ROADMAP.md).
