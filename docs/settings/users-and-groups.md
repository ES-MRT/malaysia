# Change Users & Groups settings

Give each person an account of their own, with their files, look and password.

To open it, choose System Settings… in the system menu, then click Users & Groups
in the sidebar. Changes ask for an administrator.

![Settings, Users & Groups](../images/settings-users.webp)

| Option | What it does |
|---|---|
| Add User… | Makes an account. |
| Add Group… | Makes a [group](#add-a-group), if the system has `groupadd`, `gpasswd` and `groupdel`. |
| The picture of a user | [Changes it](#choose-your-picture). |
| The ⓘ of a user | Their [name, password, time limits](#change-a-user), and whether they may administer the computer. |
| The ⓘ of a group | Its members, and deleting it. |
| Automatically log in as | Logs that person in when the computer starts, without a password. It starts at Off, and shows where the login screen is GDM or LightDM. |
| Internet Accounts | Opens [yours](account.md#internet-accounts). Each person adds their own. |

Where NixOS fixes the accounts in its configuration, the pane says so in place of
Add User….

### Add a user

![Add a user](../images/settings-users-add.webp)

1. Click Add User….
2. In New Account, choose Standard, where it starts, or Admin.
3. Type the full name. The account name fills in by itself, and you can change it.
4. Type the password twice and click Create User.

| Kind | What they can do |
|---|---|
| Admin | Change the system and other users. |
| Standard | Change only what is theirs. |

### Change a user

![The details of a user](../images/settings-users-info.webp)

| Option | What it does |
|---|---|
| User Name | The full name that shows on the screen. |
| Change…, or Reset… for another person | Changes the password. After a reset, that person's login keyring keeps the old one. |
| Allow this user to administer this computer | Makes them an administrator. You cannot remove yourself, nor the last administrator. |
| Time limits | See [Limit someone's time](#limit-someones-time). Only for another person who is not an administrator. |
| Delete User… | See [Delete a user](#delete-a-user). It does not show for you or for the last administrator. |

![Reset the password of another person](../images/settings-users-password.webp)

### Limit someone's time

The ⓘ of a user who is not an administrator has Time limits:

| Option | What it does |
|---|---|
| Daily limit | How long they may use the computer each day, from 15 minutes to 8 hours. It starts at No limit. |
| Bedtime | Keeps it locked between two times, From and To. It starts off, with 9:00 PM and 7:00 AM. |

Five minutes before the time is up they get a notification. Then their
screen locks, and the password does not open it until there is time again. The
screen also locks when the count of their time cannot be saved. If the file with
the limits is damaged, it stays locked until an administrator sets them again; if
`time-used.toml`, their count, is damaged, until an administrator sets No limit or
deletes that file.

The limit itself is the administrator's and they cannot change it, but their own
session keeps the count: someone who opens a text session or deletes
`time-used.toml` gets past the daily limit. The pane says so under Time limits.

### Delete a user

![Delete a user](../images/settings-users-delete.webp)

1. Click their ⓘ, then Delete User….
2. Choose whether to keep their home folder or delete it.
3. Click Delete User.

### Change the login shell

![Advanced Options](../images/settings-users-advanced.webp)

Right-click a user and choose Advanced Options. Login Shell is the program a
terminal opens for them, from their next login. Another one might keep that person
from logging in. The user ID, group, account name, full name and home directory
show there but do not change.

### Add a group

![Add a group](../images/settings-users-group-add.webp)

1. Click Add Group…, type its name and click Create Group.
2. Click its ⓘ and turn on its members.
3. Click OK.

Delete Group…, in its ⓘ, asks first and deletes it for good.

![The members of a group](../images/settings-users-group.webp)

### Choose your picture

![Choose a character](../images/settings-users-picture-characters.webp)

1. Click the picture, here or in [Your Account](account.md#personal-information).
2. Choose a kind on the left, then the picture. Move it and zoom it in the
   circle.
3. Click Save. The sidebar, the lock screen and Fast User Switching show it.

| Kind | What it offers |
|---|---|
| Characters | 27 faces, each with 12 poses and 18 backgrounds. |
| Emoji | One on a color. |
| Monogram | Your initials, in any installed font, on one of 26 colors. |
| Camera | A photo, with Take Picture. The camera runs only while this section is open, and shows you as a mirror does. |
| Photos | The Pictures folder, or any file with Choose File… or dropped on the preview. |
| Suggestions | Twenty-four pictures drawn for Malaysia, and the ones your system has. |

![Emoji](../images/settings-users-picture-emoji.webp)

![Monogram](../images/settings-users-picture-monogram.webp)

![Camera](../images/settings-users-picture-camera.webp)

![Photos](../images/settings-users-picture-photos.webp)

![Suggestions](../images/settings-users-picture-suggestions.webp)

For a character, choose it in Characters, its face in Pose and its background in
Style.

![The poses of a character](../images/settings-users-picture-pose.webp)

![The backgrounds of a character](../images/settings-users-picture-style.webp)

- **Characters:** Mouse, Octopus, Cow, Giraffe, Shark, Owl, Boar, Monkey, Robot,
  Cat, Dog, Alien, Fox, Poop, Pig, Panda, Rabbit, Rooster, Unicorn, Lion, Dragon,
  Skull, Bear, Tiger, Koala, T-Rex and Ghost.
- **Poses:** Calm, Happy, Very Happy, Proud, Wink, Tongue Out, Surprise, Kiss,
  Pout, Raised Brow, Annoyed and Angry.
- **Styles:** Light Gray, Light Purple, Light Blue, Light Pink, Light Yellow,
  Light Green, Light Red, Light Orange, Lavender, Slate Blue, Pale Teal, Magenta,
  Cyan, Mint, Stone, Sand, Sage and Dark Gray.

## See also

- [Several people on one computer](../lock-and-login.md#several-people-on-one-computer)
- On a Mac: [Change Users & Groups settings](https://support.apple.com/guide/mac-help/mtusr001/mac) and
  [Add a user or group](https://support.apple.com/guide/mac-help/mchl3e281fc9/mac)
