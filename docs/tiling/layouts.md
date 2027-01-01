# Layouts

How each layout places the windows of a [Domain](README.md#two-words). Choose
one from the icon in the menu bar, from Window › Domain, or in Settings ›
Desktop & Dock › Tiling.

## Floating

![Windows over one another, each with its own place and size](../images/tiling-floating.webp)

The traditional desktop, and how every Domain starts. Windows overlap, you move
and resize them by hand, and [dragging one to an
edge](../windows.md#tile-windows) still gives it half or a quarter of the
screen.

When a Domain goes back to Floating, each window returns to the place and size
it had before.

## Main and Stack

![A main window at the left and two more in a column](../images/tiling-main-and-stack.webp)

The first window is the main one and takes a little over half of the screen. The
others share the column beside it. Settings › Desktop & Dock › Tiling › Main
window width goes from 30 to 75 %, or drag the edge between the two.

## Columns

![Three windows side by side, equally wide](../images/tiling-columns.webp)

Every window has the whole height and the same width.

## Grid

![Five windows in two rows](../images/tiling-grid.webp)

Rows and columns, as square as they can be. When the last row has fewer windows,
they are wider.

## Spiral

![Four windows, each half the size of the one before](../images/tiling-spiral.webp)

Each new window takes half of the place of the last one, first to the right and
then below.

## Ribbon

![A row of windows that goes on past both edges](../images/tiling-ribbon.webp)

A row of windows, each half the screen wide. The active one goes to the middle
and its neighbors peek out at the sides. Go to another one and the row slides.

Each Domain has its own ribbon, and it is where you left it when you come back.
[Expansion](domains.md#in-expansion) shows the whole row, with a white frame on
the part you see on the screen.

## One at a Time

![One window that fills the screen](../images/tiling-one-at-a-time.webp)

Only the active window is on the screen. Go to another with Super+Tab, the Dock
or the [keys](controls.md#keys).

## Options for all of them

![Settings, More Tiling Options](../images/settings-desktop-dock-tiling-options.webp)

They are in Settings › Desktop & Dock › More Tiling Options, which shows while
Automatic tiling is on. A Domain that tiles on its own follows them too.

| Option | What it does |
|---|---|
| Between windows, To the edge of the screen | The free space, from 0 to 40 points. To the edge it is 18, what a window has with the [frame](frame.md) on. The frame counts in it, so at the sides the windows stay where they are when it comes or goes. |
| Remove gaps when there is only one window | A window on its own fills the whole place. |
| Show a border around it | A line around the active window, 1 to 8 points wide, in the theme color, another or your own. It fades in and out as you change window. |
| Darken the other windows | The active one stands out. |
| Activate a window when the pointer moves over it | The window under the pointer is the active one, with no click. |
| Show title bars | The bar that Malaysia draws. Apps that draw their own keep it. |
| Show the close, minimize and zoom buttons | The red, yellow and green buttons. |

The border, the darkening and the buttons reach the loose windows of a Domain
that tiles too, Settings among them. In a Domain in Floating every window stays
as always. One app can have [its own look](controls.md#rules-for-one-app).

Where a new window goes is in Desktop & Dock › Tiling › Put new windows: at the
end, as the main one, or next to the active one.
