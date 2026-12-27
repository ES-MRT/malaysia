# Change your account settings

Your picture, your details, how you sign in and the accounts you use on the
internet, all in one place.

To open it, choose System Settings… in the system menu, then click your name at
the top of the sidebar.

![Settings, Your Account](../images/settings-account.webp)

| Option | What it does |
|---|---|
| [Personal Information](#personal-information) | Your picture, name, email, language and card. |
| Sign-In & Security | Your [password and fingerprints](password.md), when the lock screen asks for the password, and logging in by itself. |
| [Shell](#shell) | The program that reads what you type in the terminal. |
| [Internet Accounts](#internet-accounts) | Mail, calendars, contacts and files from elsewhere. |
| Storage | What fills the disk; see [Storage](general.md#storage). |
| Devices | This computer, which opens About, and an iPhone or iPad connected by cable. |
| Log Out… | Closes your session. It asks first, as the system menu does. |

## Personal Information

![Settings, Personal Information](../images/settings-personal-information.webp)

| Option | What it does |
|---|---|
| Picture | Opens the [picture chooser](users-and-groups.md#choose-your-picture). |
| Name, Email, Location | What the computer shows about you. |
| Language | The language the login screen starts your session in. The one of Malaysia is in [Language & Region](general.md#language--region). |
| Term of Address | Whether Malaysia speaks to you in the feminine, the masculine or the neutral. |
| Age Range | Child, Teenager or Adult. Nothing reads it yet. |
| Your Card | Your phone, birthday, gender and address. |

All of it is optional. The card is a file in your home folder that only you can
read, and Settings shares it with nobody.

## Shell

It shows the shell you use, its version and its configuration file, and the ones
installed.

1. Click Shell.
2. Choose one under Installed.

The change counts the next time you log in. In NixOS, write it in the system
configuration too, or the next update undoes it.

## Internet Accounts

Each person has their own. The files of OneDrive, Nextcloud and WebDAV show in
Fushi's sidebar.

![Settings, Internet Accounts](../images/settings-internet-accounts.webp)

1. Click Internet Accounts, then the type to add.
2. Fill in the form. For Microsoft 365 your browser opens Microsoft's own page.
3. Choose what the account is used for.

| Type | What it brings |
|---|---|
| Mail Account | Mail, with its incoming and outgoing servers. |
| Microsoft 365 | Mail, calendars, contacts and OneDrive files. |
| Nextcloud | Calendars, contacts and files. With two-factor authentication, use an app password. |
| Calendar, Contacts and Files Server | The same, from any CalDAV, CardDAV or WebDAV server. |

Google Drive is not here, since GNOME's services dropped it. To remove an account,
click it and choose Delete Account…: nothing is deleted from the server.

## See also

- [Change Users & Groups settings](users-and-groups.md)
- [Cloud accounts in Fushi](../fushi.md)
- On a Mac: [Use your internet accounts](https://support.apple.com/guide/mac-help/mh35565/mac)
