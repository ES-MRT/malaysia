# Change mouse settings

See each mouse you connect, test its buttons and wheel, and decide what every
button does, for all apps or only for one. Buttons the mouse did not announce
are found when you press them.

To open it, choose System Settings… in the system menu, then click Mouse in the
sidebar. Link a Bluetooth Mouse… at the bottom opens Bluetooth.

![Settings, Mouse](../images/settings-mouse.webp)

## The pane

| Section | What it does |
|---|---|
| Mice | Each connected mouse with its drawing, how it is connected and how many buttons it has, or its battery. Click one to open its page. |
| General | Tracking speed, pointer acceleration, natural scrolling, secondary click and scrolling speed, for every mouse. |
| Per App | All Apps, then each app with buttons of its own. + adds an installed app, − removes it, Open shows its buttons on the first mouse's page. |

An app's own buttons apply on their own while that app is in front; a button it
leaves at Default does what the mouse does.

## A mouse's page

The top shows the mouse's drawing with a number on each button it confirms, as
in the Buttons tab, and on the tilting wheel (6) or thumb wheel (8) only when the
mouse has one, as in the Wheel tab;
beside it, aligned on one left edge, its name, how it is connected, its battery
how many buttons were found, and how many of them have no place on the
drawing and are only in the list. Back (4) is the side button nearer the palm
and forward (5) the one nearer the tip, as Logitech's G502 HERO and G502 X
guides number them.

| Drawing | When |
|---|---|
| Trackball | HID++ says trackball (type 5), or the name the mouse gives has «trackball» |
| Vertical mouse | the name the mouse gives has «vertical» |
| Thumb wheel | HID++ finds a thumb wheel (`0x2150`), or, unasked, an MX Master |
| Gaming, role-playing | a keyboard interface beside the mouse; role-playing once a side key is pressed |
| Mouse with side buttons | back or forward among its buttons |
| Not recognized | everything else: a plain, symmetric mouse with only the buttons it confirms (the wheel, its tilt, back and forward) |

The name is the one the mouse gives over HID++, or the product name it
reports to the kernel; a trackball or vertical mouse whose name says neither,
as many do, is drawn by its buttons. A vertical mouse's top button and a
trackball's precision button are numbered (6 and 7) only when the mouse lists
the speed switch among its controls (`0xED` DPI Change or `0xFD` DPI switch, in
Logitech's list of control IDs); the mouse handles it itself. Identify a
Button… waits for a press, says how it reaches the system (for example
`BTN_TASK`), lets you name it and choose what it does. Settings for chooses
whether the tabs change All Apps or one app; Add an App… adds one from the
installed apps.

![A mouse, Buttons](../images/settings-mouse-buttons.webp)

![A vertical mouse](../images/settings-mouse-vertical.webp)

![A trackball, with the precision button it handles itself](../images/settings-mouse-trackball.webp)

![A mouse Settings does not recognize, with two buttons that are only in the list](../images/settings-mouse-not-recognized.webp)

### Which buttons a mouse shows

The list, the drawing and the count of buttons found come from the same
buttons: left, right and the wheel's click, the ones the mouse lists itself,
and those you press.

A Logitech mouse that speaks HID++ 2.0 is asked, through its hidraw node, for
its name and type (Device Type and Name, `0x0005`), its controls (Special Keys
and Mouse Buttons, `0x1b04`: back, forward and tilt; virtual controls are left
out) and whether it has a thumb wheel (`0x2150`). Its own name replaces the
kernel's, a thumb wheel gives the ergonomic drawing, and a trackball says
Trackball under its name. Settings asks each connected mouse once, on a thread
of its own, and keeps the answer until the mouse is unplugged; until then the
pane shows what the kernel says.

Otherwise the buttons the kernel announces are used, but not behind a receiver.
The driver of Unifying and Lightspeed receivers (`hid-logitech-dj`) declares 16
buttons and a horizontal wheel for every mouse paired to it, and a Bolt
receiver (`046d:c548`), which that driver does not take in Linux 7.4, shows up
with its own name, its keyboard and its buttons. A mouse whose HID device sits
under another HID device, or that answers only in a receiver slot (1 to 6,
where Logitech's HID++ 2.0 example looks for devices), is behind a receiver: it
shows only the buttons it lists and those pressed, and the receiver's keyboard
does not make it a gaming mouse. Other brands publish no way to ask, so the
kernel's buttons are used for them. Settings stay stored under the vendor and
product the kernel reports, so a mouse behind a Bolt receiver keeps the
receiver's, as before.

Two mice paired to one Bolt receiver reach the system through the receiver's
single mouse device, so their presses cannot be told apart: Malaysia then
asks neither, shows the plain buttons and sends no settings.

![Identify a Button…](../images/settings-mouse-identify.webp)

![Settings for all apps or one](../images/settings-mouse-settings-for.webp)

| Tab | What it has |
|---|---|
| Buttons | One row per button with what it does: Default, a click, Back or Forward, Mission Control, app windows, the desktop, the desktop on either side, brightness, volume, media, Haibara, Fushi, a screenshot, an app, a keyboard shortcut, an own command, hold and move, or no action. Pressing a button jumps to its row. Buttons the mouse handles itself say Handled by the mouse. Repeat while held keeps brightness and volume going. Restore Buttons puts them back. |
| Wheel | Scrolling speed for this mouse, natural scrolling as in Mouse, natural or reversed, smooth scrolling, what tilting the wheel or the thumb wheel does (scroll sideways, volume, brightness, tabs, desktops, zoom, nothing), inverting the thumb wheel (only on mice that have one), and free spin. |
| Test | The last button pressed with its code, the wheel's steps and fine steps, the movement without acceleration, and every button marked Responded once pressed. A button seen here for the first time is added to the list. |
| Speed and Lights | Only on mice Malaysia can change: speed levels, lights and report rate, each shown only when the mouse has it. |

Below the tabs, Forget This Mouse… asks first, then puts everything changed for
that model back as it comes. An app chosen with Open an App… is picked from a
list beside the row, which goes away once an app or another action is chosen.
If the mouse disconnects while its page is open, Settings goes back to the list,
and what was changed stays.

![Forget This Mouse… asks first](../images/settings-mouse-forget.webp)

![What a button can do](../images/settings-mouse-actions.webp)

![Open an App…, with the apps to choose from](../images/settings-mouse-open-an-app.webp)

![A mouse for games, with a button for each side key](../images/settings-mouse-gaming.webp)

![An ergonomic mouse, with buttons it handles itself](../images/settings-mouse-ergonomic.webp)

![A mouse, Wheel](../images/settings-mouse-wheel.webp)

![An ergonomic mouse, Wheel, with its thumb wheel and free spin](../images/settings-mouse-ergonomic-wheel.webp)

![A mouse, Test](../images/settings-mouse-test.webp)

![A mouse, Speed and Lights](../images/settings-mouse-speed.webp)

Three of the uses open a sheet:

![Keyboard Shortcut…](../images/settings-mouse-shortcut.webp)

![Own Command…](../images/settings-mouse-command.webp)

![Hold and Move…](../images/settings-mouse-hold-and-move.webp)

In Speed and Lights:

| Option | What it does |
|---|---|
| Level in use | Which of the speed levels the pointer has now. The slider below sets its dots per inch. |
| Add a Level | Up to five. |
| Color | Accent color, Multicolor or Off. |
| Effect | Steady, Breathe, Wave or On press. |
| Brightness | How strong the lights are. |
| Turn the lights off with the display | They come back with it. |
| Report rate | How many times a second the mouse says where it is. |

An own command runs as you, in your home folder, without administrator rights;
it can show a notice when it ends, which says why if it failed. Try Now runs it
from the sheet. Hold and move gives the button five uses: a plain press, and a
movement up, down, left or right past a distance you choose; the pointer stays
still meanwhile.

## Settings the mouse keeps

Logitech mice that speak HID++ 2.0 take these from Malaysia when you change
them, again each time the mouse connects, and the lights also when the display
sleeps and wakes. An option you never changed is never sent, so the mouse keeps
its own.

| Option | What the mouse gets |
|---|---|
| Speed level in use | Its dots per inch, the closest value the sensor allows (Adjustable DPI, `0x2201`). |
| Report rate | 125 to 1000 Hz, the closest the mouse allows (Adjustable Report Rate, `0x8060`); faster rates need Extended Report Rate. |
| Free spin | Fast spin is SmartShift at the mouse's own threshold; Always is free spin; Never keeps the steps (SmartShift `0x2110`, or `0x2111` with tunable torque). |
| Lights | Each zone (Color LED Effects, `0x8070`): Steady is a fixed color, Breathe breathing, On press a ripple, Wave and Multicolor a color cycle, Off and the sleeping display turn it off; the color is the accent and brightness scales it. |

A mouse with onboard profiles (`0x8100`) is put in host mode first, because it
takes a speed or a report rate only there; until it is unplugged its own
profile no longer applies.

Not sent yet: the other speed levels that the mouse's own button cycles and
Save on the mouse, which both mean writing its onboard profiles; Extended
Adjustable DPI (`0x2202`) and Extended Report Rate (`0x8061`) of newer mice,
and RGB Effects (`0x8071`). Razer, SteelSeries, Corsair, Roccat, Glorious and
Zowie publish only lighting SDKs, not the protocol of their mice, so their
mice show none of these options. Checked only with simulated mice: a real
mouse, a real receiver and Bluetooth are not verified. The gesture, wheel-mode and
speed buttons that a mouse handles itself are shown but cannot be changed.

## How it works

The settings live in the `mouse` domain. Beside the general keys, `models`
holds one table per model, named by its USB vendor and product
(`046d:b034`), and `apps` one table per app id.

| Key | Default | Meaning |
|---|---|---|
| `models.<model>.seen` | none | Buttons found by pressing them. |
| `models.<model>.names.<code>` | none | A name you gave a button. |
| `models.<model>.buttons.<code>` | Default | What a button does; `do` names the action, `with` carries an app id, keys, a command or the hold-and-move table. |
| `models.<model>.repeat` | true | Brightness and volume repeat while held. |
| `models.<model>.scroll-speed` | the general one | Scrolling speed of this mouse. |
| `models.<model>.natural` | `as-mouse` | `as-mouse`, `natural` or `reversed`. |
| `models.<model>.smooth-scrolling` | true | Use high-resolution wheel steps. |
| `models.<model>.sideways` | `scroll` | Tilt or thumb wheel: `scroll`, `volume`, `brightness`, `tabs`, `spaces`, `zoom`, `nothing`. |
| `models.<model>.invert-sideways` | false | Invert the thumb wheel. |
| `models.<model>.free-spin`, `speed-levels`, `speed-level`, `light-color`, `light-effect`, `light-brightness`, `lights-off-with-display`, `report-rate` | fast, 800/1600/3200/6400, 1, accent, steady, 0.7, true, 1000 | Sent to the mouse once set; see Settings the mouse keeps. |
| `models.<model>.save-on-mouse` | true | Stored only. |
| `apps.<app>.buttons.<code>`, `apps.<app>.sideways` | none | The app's own buttons and tilt; they win over the model's while the app is in front. |

The compositor looks up each button press by the app in front, the mouse's
model and the button code, before any app sees it. Clicks are remapped in
place; shortcuts run only where the same keyboard shortcut would, and the rest
does nothing while the screen is locked. Apps open through the shell; keys are
sent as a separate keyboard, so they do not lift keys you hold, in the layout in
use; a command runs with the compositor's own display. A button with Default
passes through unchanged.

A mouse for role-playing games has a second, keyboard interface on the same
USB device that sends the keys 1 to `=` for its side buttons. Malaysia treats a
keyboard with the same vendor and product and the same USB port (the part of
`phys` before the last `/`) as part of the mouse, as libinput's device groups
do: its keys show as Side button 1 to 12, and type their digits until you give
them an action.

Settings hears the mouse through the compositor's `org.malaysia.Mouse1`
D-Bus interface, which only Malaysia's own programs may call. Each call keeps
the compositor listening for two seconds; while nobody listens, a press costs
one atomic read. While Settings is in front and listening, presses and the
wheel are reported; a button with its own action is kept from the app, so
testing it does not trigger the action, while buttons at Default still work,
so a secondary or middle click keeps working in Settings and the Dock.

The compositor talks to the mouse from a thread of its own, through the
mouse's `/dev/hidraw` node: the one of the same HID device or of another
interface of the same USB device, whichever answers the HID++ ping. A mouse
that does not answer at the cable's index (`0xff`) is looked for in the
receiver's slots, and is used when exactly one pointing device answers.
Settings asks the same node which features and buttons the mouse has. `70-malaysia-mice.rules`
gives the person at the seat access to Logitech hidraw nodes (`uaccess`), as
Solaar's rule does; it also covers Logitech keyboards' raw reports.

## Test without a mouse

`mouse-lab hold [--screen WIDTHxHEIGHT]` creates, through uinput, a
three-button mouse, a plain USB mouse with tilt, `BTN_TASK` and `BTN_0`, a five-button mouse with tilt and high-resolution wheel, an
MX Master-style mouse with `BTN_TASK` and extra codes, a role-playing mouse
with its keyboard interface, a QEMU-style absolute tablet and a keyboard, and
keeps them until stopped. Other calls reach it through
`$XDG_RUNTIME_DIR/malaysia/mouse-lab.sock`: `press five side`, `press mmo key3`,
`scroll five -2`, `scroll five 1 sideways`, `move three 40 0`, `click 640 400`, `drag 10 10 300 200`,
`type hello`, `keys ctrl+shift+super+3`. It needs write access to
`/dev/uinput`.

`mouse-lab hidpp-check` creates, through `/dev/uhid`, Logitech mice that
answer HID++ 2.0 themselves: a G502 with DPI, report rate, lights and onboard
profiles; an MX Master with DPI, SmartShift with torque, controls and a thumb
wheel; an MX Anywhere over Bluetooth; a Bolt-style receiver (`c548`) with a
keyboard, a 16-button mouse collection and an MX Anywhere in slot 2; and
another receiver with a 3-button mouse in slot 1; a vertical mouse and a
trackball that list their speed switch. `mouse-lab hidpp-hold SECONDS FOLDER`
keeps them for a desk instead; a file `PRODUCT.press` in that folder holding a
button number (4 is back) makes that mouse press and release it. Beside them come a mouse of
another brand and a Logitech mouse that never answers. It checks what Settings
finds on each, before and after asking, that no question takes a second, that
each keeps its model key, and what reaches them as options are stored, in a
settings folder of its own. It needs `/dev/uhid` and the hidraw nodes the
kernel makes for them.

## See also

- [Keyboard, mouse, trackpad and controllers](keyboard-and-pointers.md)
- On a Mac: [Mouse settings](https://support.apple.com/guide/mac-help/mh29222/mac)
