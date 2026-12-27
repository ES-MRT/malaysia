# Daily use

A first day with Malaysia, for someone who comes from macOS or Windows. Each
part has a link to the page that explains the rest.

**Super** is the Windows key on most keyboards and the Command key on a Mac's.

## The keys you know

| To | On macOS | On Windows | In Malaysia |
|---|---|---|---|
| Search and open apps | Command+Space | Windows key | Super+Space |
| Copy, paste, save, undo | Command+C, V, S, Z | Ctrl+C, V, S, Z | Ctrl+C, V, S, Z |
| Change app | Command+Tab | Alt+Tab | Super+Tab |
| Quit an app | Command+Q | Alt+F4 | Super+Q |
| Minimize a window | Command+M | Windows+Down | Super+M |
| See every window | Ctrl+Up | Windows+Tab | Ctrl+Up |
| Change Desktop | Ctrl+Left, Right | Ctrl+Windows+Left, Right | Ctrl+Left, Right |
| Put a window in one half | fn+Ctrl+arrow | Windows+arrow | Ctrl+Super+arrow |
| Take a picture of the screen | Shift+Command+5 | Windows+Shift+S | Shift+Super+5, or Print |
| Close an app that hangs | Option+Command+Esc | Ctrl+Shift+Esc | Alt+Super+Esc |
| Lock the screen | Ctrl+Command+Q | Windows+L | Ctrl+Super+Q |

The full list, and how to change a shortcut, is in [Keys and
gestures](keys-and-gestures.md).

## What is on the screen

![The desktop, with the menu bar and the Dock](images/desktop.webp)

- **Menu bar,** at the top: the menus of the app in front, then search, Control
  Center, the battery and the clock. See [Menu bar](menu-bar.md).
- **Dock,** at the bottom: your apps, the open ones and the Trash. See
  [Dock](dock.md).
- **Desktop:** your Desktop folder's files and the [widgets](widgets.md).

## Open an app

![Haibara, the search](images/haibara.webp)

1. Press Super+Space. This is [Haibara](haibara.md), the search.
2. Type part of the app's name.
3. Press Return.

You can also click the app in the Dock. To keep an open app there, right-click
its icon; see [Dock](dock.md).

## Find a file

![Fushi, the file manager](images/fushi.webp)

- **From anywhere:** press Super+Space, type its name and press Return to open
  it, or Super+Return to see it in its folder.
- **By folder:** click Fushi in the Dock. [Fushi](fushi.md) is the file manager:
  Finder on macOS, File Explorer on Windows. Press Space to
  [look at a file](fushi.md#look-without-opening-quick-look) without opening it.

## Arrange your windows

![Every window at once](images/expansion.webp)

- Drag a window to the left or right edge of the screen to give it that half.
- Press Ctrl+Up to see every window at once, and click the one you want.
- Three buttons sit in the corner of a window: red closes it, yellow minimizes
  it into the Dock and green fills the screen.

**Red does not quit the app,** as on macOS. The app stays open, with a dot in
the Dock. Super+Q quits it. See [Windows](windows.md).

## Change the volume and the Wi‑Fi

![Control Center](images/control-center.webp)

1. Click the two switches at the right of the menu bar. This is [Control
   Center](control-center.md).
2. Click a round symbol to turn that thing on or off.
3. Click its name to open it: Wi‑Fi's networks, or Sound's volume and outputs.

The volume and brightness keys of your keyboard work too. Settings › Menu Bar can
put Wi‑Fi and other items in the menu bar.

## Take a picture of the screen

![The Screenshot toolbar](images/screenshot-toolbar.webp)

1. Press Shift+Super+5, or Print.
2. Choose the whole screen, a window or a part of it.
3. Take it. It is saved on the Desktop, unless you choose another place.

Shift+Super+4 goes straight to choosing a part. The same bar records video; see
[Screenshots](screenshots.md).

## Install an app

Malaysia has no app store. For now it runs only on NixOS, where apps come from
NixOS's own collection:

1. Find the app's name at [search.nixos.org](https://search.nixos.org/packages).
2. Open `/etc/nixos/configuration.nix` as administrator and add the name to the
   list `environment.systemPackages`:

   ```nix
   environment.systemPackages = with pkgs; [ firefox vlc ];
   ```

3. Apply it:

   ```sh
   sudo nixos-rebuild switch --flake /etc/nixos#malaysia
   ```

The app shows in Haibara. If it does not, log out and log in again. To remove
it, take its name out of the list and apply again.

**Flatpak** is not installed by Malaysia. NixOS can [turn it
on](install-nixos.md#turn-on-yourself), but it has not been tried here. macOS
apps have [their own page](macos-apps.md).

## Change the look

Open **Settings** from Haibara:

| Pane | Change |
|---|---|
| [Appearance](settings/appearance.md) | Light, dark or automatic, and the accent color. |
| Wallpaper | A picture, a video or a moving one; see [Wallpaper](wallpaper.md). |
| [Desktop & Dock](settings/desktop-and-dock.md) | The Dock's size, place and hiding. |
| Menu Bar | What shows at the top. |
| Accessibility | Bigger text, zoom, less motion; see [Accessibility](accessibility.md). |

[Settings](settings.md) covers every pane.

![Settings, Appearance](images/settings-appearance.webp)

## Update

Malaysia updates with the rest of NixOS, by two commands and a restart. They are
in [Update](install-nixos.md#update). The version before stays in the boot menu,
so you can always [go back](install-nixos.md#go-back).

## When something hangs

Try these in order:

1. **One app:** press Alt+Super+Esc, choose it and press **Force Quit**. See
   [Force Quit](system-windows.md#force-quit).
2. **The Dock, the menu bar or the desktop's icons:** wait a moment. Each is its
   own program and starts again by itself.
3. **The whole session:** Shift+Super+Q logs you out.
4. **Nothing answers:** Ctrl+Alt+Backspace ends the session at once. Work you
   did not save is lost.
5. **Not even that:** Ctrl+Alt+F3 opens a text console. From there, follow [If
   it does not start](install-nixos.md#if-it-does-not-start).

## End the day

Ctrl+Super+Q locks the screen. Sleep, Restart, Shut Down and Log Out are in the
menu at the top left; see [Menu bar](menu-bar.md#system-menu).
