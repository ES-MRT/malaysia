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
| [Storage](#storage) | What fills the startup disk. |
| [Date & Time](#date--time) | The clock and the time zone. |
| [Language & Region](#language--region) | The language, and how dates and numbers are written. |
| [Login Items](#login-items) | The apps that open by themselves. |

## About

The name of the computer, which you can change, its chip, graphics and memory, the
system, the kernel, when it last started, and its displays and disks.

![Settings, About](../images/settings-about.webp)

## Storage

What fills the startup disk, by kind of file.

In NixOS, Previous System Versions counts the versions you can go back to. To
delete them, click Clean Up…. **It cannot be undone,** and it asks for an
administrator. It keeps the current version, the one that is running, the one the
computer started with and the one before the current.

## Date & Time

| Option | What it does |
|---|---|
| Set time and date automatically | Takes the time from the internet. Turn it off to use Set…. |
| 24-hour time | Writes 16:30 in place of 4:30 PM. |
| Time zone | Choose a city. |

Changing them needs systemd-timedated.

## Language & Region

| Option | What it does |
|---|---|
| Preferred language | The language of the desktop: English or Spanish. |
| Region | How dates, numbers and currency are shown. Apps use the new one after you log out and log in again. |

## Login Items

1. Click Add App….
2. Choose the app. It opens the next time you log in.

Removing an app that Settings added takes it off the list. An entry that you or
an app wrote in `~/.config/autostart` is kept and only turned off, with
`Hidden=true`.

## See also

- [Update the computer](../software-update.md#update-the-computer)
- On a Mac: [Change Date & Time settings](https://support.apple.com/guide/mac-help/mchlp1124/mac),
  [Change Language & Region settings](https://support.apple.com/guide/mac-help/intl163/mac) and
  [Change Login Items & Extensions settings](https://support.apple.com/guide/mac-help/mtusr003/mac)
