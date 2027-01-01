# Domains

A Domain is one Desktop on one display, and each can have its own
[layout](layouts.md). The Desktops keep their names: Desktop 1, Desktop 2.

## One layout for all, one for each, or rules

Settings › Desktop & Dock › Tiling › Layout of the Domains says who chooses.
It shows once Automatic tiling is on or a Domain has a layout.

| Choice | What happens |
|---|---|
| General | There is one layout. Change it in one Domain and it changes in all. |
| Individual | The general layout is where each Domain starts. Change one, and only that one changes. This is how it comes. |
| By rules | A list says which Domain gets which layout. The others take the general one. |

With **Individual**, the layout that Domains start with has the tag *Default* in
the list. Choose it, and the Domain follows the general layout again.

### Rules

![The list of rules, with two of them](../images/settings-desktop-dock-rules.webp)

1. Choose By rules, press Edit… beside Rules, and then Add Rule.
2. Say on which display, on which Desktop and with which layout. Any and All
   leave one open.

When two rules cover the same Domain, the more precise one wins: a display and a
Desktop, then a display, then a Desktop, then the general layout.

Choose a layout from the menu bar and it becomes the rule of that Domain.

While a rule names a Desktop by its number, the Desktops do not rearrange
themselves by use: if they did, the rule would change Desktop.

## In Expansion

![Expansion with four Domains, each with its layout under it](../images/tiling-expansion.webp)

Each thumbnail shows its windows as they are. The button under it says the
layout of that Domain; press it to choose another without going there.

A hidden window, such as a tab that is not the active one, shows apart, so you
find it at a glance. A [ribbon](layouts.md#ribbon) is seen whole, and a white
frame marks what is on the screen.

Drag a window onto another thumbnail and it takes its place in that Domain's
layout.

## One under another

![Expansion with the Domains at the left](../images/tiling-expansion-vertical.webp)

Settings › Desktop & Dock › Expansion › Arrange Domains puts them beside each
other, as they come, or one under another. Then:

- The thumbnails are at the left of Expansion.
- Three fingers up or down change Domain. Four fingers up open Expansion. With
  other fingers chosen in Settings › Trackpad, Expansion takes one more.
- Ctrl+Left and Ctrl+Right still go to the one before and the one after.

It goes well with Ribbon, which already moves sideways.

## Several displays

Each display has its own layout on each Desktop. A window you drag to another
display joins the layout there. Unplug a display and its windows join the one
that stays. Plug it again and its Desktops have their layouts as before; the
windows stay where they are.
