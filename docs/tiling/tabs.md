# Tabs

Two layouts put several windows in one place, with a tab for each, as a browser
does with its pages. Any app can be in a tab.

## Tabs

![A main window at the left, and three windows in tabs at the right](../images/tiling-tabs.webp)

The first window stays at the left and the others share the right side. The bar
over them has a tab for each, with its title. Turn off Settings › Desktop & Dock
› Tiling › Keep a main window at the side, and the tabs take the whole screen.

With a single window in the group there is no bar: it looks like any other.

## Floating Tabs

![Two floating windows, one of them with three tabs](../images/tiling-floating-tabs.webp)

Windows that you move and resize by hand, as always, and each can hold several
apps.

- The first app you open makes a window. The next ones join, each in a new tab
  at the front, the window you used last.
- **Move the window:** drag the active tab or the free part of its bar.
- **Take a tab out:** drag another tab away. It becomes a window of its own.
- **Join two:** drop one on the tab bar of the other.
- Window › Move Tab to New Window and Window › Merge All Windows do it from the
  menu bar.

## The three buttons

They sit at the left end of the bar, as in a browser, and act on the whole group:

- **Red** closes every window of the group. Each app can still ask about unsaved
  work.
- **Yellow** minimizes the group, and so does Super+M.
- **Green** makes it fill the screen, or go back.

To close one tab, point at it and press its ×.

Settings › Desktop & Dock › More Tiling Options › Tabs can put the buttons in the
active tab instead. There red closes only that window, and the tabs fill the
whole bar: drag the active one to move the window. The same place puts the bar
below the windows and not above.

![The tabs fill the bar, and the active one has the three buttons](../images/tiling-tabs-own-buttons.webp)

## Apps that draw their own bar

![A GTK app in a tab: its own buttons are gone](../images/tiling-tabs-own-bar.webp)

In a tab they keep that bar, but not its three buttons, because the group has
them. When the window leaves the group, its buttons come back.

| Apps | In a tab |
|---|---|
| Malaysia's own, GTK 3 and GNOME apps | Their buttons go. |
| Firefox | The same, once [Show traffic lights in Firefox](../portals.md#change-it-in-settings) is on. |
| Chrome and others made with Chromium; Firefox with that off | They keep their buttons, and the group shows none while one is the active tab. |
| GTK 4 apps without GNOME's library, and the ones from Flatpak | They keep them, and so does the group: you see both. |
