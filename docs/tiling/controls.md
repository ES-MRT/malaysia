# Controls

What moves tiled windows, and which windows stay out of it.

## Keys

They act in a Domain that tiles. In Floating they keep doing what
[Keys and gestures](../keys-and-gestures.md#windows) says.

| Keys | What they do |
|---|---|
| Ctrl+Super+arrow | Go to the window on that side, or to the next tab. |
| Ctrl+Super+Shift+arrow | Move the active window to that side. It changes places with the one there. |
| Super+Tab, the Dock | Go to any window, also one that is hidden behind a tab. |
| Ctrl+Left, Ctrl+Right | Go to the next Domain, as always. |

Settings › Keyboard › Keyboard Shortcuts › Windows changes them.

## Mouse

![A window over another, with the outline of its new place](../images/tiling-drag.webp)

- **Change places:** drag a window by its bar onto another. An outline shows
  where it will go.
- **Send it to another display:** drop it there. It goes at the end.
- **Change the width of the main window:** drag the edge between it and the
  others.

## Menu bar

![The list of layouts, opened from its icon](../images/tiling-menu.webp)

The icon draws the layout in use. Its list has:

1. Which Domain it changes.
2. Floating, and then the eight layouts.
3. Automatic Tiling: whether the Domains start with a layout.

It comes turned off. Turn it on in any of these:

- Settings › Menu Bar › Tiling.
- Settings › Desktop & Dock › Tiling › Show in menu bar.
- [Control Center's editor](../control-center.md#edit-it): right-click the control
  Tiling, which also turns Automatic tiling on or off.

Window › Domain always has the layouts too. With one layout for all, it is called
Layout of Every Domain.

## Windows that stay loose

Some windows make no sense tiled. They float over the others, where you leave
them:

- Dialogs, sheets and panels.
- Windows of a fixed size.
- The apps with that rule. Settings and the calculators come with it.

## Rules for one app

![The rules of foot](../images/settings-desktop-dock-app-rule.webp)

Settings › Desktop & Dock › Rules has one list for the apps: each has its place
and its look together. Press Add App…, choose it, and press it in the list.

| Option | What it does |
|---|---|
| Stays loose | Its windows open over the others, where you leave them. |
| Border while it is active, Border color | Always, never, or as in the others; and a color only for it. |
| Close, minimize and zoom buttons | Always, never, or as in the others. |
| Title bar | The same, for the one that Malaysia draws. |

What you do not change stays as in the other apps. The rules work in the Domains
that tile.

If an app is not in the list, press By Its Command… and write its command, as in
a terminal, or its internal name. Settings says whether an open window matches. A
window that gives no name is in the list too, with its title and its command.

Apps of X11, the old system, go only by their internal name.
