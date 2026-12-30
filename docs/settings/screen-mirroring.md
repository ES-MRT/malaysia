# Mirror a screen

Show this screen on a TV or another computer, or let a phone show its screen
here, over your own network.

To open it, choose System Settings… in the system menu, then click Screen
Mirroring in the sidebar. The [Control Center](../control-center.md) has it too:
press Screen Mirroring and choose a device.

![Settings, Screen Mirroring](../images/settings-screen-mirroring.webp)

## Send this screen

1. Turn on the TV or the other computer, on the same network.
2. Under Send This Screen To, point at the device and click Connect. Its code, if
   it shows one, is asked for in a window.
3. Click Stop when you finish.

A device with several ways to receive is listed once for each: AirPlay, Google
Cast or Miracast.

| Option | What it does |
|---|---|
| Display | Which display is sent, always whole. It shows with two or more. |
| Send the sound too | Plays the computer's sound on the device. |

## Receive a screen

Turn on Receive on this computer. On NixOS it is off until you do, because it
opens ports on your network; ferricast installed another way starts with it on.

| Option | What it does |
|---|---|
| Name others see | What this computer is called on the phone. |
| Ask before showing a screen | The screen says which device it is, with Accept and Reject. Without an answer in 15 seconds it is rejected. |
| AirPlay | iPhone, iPad and Mac. |
| Require a code for AirPlay | The device types a code shown here. |
| Google Cast | Chrome, and Android apps with a Cast button. |
| Miracast | Android and Windows, over Wi‑Fi Direct. |

With it on, the service starts when you log in, so that others find this computer.
Otherwise it starts the first time you open this pane or the Control Center, and
stays until you log out.

While a device is connected or waiting for your answer, it is listed under
Showing on This Computer, with a button to stop, allow or decline it.

## If something does not work

| What you see | What to do |
|---|---|
| The pane says that it needs the ferricast service | It is not installed or could not start. On NixOS, `services.ferricast.enable` installs it; `journalctl --user -u ferricast-service` says why it stopped. |
| Google Cast says that it is sending, and the TV stays black | The TV fetches the picture from this computer, and the firewall stops it. On NixOS, set `services.ferricast.openFirewall = true;`. AirPlay does not need it. |
| The phone does not find this computer | The firewall may be closed: on NixOS, set `services.ferricast.openFirewall = true;`. |
| Miracast finds nothing | It needs access to the Wi‑Fi card: see [the NixOS options](../install-nixos.md#turn-on-yourself). |

## How it is built

- Sending and receiving are done by
  [ferricast](https://github.com/SergioRibera/ferricast), which runs as a user
  service of its own. Malaysia links none of its code, part of which is GPL.
- Settings and the Control Center only talk to it on the session bus, under the
  name `rs.sergioribera.ferricast.Service`: `Manager1` lists devices and starts
  and stops what is sent, `Receiver1` holds what is received and the options. The
  client is `crates/services/src/ferricast.rs`. D-Bus starts the service when it is
  not running.
- The menu bar starts it at login only when ferricast's own files say to receive:
  `rs.sergioribera.ferricast/service.toml` in the user's configuration folder, then
  `service.toml` and `settings.toml` in `/etc/ferricast`. Files that do not say it
  mean on, as in ferricast; no files mean off. The NixOS module takes its
  unit out of `graphical-session.target`.
- The options are ferricast's own, so they are not in Malaysia's
  [configuration](../configuration.md).
- The window that shows a received screen, the codes and the notifications are
  ferricast's.
- One window cannot be sent: the compositor only offers a program the window
  chosen for a recording, so ferricast's picker finds none.
- The switch says what was asked for: ferricast does not say on the bus that
  another program holds its ports.

## See also

- [Displays](../displays.md)
- On a Mac: [Use AirPlay to stream what's on your Mac](https://support.apple.com/guide/mac-help/mchld7e543f3/mac)
