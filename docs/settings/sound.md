# Change Sound settings

Choose where sound plays, how loud it is and which sound calls you, and give
everything you hear an equalizer.

To open it, choose System Settings… in the system menu, then click Sound in the
sidebar.

![Settings, Sound](../images/settings-sound.webp)

## Sound Effects

| Option | What it does |
|---|---|
| Alert sound | The sound of a warning. The button beside it plays it. |
| Play sound effects through | The device alerts play on: Selected sound output device, the one in use, or always the same one. |
| Alert volume | How loud alerts are, apart from the rest. |
| Play user interface sound effects | Sounds such as the shutter of a screenshot. On at first. |
| Play feedback when volume is changed | A short sound each time you press a volume key. Off at first. |

## Output & Input

Click Output or Input, then the device you want. The list says how each one is
connected: Built-in, USB, Bluetooth, HDMI or Virtual.

![Settings, Sound, Input](../images/settings-sound-input.webp)

| Option | What it does |
|---|---|
| Output volume, Mute | How loud everything is, and silence. |
| Balance | Moves the sound to the left or the right. It shows only for a device with two channels. |
| Input volume | How loud the microphone records. |
| Input level | Moves while you speak, so you can check the microphone. |

## Sound Enhancements

The Sound Enhancements row at the bottom of Sound opens an equalizer for
everything that plays on the chosen output. The same controls are in the menu
bar's Sound panel and in Control Center's Sound.

![Settings, Sound Enhancements](../images/settings-sound-enhancements.webp)

| Control | Does |
|---|---|
| Enhance Sound | Turns them all on or off, and says which output they are for. Off at first. |
| Preset | Flat, Bass, Voice, Cinema and Night, each a curve with its own preamp. |
| Bass and Treble | Shelves at 200 Hz and 4 kHz. |
| Preamp and ten bands | From 32 Hz to 16 kHz. Moving one changes the preset to Custom. |
| Boost | How loud everything is after the enhancements, from 0 to 150 % in steps of 5. 100 % changes nothing. |
| Ambience | A small room's reverberation, from 0 to 100 %. |
| Clarity | The treble above 3 kHz added back softly saturated, from 0 to 100 %. |
| Night Mode | Lowers loud sounds and raises quiet ones. The Night preset turns it on and another preset turns it off. |
| Surround Sound | For headphones: up to 7.1, each speaker heard from its place around your head. Cinema turns it on and another preset off. |
| Volume per App | Each app that is playing, with its volume and its output. |

- Bass, Treble, the preamp and the bands go from −12 to 12 dB in whole steps. A
  double click returns one to 0, and Boost to 100 %. Reset returns the preamp and
  the bands.
- An app sent to another output plays there without the enhancements.
- It needs PipeWire with WirePlumber 0.5 or later. On PulseAudio the page says
  so.

### Use the curve of your headphones

Import… reads a text file of Equalizer APO or AutoEq, up to 64 filters of the
kinds PK, LSC and HSC, such as `Preamp: -6.4 dB` and `Filter 1: ON PK Fc 105 Hz
Gain 6.5 dB Q 0.70`. The ones on a band show on its fader, and the page says how
many do not. A file with anything else, or with a gain beyond 12 dB, is refused
whole.

## See also

- [Change the sound from the menu bar](../menu-bar.md#change-the-sound)
- [How the enhancements reach your ears](../settings.md#how-the-enhancements-reach-your-ears)
- On a Mac: [Change Sound settings](https://support.apple.com/guide/mac-help/mchl9777ee30/mac)
