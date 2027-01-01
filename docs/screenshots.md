# Screenshots and recordings

Take a picture of the screen, of one window or of a part, or record a video of
it. The file is on the Desktop a moment later.

![The Screenshot toolbar](images/screenshot-toolbar.webp)

## Use it

### Take a picture

1. Press Shift+Super+3. You get one file for each display.
2. For a part of the screen, press Shift+Super+4 and drag over it.
3. For one window, press Shift+Super+4, then Space, and click the window. If it
   has a sheet open, the picture has both, and you can click either.
4. A small picture of the result floats at the bottom right for five seconds.
   [Click it or drag it](#use-the-thumbnail).

Add Ctrl to any of them to copy the picture instead of saving it.

| Input | Action |
|---|---|
| Shift+Super+3, Shift+Print | Every display, one file each. |
| Ctrl+Shift+Super+3, Ctrl+Shift+Print | The display under the pointer, copied to the clipboard as `image/png`. |
| Shift+Super+4, Ctrl+Shift+Super+4 | Every display dims; drag over an area to save it, or with Ctrl to copy it, while all but the area stays dim. Escape cancels. |
| Space, before that drag | Pick the window under the pointer instead. A click takes it alone with its shadow, or without the shadow with Alt held. |
| Alt+Print, Ctrl+Alt+Print | Pick a window at once, to save or to copy it. |
| Shift+Super+5, Print | Open the toolbar. |
| Shift+Super+6 | Save the replay of the game, with [Instant replay](settings/game-mode.md) on. |

### Use the toolbar

1. Press Shift+Super+5 or Print. The Screenshot app and [Control
   Center](control-center.md)'s Screenshot and Screen Recording controls open it
   too. A glass bar shows near the bottom of the display that holds the pointer.
2. Choose Capture Entire Screen, Capture Selected Window or Capture Selected
   Portion.
   Rest the pointer on a tool to read its name above it.
3. Press Capture or Return. Escape or the close button leaves without a picture.

It starts in the mode used last, and unplugging a display closes it.

| Mode | How it works |
|---|---|
| Entire screen | A click anywhere, the button or Return takes the display that holds the pointer. The others are dimmed by half. |
| Window | The window under the pointer is tinted with the accent color. A click takes it alone, whatever covers it, with its shadow on a transparent background. With Option held, without the shadow. |
| Portion | The rest of the display dims by half around the selection. A drag shows its size. |

To adjust a portion:

- Drag outside it for a new one, inside to move it, or a handle to resize it.
- Shift on a corner keeps the shape, Option resizes around the middle and Space
  moves the selection while it is resized.
- A selection stays on one display. The others are dimmed whole, and a drag on
  one of them starts a new selection there.

### Record the screen

1. Open the toolbar and choose Record Entire Screen, Record Selected Window or
   Record Selected Portion.
2. To record your voice, open Options and, under Microphone, choose System Sound
   Input.
3. Press Record. For a window there is no button: click the window to start.
4. While it records, a capsule in the menu bar shows a red mark and the time
   recorded. Click it for its panel:
   - **Pause Recording** stops the time. Press the same button, now Resume
     Recording, to go on. The video goes from one part straight to the next: what
     happened in between, picture and sound, is not in it.
   - **Stop Recording** saves the video. It works in pause too.

   ![The panel of a recording, with its time, Pause and Stop](images/screen-recording.webp)

Locking the screen or unplugging the recorded display also finishes the video.
In pause the microphone stays open, but nothing it hears is kept.

### Record one window

The video shows that window alone, without its shadow, the wallpaper or anything
else on the screen. An app with several windows is recorded one window at a time.

| While it records, the window | The video |
|---|---|
| is moved, also to another display | Does not change: the window stays still in it. |
| is covered by another window, or its Desktop is not the one in view | Goes on with the window as if nothing covered it. |
| changes size | Keeps the size it began with. A larger window is made smaller to fit, a smaller one is centered, and what is left is black. |
| opens a menu or a sheet | Shows the part of it that is over the window. |
| is minimized, or its app hidden | Holds the last picture until the window is back. |
| is closed | Ends, and the file is saved. |

The sound is the microphone's, as in every recording. The sound of the app is not
recorded.

### Choose where it is saved

Press Options in the toolbar. The screenshot keys follow these choices too.

| Option | Choices |
|---|---|
| Save to | Desktop, Documents, Clipboard (pictures only) or a folder from Other Location… |
| Timer | None, 5 or 10 seconds, counted on the button. A click or Escape cancels it. |
| Microphone | None or System Sound Input, for a recording. |
| Show Floating Thumbnail, Remember Last Selection, Show Mouse Pointer | On or off. The pointer is left out at first. |

At first files go to the Desktop (`XDG_DESKTOP_DIR`). They are named as macOS
names them, in your language:

- «Screenshot 2026-12-15 at 9.04.50 PM.png»
- «Captura de pantalla 2026-12-15 a las 9.04.50 pm.png»
- «Screen Recording 2026-12-23 at 9.04.50 PM.mp4»

### Use the thumbnail

It shows after a picture or a recording is saved, by the toolbar or by the keys,
above the Dock's line on the display that holds the pointer.

- **Click it** to open the file.
- **Drag it** into an app to put the file there. A smaller picture follows the
  pointer.
- **Scroll sideways over it** to send it away at once.

## How it is built

```mermaid
flowchart LR
  keys["Shift+Super+3, 4"] --> compositor["malaysia-compositor<br/>org.malaysia.Capture1"]
  keys5["Shift+Super+5"] -->|"Open"| toolbar["malaysia-shell screenshot<br/>org.malaysia.Screenshot"]
  toolbar -->|"TakeScreen, TakeArea,<br/>TakeWindow"| compositor
  toolbar -->|"OfferWindow"| compositor
  toolbar -->|"starts"| record["malaysia-record"]
  compositor -->|"ext-image-copy-capture"| record
  compositor --> png["PNG file or clipboard"]
  record --> mp4["MP4 file"]
  compositor -->|"Saved"| toolbar
  compositor -->|"Capturing"| bar["Menu bar and<br/>Control Center"]
  bar -->|"Stop"| compositor
  toolbar -->|"Recordings"| bar
  bar -->|"PauseRecording,<br/>StopRecording"| toolbar
  apps["Apps"] -->|"Screenshot portal"| compositor
```

### Pictures

The compositor takes every picture, because only it has all the windows. It can
take a window alone even when another covers it.

- The toolbar is `crates/shell/src/screenshot/`, and the compositor's side is
  `capture_bus.rs` and `screenshot.rs` in `crates/compositor/src/`.
- `org.malaysia.Capture1` has `TakeScreen`, `TakeArea`, `TakeWindow`, `Windows`,
  `OfferWindow`, `FocusedDisplay`, `NewRecording`, `Cancel` and `Stop`; the `Capturing`
  property, which names the programs that capture; and the `Saved` and `Stopped`
  signals. `Stopped` says that the person stopped the captures.
- It answers only Malaysia's own programs and does nothing while the screen is
  locked. The toolbar and the thumbnail are left out of every picture.
- `TakeScreen`, `TakeArea` and `Windows` name their display and refuse one that
  is not plugged in. `Windows` with an empty name answers for the display that
  holds the pointer, and `FocusedDisplay` names the one of the window that has
  the keyboard. A window is taken at the scale of the display that holds its
  centre.
- A window's sheets are drawn over it, those of its sheets too (`with_sheets` in
  `crates/compositor/src/windows/sheet.rs`). `Windows` lists a window and its
  sheets as one, with the frame around them all.
- The toolbar opens through `Open` on `org.malaysia.Screenshot`, which
  `malaysia-shell screenshot --open` calls. Other apps ask for a picture through
  [the portal](portals.md#screenshot), and one that asks to choose opens the
  toolbar too. `Open` ends the request of an app that waits, and answers whether
  it opened the toolbar: it says no when the toolbar was already open or the
  compositor does not list the windows.
- The choices are kept in [`screenshot.domain`](configuration.md#screenshot).
  AI apps' tools cannot turn the microphone on, and can set Save to only to
  Desktop, Documents or Clipboard, never to a folder by its path.

### Recordings

`malaysia-record` (`crates/record/`) is a program of its own, so the video
libraries are not loaded into every part of the shell. It is an ordinary client
of the `ext-image-copy-capture` protocol, and it first tries to keep the whole
job on the graphics card.

```mermaid
sequenceDiagram
  participant T as Toolbar
  participant R as malaysia-record
  participant C as Compositor
  participant E as Encoder
  T->>R: display and area, or window, and file
  R->>C: capture session
  C-->>R: size, graphics card, formats
  alt The card has a VA-API encoder
    R->>E: one trial picture
    C->>R: draws into a buffer on the card
    R->>E: the same buffer, cropped, no copy
  else It has none, or the trial fails
    C->>R: copies the picture to memory
    R->>E: OpenH264, on the processor
  end
  E-->>R: H.264, written to the MP4
  C-->>R: the capture ends, by Stop, a lock, an unplugged display or a closed window
  R->>R: writes the index of the file
```

- **With a GPU encoder.** Where the compositor offers dmabufs, buffers that live
  on the graphics card, the recorder allocates two on the same card. The
  compositor draws straight into them and ferricast's VA-API encoder reads them
  there, cropped to the recorded part. No picture goes through the processor.
- **Without one.** A trial picture decides. If there is no such encoder or the
  trial fails, as in a virtual machine, it says why on standard error, takes the
  pictures through `wl_shm`, plain shared memory, and encodes with OpenH264.
- **One window.** `OfferWindow` puts the window chosen, and only that one, in
  `ext-foreign-toplevel-list` and answers its identifier, which the recorder gets
  as `--window`. The compositor draws the window and its sheets into a picture of
  their own, so nothing over or under them is in it, and fits that picture into
  the size the video began with. While it is recorded, the window is told to draw
  at the display's pace also when it is covered or on a Desktop out of view.
- **At most 30 pictures a second,** and one only when the screen changed, so a
  still screen costs nothing.
- **Sound.** With the microphone on, `parec` gives it and it is written as an
  Opus track. Silence fills the time the microphone gave nothing.
- **Pause.** The toolbar's process writes `pause`, `resume` or `stop` on the
  recorder's standard input. The recorder keeps its own clock, which stands still
  in pause: pictures and sound are dated with it, so both go on together. In
  pause it only remembers the last picture, to open the next part with it.
- **The capsule.** The `Recordings` property of `org.malaysia.Screenshot` lists
  each recording with its number, its milliseconds and whether it is paused;
  `PauseRecording` and `StopRecording` take that number.
- **The end.** `stop`, SIGTERM, SIGINT and the end of its capture all finish the
  file.
- **Instant replay.** With [Instant replay](settings/game-mode.md) on, the
  toolbar's process runs the recorder with `--replay` and the seconds chosen, on
  the display of the game. It keeps them in memory and writes them when
  `SaveReplay` on `org.malaysia.Screenshot` asks. A clip is at most two seconds longer, also
  after a still screen, and older sound is dropped as it comes. When a lock, an
  unplugged display or a failed save ends the recorder, it starts again within
  two seconds on the display the game is on by then; after the stop item of the
  menu bar it stays off until the game is entered again. `ReplayKept` tells Game
  Mode whether a recorder runs.

| File in `crates/record/src/` | Does |
|---|---|
| `main.rs` | The Wayland client, the choice of encoder and the pace. |
| `graphics.rs` | The dmabufs and the VA-API encoder. |
| `film.rs` | OpenH264, Opus, the clock that pause stops and the MP4 file. |

### When a recording fails

The recorder's exit status is the errno of the error that stopped it, which is
how a full disk is known. The recorder counts the disk as full while 50 MB are
left, as OBS does, plus the room the video's index needs: an MP4 plays only with
its index, which is written last. A notification tells the reason: the disk is
full, or the recorder ended with an error. A file that holds pictures is kept
and the notification names it, as GNOME does; a file with none is removed.

### Telling that the screen is captured

A recording of the toolbar has its capsule. While any other client captures the
screen, or a game's replay is kept, the menu bar shows the stop item, Stop
Recording, which ends every capture. In both cases
Control Center shows Screen Recording in its privacy pill and lights the Screen
Recording control. Locking the screen ends every capture, so nothing is recorded
behind the lock.

### Look

Sizes are the ones measured on macOS 27:

- **The bar** is 50 high with corners of 16. Its tools are 44 by 36, and the
  highlight fades from one to the next. In light it is an even gray that lets
  little of the screen through, with a dark outline. A faint light line stays
  along its top and bottom, from the compositor's glass.
- **The button** is filled, and the window mode leaves it out: the bar keeps its
  left edge while its right edge follows.
- **The selection** is drawn with white and dark dashes and eight grey handles
  ringed in white.
- **The thumbnail** is 192 wide in a white frame. It fades in and slides out to
  the right.

## Limits

The GPU path has never run on a real graphics card, NVIDIA always records in
software, and software takes a display of at most 3840×2160. See Screen recording
in [ROADMAP.md](../ROADMAP.md#layer-shell-wallpaper-and-private-globals).
