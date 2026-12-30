# Change General settings

What this computer is, what fills its disk, its date and language, and the apps
that open when you log in.

To open it, choose System Settings… in the system menu, then click General in the
sidebar.

![Settings, General](../images/settings-general.webp)

| Option | What it does |
|---|---|
| [About](#about) | The computer and its system. |
| [Software Update](../software-update.md) | Newer versions of the system and of Flatpak and Snap apps, and going back. While one waits, the sidebar says so under your name. |
| [Storage](#storage) | What fills each disk. |
| [Date & Time](#date--time) | The clock and the time zone. |
| [Language & Region](#language--region) | The language, and how dates and numbers are written. |
| [Login Items](#login-items) | The apps that open by themselves. |

## About

What this computer is. Only its name can be changed here.

![Settings, About](../images/settings-about.webp)

| Row | What it says |
|---|---|
| Name | How other devices on the network see the computer. Type another and press Return. On NixOS the name comes from the configuration of the system, so the change is refused and the page says so. |
| Chip, Graphics, Memory | The processor, the graphics cards and the memory. |
| Serial number | Shows only if the system lets you read it. |
| Operating System | The system and its version, the Linux kernel, the version of Malaysia and when the computer last started. |
| Displays | Each display with its resolution. Click one to open [Displays](../displays.md). |
| Storage | Each disk with its free space. Click one to open [Storage](#storage). |

## Storage

How much of each disk is used and how much is free. The disk with your files also
says what fills it: Documents, Downloads, Pictures, Music, Movies, Trash, and
System Data and Others, which is the rest. A folder with less than 1 MB is not
listed. The page only shows sizes; to free space, delete files in
[Fushi](../fushi.md).

![Settings, Storage](../images/settings-storage.webp)

In NixOS, Previous System Versions counts the versions you can go back to. To
delete them, click Clean Up…. It asks first and says which versions go and which
stay. **It cannot be undone,** and it asks for an administrator. It keeps the
current version, the one that is running, the one the computer started with and
the one before the current.

## Date & Time

![Settings, Date & Time](../images/settings-date-time.webp)

| Option | What it does |
|---|---|
| Set time and date automatically | Takes the time from the internet. It shows only if the system has a service for it. |
| Date and time | Shows while the option above is off. Set… opens a sheet with the date and the time; Set there changes the clock. |
| 24-hour time | Writes 16:30 in place of 4:30 PM, in the menu bar, the lock screen, the widgets and Settings. Off at first. |
| Time zone | Change… opens a list of cities with a search field. Pick one and click Choose. |

![Settings, set the date and time](../images/settings-date-time-set.webp)

![Settings, choose a time zone](../images/settings-date-time-zone.webp)

All but 24-hour time need systemd-timedated. Without it the page says so.

## Language & Region

![Settings, Language & Region](../images/settings-language-region.webp)

| Option | What it does |
|---|---|
| Preferred language | The language of the desktop: Automatic, which follows the system, Español or English. |
| Region | How dates, numbers and currency are shown. Change… opens a list like the one of time zones. Apps use the new one after you log out and log in again. |

The regions are the ones installed in the system, and the row shows only if there
is one. On NixOS the region comes from the configuration of the system, so the
change is refused and the page says so.

## Login Items

![Settings, Login Items](../images/settings-login-items.webp)

1. Click Add App….
2. Choose the app in the list, or type its name in the search field, and click
   Choose. It opens the next time you log in.

![Settings, choose an app](../images/settings-login-items-add.webp)

To stop an app, click Remove beside it. One that Settings added goes off the list
and nothing else changes. An entry that you or an app wrote in
`~/.config/autostart` is kept and only turned off, with `Hidden=true`.

## See also

- [Update the computer](../software-update.md#update-the-computer)
- On a Mac: [Change Date & Time settings](https://support.apple.com/guide/mac-help/mchlp1124/mac),
  [Change Language & Region settings](https://support.apple.com/guide/mac-help/intl163/mac) and
  [Change Login Items & Extensions settings](https://support.apple.com/guide/mac-help/mtusr003/mac)
