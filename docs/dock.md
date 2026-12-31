# Dock and app switcher

The Dock keeps the apps, folders and minimized windows you want at hand, at one
edge of the screen. The app switcher changes between the running apps from the
keyboard.

![The Dock, with kept apps, open apps, a folder and the Trash](images/dock.webp)

## Use it

From one end to the other, the Dock holds the kept apps, the open and recent
ones, the kept folders, a picture of each minimized window and the Trash.

### Open an app

- Click its icon. It bounces while it starts and shows a dot while it is open.
- Point at an icon to see its name. Under Fushi it also says Running in
  background when it has no window.
- An app's red badge is its count, such as unread messages.
- An app that wants you while another one is in front bounces, a high hop and a
  low one every two seconds, until you go to it.

A click on the Dock while a menu is open only closes it.

### Keep, move and remove apps

1. Right-click an open app and choose Options ▸ Keep in Dock, or drag it among
   the kept ones.
2. Drag an icon to change its place, or a folder among the folders.
3. Drag it off the Dock until Remove appears over it and let go, or choose
   Options ▸ Remove from Dock.

An app dragged out of Haibara's Apps view is kept where you drop it; Haibara
closes as the drag leaves it.

### Use an app's menu

A right click opens a menu beside the icon, as macOS 27's:

| Part | What it does |
|---|---|
| Windows | The app's windows, to go to one. |
| Actions | The `Actions` of its desktop entry, such as New Window, while it runs. |
| Files | Its last 10 files. For Fushi, its last 10 folders by name. |
| Options | Keep in Dock or Remove from Dock, Open at Login and Show in Fushi. |
| Show All Windows, Hide, Quit | While it runs. With Alt held: Hide Others and Force Quit. |
| Open | While it does not run. |

Apps, the icon of Haibara's view, has only Remove from Dock and Show Apps.

### Drop files on it

- The icons part where a drop would keep an app or a folder.
- An app, a folder or the Trash that would take the files darkens and shows its
  name.
- Files dropped on an app open with it, and on the Trash go to the Trash. Empty
  Trash, in the Trash's menu, is done by Fushi, which asks first.

### Keep a folder: stacks

Drop a folder on the Dock's right side. It shows its newest items piled, and a
click opens it as a fan, a grid or a list.

- Its menu lists Sort by, Display as and View content as in sections, and each
  folder has its own. Display as ▸ Folder shows the folder's own icon.
- Files dropped on it move into it. They are copied across volumes, and never
  replace a file of the same name.
- Open as a fan or a grid, it follows what enters and leaves the folder. The list
  shows what there was when it opened.
- A "?" means the folder is gone. One renamed or moved within the home folder's
  disk while the Dock runs is followed.

### Change its size, place and hiding

Settings › Desktop & Dock has Size, Magnification (icons grow under the
pointer), Position on screen, Minimize windows using, Automatically hide and show
the Dock, Animate opening applications and Show indicators for open applications.
Changes apply live.

- A right click on the Dock's separator turns hiding and magnification on or off,
  sets the position and the minimize effect, and opens Dock Settings….
- Alt+Super+D turns hiding on or off. A hidden Dock comes out by itself while
  [Expansion](windows.md#see-everything-expansion) is open.

### Move it to another display

The Dock shows on one display at a time. Hold the pointer against the Dock's edge
(the bottom, or the side it sits on) of another display and it comes there. An
edge that leads into another display does not call it. When its display is
unplugged, the Dock returns to the main one.

### Use it from the keyboard

Ctrl+F3 gives it the keyboard. The arrow keys choose an icon, Return opens it and
Escape leaves, as do a press on the Dock and another window becoming active.
With Magnification on, the chosen icon grows as it does under the pointer;
without it, a plate marks it.

## App switcher

1. Hold Super and press Tab. A glass panel in the middle of the main display
   shows the running apps, the most recently used first, with the previous one
   selected and its name under it.
2. Press Tab again, or move the pointer, to select another.
3. Release Super to go to it.

A press shorter than 150 ms switches without showing the panel. While Super stays
down:

| Key | Action |
|---|---|
| Tab, Right | The next app. Both ends join. |
| Shift+Tab, Left, the key above Tab | The previous app. |
| A click | Choose that app. |
| Q | Quit the selected app. Nothing on Fushi, which is always listed, as in the Dock. |
| H | Hide it. It stays hidden if Super is released on it. |
| Escape | Cancel. |

The chosen app comes to the front with all its windows on one Desktop, the
current one if it has any there. An app that is hidden, minimized or running
without windows comes back, and one on another Desktop or in full screen is slid
to. Fushi opens a window when it has none.

## How it is built

The Dock is a process of its own, `malaysia-shell dock`. It draws the icons; the
compositor tells it which windows exist and draws the glass behind them.

```mermaid
flowchart LR
  dock["malaysia-shell dock"] <-->|"foreign toplevel:<br/>list, activate, minimize"| comp["compositor"]
  dock -->|"limitless_effects_v1<br/>glass plate"| comp
  dock -->|"limitless_expansion_v1<br/>Show All Windows, Hide"| comp
  comp -->|"org.malaysia.Dock<br/>Focus, ToggleHiding,<br/>AskAttention, ExpansionOpened,<br/>ExpansionClosed"| dock
  comp -->|"org.malaysia.Switcher"| sw["app switcher"]
  store["dock.domain"] --> dock
  store --> comp
  apps["Apps"] -->|"LauncherEntry<br/>badges"| dock
  dock -->|"Exec or D-Bus"| scope["app in its own<br/>systemd scope"]
  dock -->|"Empty Trash"| fushi["Fushi"]
```

### How it talks to the compositor

- **Its place.** It is a layer surface, a strip fixed to an edge of the screen,
  on the Top layer (`crates/shell/src/dock/mod.rs`).
- **The windows.** `zwlr_foreign_toplevel_manager_v1` lists them with their app,
  title and state, and lets the Dock activate, minimize or close one
  (`crates/shell/src/shared/base/toplevels.rs`). Only `malaysia-shell` receives that list, so
  another app cannot see what you have open.
- **Where a window flies.** The Dock says with `set_rectangle` where each slot
  is, and the Genie effect ends there.
- **Its settings** are the keys of [`dock.domain`](configuration.md#dock), which
  the compositor follows too, for the work area and the minimize effect.

### Why the compositor draws the glass

The plate is clear Liquid Glass over whatever is behind the Dock, which only the
compositor has. Its blur grows with `NSGlassTintAmount` while its tone stays, as
macOS 27's does.

### Asking for attention

An app asks to come forward with `xdg_activation_v1`. When its token was made
neither with the keyboard's focus nor from a click the app got in the last ten
seconds, is older than ten seconds or than the last click, or a panel holds the
keyboard, the compositor leaves the windows as they are. If the
window is on screen or put away and its app is not the active one, it calls
`AskAttention` with the app's id, once until the app becomes active, where KWin and mutter mark the window as
demanding attention. The Dock repeats macOS's bounce, hops of 48 and 16 for a
59-point icon every 2.01 s, until a window of the app is active or it has none
left. Animate opening applications does not turn it off.

### Magnification and icons

- While it magnifies, each icon is drawn once at the magnified size and only
  scaled as it grows and shrinks, as macOS's Dock scales its icon layers. So the
  icons are not drawn again on each step.
- An app's Icon Composer document
  (`icons/hicolor/scalable/apps/<Icon>.icon`) is drawn per icon style, or its
  themed icon. An icon drawn on macOS 27's grid fills the tile; any other sits on
  a plate.
- An open app without an icon shows a generic one, here and in Apps. The "?" is
  for a kept app or folder that is gone.
- The count of a badge comes from the app's `com.canonical.Unity.LauncherEntry`
  (`dock/badges.rs`).

### Menus, files and folders

- An app's files come from `recently-used.xbel`, the desktop's shared list of
  recent documents (`dock/menu.rs`).
- A kept folder is one of `persistent-others`, a folder dropped on the Dock, or
  one sent to `org.malaysia.Dock.AddFolder` (`dock/stack.rs`).
- A file shows its thumbnail, which the shell makes in a `bwrap` sandbox, closed
  off from the rest of the system, and keeps in the freedesktop cache. Without
  `bwrap` only cached ones show.

### Changing display

`crates/compositor/src/dock.rs` moves the Dock when the pointer pushes on the
edge, as macOS moves it. It slides up from below the edge into its place, and a
minimized window's picture follows it. It does not follow the focus, which would
make it jump at every click. The compositor moves the surface itself, so the shell
needs no code for it.

### Launching

- An entry with `DBusActivatable=true` opens through
  `org.freedesktop.Application`. Any other, or one D-Bus cannot start, runs its
  `Exec` argv in its `Path` without a shell.
- It moves into a scope of its own (`app-malaysia-<app id>-<pid>.scope`), a
  systemd group of processes, so a shell restart does not take it down.
- What the app prints goes to the journal under its app id
  (`journalctl --user -t <app id>`).
- Both ways get an xdg-activation token, the permission to come to the front,
  good for ten seconds or until the next click. A failed launch is logged and
  stops the bounce.
- Haibara and Fushi open apps the same way, through BarrierKit's
  `simple::launch`.

### The switcher's keys

The compositor reads the keys (`crates/compositor/src/windows/app_switcher.rs`)
and calls `org.malaysia.Switcher` on the session bus; the panel
(`crates/shell/src/switcher.rs`) holds no keyboard. Only the compositor sees Super
go up in every app.

It opens over full screen and closes Haibara or an open menu. It does nothing
while locked, in Expansion, or while another panel or alert holds the keyboard.

## Limits

The roadmap lists the open points of the [shell](../ROADMAP.md#shell).
