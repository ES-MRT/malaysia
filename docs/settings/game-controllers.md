# Change game controller settings

See each controller you connect, test it, and decide what its buttons, sticks,
triggers and vibration do, for every app or only for one game. A racing wheel
with its pedals and shifter counts as one controller.

To open it, choose System Settings… in the system menu, then click Game
Controllers in the sidebar. With nothing connected it says so and lists the
controllers it knows.

## The list

Each controller shows its drawing, as symmetric as the controller itself, with
its bumpers raised on the shoulders and its triggers peeking out behind them,
how it is connected, its player number and its battery. Click one to open its page
inside the pane; the back arrow returns.

| Option | What it does |
|---|---|
| Vibration | Lets any controller vibrate. |
| Home button opens | Nothing, Game Mode, Haibara or an app. |
| Move around the system | Lets a controller move through menus and windows when no game is in front. |
| Turn off when idle | After 5, 15, 30 or 60 minutes, or never. |
| Show the battery in the menu bar | Adds a [controller to the menu bar](../menu-bar.md#read-the-status-items) that fills with the lowest charge of the controllers that report one. |
| Share button | What a press, a hold and a double press do: a screenshot, a recording, the last seconds of play, or nothing. |
| Settings for an app | An app with its own settings uses them while it is in front; the rest follows All apps. |
| Profiles | Named sets of settings. A controller, or an app, uses one. |

Supported Controllers shows every kind Settings recognises. Link a Controller…
opens Bluetooth.

## A controller's page

The drawing follows what you press: buttons light up, the sticks move and the
triggers fill by how far they are pressed. It takes the accent color, or the
family's colors with Multicolor. Identify vibrates the controller and blinks its
lights. Settings for chooses All apps or one app, and Profile which set it uses.

| Tab | What it has |
|---|---|
| Buttons | What each button does: its own action, another button, a key, a click, a screenshot, a recording, Game Mode, Haibara, volume, or nothing. Pressing a button highlights its row. Read the buttons as: as printed, or the Nintendo layout swapped. |
| Sticks and triggers | For each stick the dead zone, the outer zone, the response curve and inversion, drawn over the live reading; where the triggers start and end, their curve, and reading them as buttons; the touchpads and the motion sensor where there are. |
| Vibration | Intensity, a test of each motor and of all of them, and whether it vibrates on connecting or with notices. |
| Test | Every reading at once: the sticks with their last ten seconds, the triggers, the buttons held, the reports per second, the latency, the drift of a stick left alone; Save writes it to a text file in Documents. |

Rows only one kind has appear under its own heading: the lights of the
DualSense and DualShock 4, the paddles and trigger stops of the Elite, the C
button and grips of the Switch 2 Pro Controller, the grips and quick access
button of the Steam Controllers.

## A racing wheel

The wheel is drawn by its model, in one of six styles, and turns as you turn it.
An unknown wheel uses the first.

| Tab | What it has |
|---|---|
| Wheel | Which parts are connected and whether to join them into one controller; the total rotation from 180° to 1080°, or the one the game asks; the centre; the dead zone; the response; the soft stop and inversion. |
| Pedals | The three pedals live, with where each starts and reaches the end, its curve and inversion; the force for a full brake on load-cell pedals; the clutch bite point; throttle and brake on one axis; an automatic clutch. Calibrate… records how far each pedal goes. |
| Shifter | Paddles, sequential, H pattern or automatic with P R N D, each drawn with where the lever is now; the gears, the reverse position, a required clutch, neutral on release; Identify gears… learns which button is each gear; the handbrake. |
| Force | Force feedback on or off, the force sent over the last ten seconds, the total, centring, damping, friction, minimum force and road effects, inversion, tests that turn the wheel, and Stop, which ends every force at once. |
| Buttons | What each button and paddle does, as on a controller. |

## What a controller does for the system

- **Move around the system.** While no game has the controller open, the d-pad
  presses the arrow keys, A presses Return and B presses Escape; on a Nintendo
  controller A is the right button. When a game opens the controller, these
  buttons go to the game again.
- **Home.** Turns Game Mode on or off, or opens Haibara. Set to Nothing, Home
  reaches the game.
- **Share.** Share, Create on a PlayStation controller or Capture on a Nintendo
  one: a press takes a screenshot, a hold starts or stops a recording of the
  screen, and two quick presses save the last seconds of play, through the
  shortcuts set in Keyboard. With all three set to Nothing, the button reaches
  the game.
- **Turn off when idle.** A controller linked by Bluetooth that is not used for
  the chosen time is disconnected, which turns it off. A stick resting near its
  centre is not use. A controller on a cable or a wireless receiver stays on.
- **Touchpad as mouse.** The DualShock 4 and DualSense touchpad moves the
  pointer and clicks, with the Trackpad settings, only while this is on. On a
  Steam Controller, a pad set to Mouse moves the pointer and its click is a left
  click; the pointer also follows the tracking speed and primary button set in
  [Mouse](mouse.md), which does not list it as a mouse of its own. The pad's
  other modes, D-pad, Stick and Scroll wheel, are stored but not applied yet.
- **Motion.** Off, games read nothing from the motion sensor. On a Steam
  Controller it can wait for a finger on the right pad, or for the right stick
  to leave its centre, because Linux does not report a finger on the stick.

The service knows that a game has the controller open by watching its copy with
inotify, as KWin's game controller plugin does. It turns a controller off with
BlueZ's `Device1.Disconnect`, which any user may call, finding it by the
address the kernel gives the controller. It lets the desktop have the touchpad
and the motion sensor, or holds them so that nobody reads them; Malaysia's udev
rule gives the person at the seat those two devices for that.

Not verified yet: turning off when idle, because the box has no Bluetooth; a
recording started or stopped by holding Share; and the udev rule on a real
controller. Home set to Other app does nothing, because Settings cannot choose
the app yet.

## How the settings reach games

The `malaysia-gamepads` service, started with the session, holds each controller
and offers games a copy with the same name and USB id, so games and Proton find
it as they would the controller. Through the copy it applies the profile of the
app in front: the buttons, the dead zones and curves, the pedals, the wheel's
centre and rotation, and the strength of vibration and force feedback. It knows
the app in front from the compositor's list of windows.

Games that read the controller directly, through SDL's HIDAPI drivers or Steam
Input, skip the copy, and Steam Input may then see the controller twice.

## Lights and adaptive triggers

The profile also sets the controller's lights: the colour of the light bar on a
DualSense or DualShock 4, the player number on the DualSense's five lights, the
Switch Pro Controller's four and the ring of an Xbox 360 controller, and how
bright the Switch Pro Controller's Home button glows. Automatic numbers the
controllers in the order they connected. Identify blinks the lights and leaves
them as they were.

On a DualSense, Adaptive triggers By game leaves the resistance to the game;
Soft halves the force of what a game asks; Off ends the resistance and keeps
what a game asks later at an eighth of its force. Haptic response sets how
strong the haptics and the rumble are, in eighths. Both are applied when the
controller connects and when the profile in front changes them.

`malaysia-gamepads` writes the lights to the files the kernel's drivers offer
under `/sys/class/leds`: `multi_intensity` and `brightness` of
`<input>:rgb:indicator` and `<input>:white:player-1…5` from `hid-playstation`
for a DualSense, `<input>:red`, `:green`, `:blue` and `:global` for a
DualShock 4, `<device>:green:player-1…4` and `:blue:player-5` (Home) from
`hid-nintendo`, and `xpad<n>` from `xpad`; the drivers turn them into the
controller's own reports. No driver offers the triggers, so the service writes
the DualSense's output report to its `/dev/hidraw` node, as SDL and Steam do:
report 0x02 over USB, and 0x31 with its tag and a CRC-32 seeded with 0xA2 over
Bluetooth. The report marks as changed only the two trigger effects (effect
0x05, off) and the motor power byte (trigger and haptics reduction, 12.5 % a
step), so the light bar, the player lights and the rumble that
`hid-playstation` keeps sending stay as the driver set them, and the driver
never sends trigger effects that could undo the service's.

Seen only with controllers emulated through `/dev/uhid` and bound by the
kernel's own `hid-playstation` and `hid-nintendo` (`gamepad-lab drivers all`).
Not seen on a real controller, nor the Xbox 360 controller's ring, which
`xpad` drives over USB and uhid cannot emulate, nor the touchpad's haptic
steps.

## Permissions

`70-malaysia-gamepads.rules` gives the person at the seat `/dev/uinput` and the
DualSense's `hidraw` node with `uaccess`, as Steam's `60-steam-input.rules`
does. logind's access lists reach device nodes but not files in `/sys`, so the
rule makes the `brightness` and `multi_intensity` files of the lights of
`hid-playstation`, `hid-nintendo` and `xpad` writable by every user of the
computer: anyone logged in can change a controller's lights, and nothing else.
The rule calls `@chmod@`, which a package replaces with the path to `chmod`, as
the flake does.

## The controller's sound

A DualShock 4 or DualSense plugged in with a cable is also a sound card, and
Sound lists it like any other output and input. Controller speaker sets how
loud the DualShock 4 plays; over USB it plays through its headphone jack.
Controller microphone off mutes the DualSense's microphone for every app. Both
are applied when the controller connects and when the setting changes, so
a volume changed in Sound stays until then. The mute button keeps working on
its own: the kernel mutes the microphone inside the controller and lights the
button, which the system can neither read nor light.

`malaysia-gamepads` finds the controller's output and input in PipeWire by
their `sysfs.path`, which sits under the same USB device as the controller,
and sets them with `pactl`. It waits up to ten seconds for PipeWire to list
them after the controller appears. Over Bluetooth the kernel gives these
controllers no sound card, so both settings do nothing there.

## Compared with other apps

Each of these apps was read from its own documentation. Settings has what fits
a system pane; the rest stays with them.

| App | What Settings also has | What stays with the app |
|---|---|---|
| Steam Input | Remapping, Nintendo layout, dead zones, curves, vibration strength, lights, per-game settings | Action sets, layers, mode shifts, radial and touch menus, gyro to mouse, flick stick, turbo and chorded activators |
| SDL controller database | Same name and id on the copy, so a game's mapping still applies | Writing mappings, per-game hints |
| jstest-gtk | Live axes and buttons, calibration, dead zone, inversion | Reordering axes on the old joystick devices |
| Oversteer | Rotation, combined pedals, centring, force gain and per-effect strength, profiles per game, clipping shown in the graph | Emulation modes, the rev lights |
| Input Remapper | Holding the device and offering a copy, buttons to keys or clicks, axis dead zone and curve | Macros, key combinations, axes to mouse movement |
| AntiMicroX | Buttons to keys and clicks, profile per app in front | Macros, sets, mouse movement from sticks |
| evtest | The Test tab: every event, its rate and latency | The raw dump and `--query` |

## Brands

Brand names such as Xbox, PlayStation, Nintendo Switch and Steam Controller only
say which controller is meant: Malaysia is not related to their owners. See
[Trademarks](../../README.md#trademarks).

## See also

- [Change Keyboard, Mouse, Trackpad and controller settings](keyboard-and-pointers.md)
- [Change Game Mode settings](game-mode.md)
