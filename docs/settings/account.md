# Change your account settings

Your picture, your details, how you sign in and the accounts you use on the
internet, all in one place.

To open it, choose System Settings… in the system menu, then click your name at
the top of the sidebar.

![Settings, Your Account](../images/settings-account.webp)

| Option | What it does |
|---|---|
| [Personal Information](#personal-information) | Your picture, name, email, language and card. |
| [Sign-In & Security](#sign-in--security) | Your password, fingerprints and lock screen. |
| [Internet Accounts](#internet-accounts) | Mail, contacts, calendars and files from elsewhere. It says Sign in again when an account needs it. |
| Family | The people who use this computer, in [Users & Groups](users-and-groups.md), with their time limits. |
| Storage | What fills the disk; see [Storage](general.md#storage). |
| Software Update | Opens [Software Update](../software-update.md), and says when an update is waiting. |
| Devices | This computer, which opens About, and an iPhone or iPad connected by cable, which opens Fushi. |
| Transfer Your Data to This Computer | Brings your files from a disk, a Windows PC, an iPhone or an iPad; see [Bring your files](../lock-and-login.md#bring-your-files). It shows only with Fushi. |
| Log Out… | Closes your session. It asks first, as the system menu does. |

## Personal Information

![Settings, Personal Information](../images/settings-personal-information.webp)

| Option | What it does |
|---|---|
| Picture | Opens the [picture chooser](users-and-groups.md#choose-your-picture). |
| Name, Email, Location | What the computer shows about you. Change… or Add… writes each one. |
| Language | The language the login screen starts your session in. Change… opens a list with a search field. The one of Malaysia is in [Language & Region](general.md#language--region). |
| Account Name, Account Type, Home Folder | The name you log in with, whether you are an administrator, and where your files are. They do not change here. |
| Term of Address | Whether Malaysia speaks to you in the feminine, the masculine or the neutral. It starts as Neutral. |
| Age Range | Child, Teenager, Adult or Not Set. It is stored, and nothing reads it yet. |
| Your Card | Your [phone, birthday, gender and address](#your-card). |
| Users & Groups… | Opens [Users & Groups](users-and-groups.md). |

![Change your name](../images/settings-personal-information-name.webp)

![Choose the language](../images/settings-personal-information-language.webp)

A value too long for its row ends in an ellipsis; Change… shows it whole.

### Your card

| Option | What it does |
|---|---|
| Phone | A number, written as you like. |
| Birthday | A date, not later than today. Remove takes it away. |
| Gender | Not Set, Female, Male or Other. |
| Address | Street, City, State or Province, Postal Code and Country. |

![Your birthday](../images/settings-personal-information-birthday.webp)

![Your gender](../images/settings-personal-information-gender.webp)

![Your address](../images/settings-personal-information-address.webp)

All of it is optional. The card is a file in your home folder that only you can
read, and Settings shares it with nobody.

## Sign-In & Security

![Settings, Sign-In & Security](../images/settings-account-security.webp)

| Option | What it does |
|---|---|
| Touch ID | Your [fingerprints](password.md#add-a-fingerprint). Only with a fingerprint reader. |
| Change… | Changes [your password](password.md#change-your-password). |
| Require password after display is turned off, Show user name and photo | The same as in [Lock Screen](../lock-and-login.md#lock-the-computer). |
| Log in automatically | You get in without a password when the computer starts, and so does anyone who turns it on. It shows where the login screen is GDM or LightDM, and asks for an administrator. |

## Internet Accounts

Each person has their own. A press on an account opens its page, with only what
that service allows.

![Settings, Internet Accounts](../images/settings-internet-accounts.webp)

1. Click Internet Accounts, then Add Account…. With no account yet, the services
   show at once.
2. Choose the service and sign in.
3. Turn off what you do not want to use.

![Choose a service](../images/settings-internet-accounts-add.webp)

| Service | What it brings | How you sign in |
|---|---|---|
| iCloud | Mail, contacts and calendars. iCloud Drive, Photos and Notes open on Apple's website, the only place where Apple offers them. | With an [app password](https://support.apple.com/102654), not your usual one. It needs two-factor authentication. |
| Google | Gmail, contacts and calendars. Google Drive opens in the browser. | In a window of GNOME, which opens your browser. |
| Outlook | Mail, contacts, calendars and OneDrive. | In your browser. |
| Nextcloud | Contacts, calendars and files. | With your name and password. With two-factor authentication, use an app password. |
| Other Mail Account | Mail, with its incoming and outgoing servers. | With your password. |
| Other Server | Calendars, contacts and files, from any CalDAV, CardDAV or WebDAV server. | With your name and password. |

Google shows only if GNOME's library for it is installed.

### What each service asks for

| Service | Fields |
|---|---|
| iCloud | Apple Account, App password, and iCloud Mail address only if your Apple Account uses another one. Without an iCloud Mail address, the contacts and calendars are added. Open Apple's Page is where you create the app password. |
| Google, Outlook | None: Sign In opens the browser. |
| Nextcloud | Server address, User name and Password. |
| Other Mail Account | Full name (optional), Email address, Password, User name (the email address if you leave it empty), and the Incoming and Outgoing mail server. The outgoing one is optional. Each has its Security: TLS, where it starts, or STARTTLS. |
| Other Server | Server address, User name and Password, and a switch for Calendars, Contacts and Files. They start on, and one must stay on. |

A connection without encryption is not allowed.

![Sign in to iCloud](../images/settings-internet-accounts-add-icloud.webp)

![Sign in to Google](../images/settings-internet-accounts-add-google.webp)

![Sign in to Outlook](../images/settings-internet-accounts-add-outlook.webp)

![Sign in to Nextcloud](../images/settings-internet-accounts-add-nextcloud.webp)

![Add another mail account](../images/settings-internet-accounts-add-mail.webp)

![Add another server](../images/settings-internet-accounts-add-server.webp)

### The page of an account

![The page of an Outlook account](../images/settings-internet-accounts-outlook.webp)

| Option | What it does |
|---|---|
| The switch of each thing | Uses its mail, contacts, calendars or files on this computer, or not. |
| Open in Fushi | Goes to its files. Only with Fushi. |
| Manage… | Opens the page of the service where you free or buy space. Google, Outlook and Nextcloud have it. |
| Open iCloud.com, Open in Browser | Opens what the service offers only on its website: iCloud Drive, Photos and Notes, or Google Drive. |
| Incoming mail server, Outgoing mail server | The servers of an Other Mail Account. They do not change here. |
| Sign In | Shows when the service no longer accepts the account. It asks for the password again, or opens the browser. An account added with another app is renewed there. |
| Delete Account… | Removes it from this computer. Nothing is deleted from the server. An account your system fixed does not have it. |

![The page of an iCloud account](../images/settings-internet-accounts-icloud.webp)

![The page of a Google account](../images/settings-internet-accounts-google.webp)

![The page of another mail account](../images/settings-internet-accounts-mail.webp)

![An account that needs you to sign in again](../images/settings-internet-accounts-expired.webp)

The page of an account says how much mail is unread, and how many people and
calendars it has. A number that the server does not give is left out. With files,
it also shows the space in use. Google shows the
space that Gmail tells, and iCloud none, since Apple does not tell it. When a
service does not answer, its page says so.

Notify when space is running low, in the list of accounts, warns when less than a
tenth of the space of a service is free. It starts on, and shows only with an
account that has space to tell.

## See also

- [Change Users & Groups settings](users-and-groups.md)
- [Cloud accounts in Fushi](../fushi.md)
- On a Mac: [Use your internet accounts](https://support.apple.com/guide/mac-help/mh35565/mac)
