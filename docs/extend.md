# Extend Malaysia

How to add something to Malaysia itself, step by step. The examples are real:
open the files they name and copy the pattern beside them. First [build and run
it](development.md).

| To add | Go to |
|---|---|
| A wallpaper that moves, or an effect | [Write a shader](shaders.md); it needs no change to Malaysia |
| Tools of your own app for AI apps | [Tools protocol](ai-tools.md#tools-protocol); it needs no change either |
| A setting | [Add a setting](#add-a-setting) |
| The options of a wallpaper that is part of Malaysia | [Give it its tabs](#give-an-animated-wallpaper-its-options) |
| A size or a color | [Add a design value](#add-a-design-value) |
| A page in Settings | [Add a pane](#add-a-pane-to-settings) |
| A panel or a window of the desktop | [Add a shell component](#add-a-shell-component) |
| A tool in Malaysia's own list | [Add a tool](#add-a-tool-for-ai-apps) |
| A request between an app and the compositor | [Add a private protocol](#add-a-private-protocol) |
| A text or a language | [Add a text](#add-a-text-or-a-language) |

## Rules to know first

- **Look before you write.** Search for the value or the function: each one lives
  in one place.
- **The code has no comments.** Names explain it, and the commit message says why.
- **Say it in `docs/` in the same commit**, in the page that owns the topic.
- Run the [checks](development.md#check) before each commit.

`AGENTS.md` in the repository has every rule.

## Add a setting

This follows Slow Keys, which makes a key count only after it is held. One value
goes through five places:

```mermaid
flowchart LR
  pane["settings<br/>accessibility.rs"] -->|"slow-keys = true"| prefs["malaysia-prefsd"]
  config["config<br/>accessibility.rs"] -->|"key, type, default"| prefs
  prefs --> file["accessibility.domain"]
  prefs -->|"Changed"| comp["compositor<br/>config/mod.rs"]
  comp --> act["assisted_keys.rs"]
```

1. **Declare it** in `crates/config/src/accessibility.rs`: a field of the struct
   and its value in `Default`.

   ```rust
   pub slow_keys: bool,
   #[serde(deserialize_with = "slow_keys_delay")]
   pub slow_keys_delay: f32,
   ```

   The second line keeps a hand-written value in range: `slow_keys_delay` is a
   short function that calls `crate::clamped`.
2. **Describe it** in `SETTINGS`, in the same file. Settings, the command line and
   AI apps read this table. A test fails if a key is missing.

   ```rust
   Setting::new(
       "slow-keys",
       ValueKind::Switch,
       "A key counts only after it is held for slow-keys-delay.",
   ),
   ```

3. **Obey it.** In the compositor, `readers` in `crates/compositor/src/config/mod.rs`
   says which part reads each file; `apply_accessibility` then calls
   `assist_keys`. In the shell, use `domain_changes("menubar")` or `bk`'s
   `use_watched`.
4. **Show it** in `crates/settings/src/accessibility.rs`. `kept` saves it, and puts
   the switch back if saving fails.

   ```rust
   let slow = use_synced(accessibility.slow_keys, kept("accessibility", "slow-keys"));
   // …
   .row(toggle(tr!("slow-keys"), slow).detail(tr!("slow-keys-detail")))
   ```

5. **Name it** in `crates/settings/i18n/en/settings.ftl` and `es/`; see [texts](#add-a-text-or-a-language).
6. **Document it** in [Configuration](configuration.md) and in the page of its
   topic.

Try it before the switch exists:

```sh
malaysia-prefsd write accessibility slow-keys true
```

- `malaysia-prefsd` needs no change: it reads and writes any described key.
- `.read_only()` after `Setting::new` keeps a key out of reach of AI apps.
- A new file needs a module in `crates/config/src`, its `pub use` in `lib.rs` and
  a row in `DOMAINS` in `settings.rs`.

The whole change of Sticky Keys and Slow Keys is `git show 121dc0e8`. The folders
in `crates/` had longer names then.

## Give an animated wallpaper its options

Every animated wallpaper has the tabs **Colors**, **Motion** and **Displays**, in
that order. Fluid Ink is the example: open `crates/config/src/fluid_ink.rs` and
`crates/settings/src/fluid_ink.rs`, and copy the pattern. What they all share is
in `crates/settings/src/animated.rs`.

First place each option:

| It changes | Tab |
|---|---|
| a color, light or dark, what is drawn or hidden | Colors |
| speed, amount, time, the pointer, the detail, something done once | Motion |
| what one display shows and another does not, or how it crosses between them | Displays |

A display's own colors stay in Colors, beside the switch that shares them. An
option that fits in none goes in the nearest tab. Only a group of options that no
other wallpaper has makes one more tab, always the last: Events in the Solar
System.

1. **Declare the options** in a file of their own in `crates/config/src`: a struct
   with its `Default`. `deserialize_with` keeps each number in range, as in [Add a
   setting](#add-a-setting).
2. **Let a display have its own.** Add `displays`, a table by identity, the list of
   keys a display may own, as `INK_LOOK`, and `on(display)`, which puts them over
   the shared ones.
3. **Describe each key** in `crates/config/src/wallpaper_settings.rs`, as in [Add a
   setting](#add-a-setting).
4. **Save them** in `crates/config/src/wallpaper.rs`. A function takes the place
   being edited, `spot`, so a Desktop or display with a wallpaper of its own keeps
   its own options. `restore_animated` removes all but `shown`.
5. **Draw the preview.** Implement `Stage` from `crates/settings/src/live.rs`:
   `open` makes the drawing, `follow` takes the new options and `picture` returns
   a frame. Use the drawing of the desktop, never a copy.
6. **Build the sheet.** One function for each tab returns a `Form`, and a `TabView`
   with `tab_bar_only()` holds them. `choice_popup` in `controls.rs` makes a menu
   that saves itself. `Desk` paints the displays and lets one be chosen,
   `pixel_areas` says where the picture goes in each, `menu_bar_row` is the switch
   of its icon, and `animated_sheet` puts it all together. The menu of that icon
   is one more function in `crates/shell/src/menubar/animated.rs`.
7. **Say what each option of Displays does** with `Row::detail`, in one sentence.
   Its text changes with the choice.
8. **Name them** in `crates/settings/i18n/en/settings.ftl` and `es/`, and document
   them in [Wallpaper](wallpaper.md) and [Configuration](configuration.md#wallpaper).

Before you finish, check:

- With one display, Colors has no switch to share and Displays says that its
  options need more than one.
- The sheet opens with Reduce motion on, and in light and dark.
- A change shows on the desktop without closing the sheet.
- Restore Defaults leaves the wallpaper as a new account has it.

A wallpaper in a `.frag` file needs none of this: its [options
menu](shaders.md#make-its-options-menu) comes from its comments.

## Add a design value

Sizes, colors, springs and times are never written in the code. They are named
once, so the whole desktop changes from one file.

1. Put the value in `crates/design/tokens.json`:

   ```json
   "accessibility-shortcuts": { "width": 400, "height": 534, "padding": 20 }
   ```

2. Give it a name and a type in `CONSTANTS` of `crates/design/build.rs`:

   ```text
   ACCESSIBILITY_SHORTCUTS_WIDTH u32 shell.accessibility-shortcuts.width
   ```

3. Use `design::ACCESSIBILITY_SHORTCUTS_WIDTH`. The build fails if the path is
   not in the file.

The types are numbers (`f32`, `i32`, `u32`…), `Rgba` (`"#rrggbb"` or
`"#rrggbbaa"`), `Font`, `BoxShadow` and lists of them.

**Which file?** `design` is for the desktop's own things: the menu bar, the Dock,
Haibara. What Malaysia draws for any app, such as glass, shadows and title bars,
is in BarrierKit's `ctdesign`, since apps use the same numbers.

## Add a pane to Settings

1. Write `crates/settings/src/<name>.rs` with a function that returns the pane.
   This is Game Mode's:

   ```rust
   pub fn pane(profiles: Live<Profiles>) -> Pane {
       Pane::new(
           DOMAIN,
           tr!("game-mode"),
           Symbol::Play,
           INDIGO,
           pane_form(Options { profiles }),
       )
   }
   ```

   The first value is the pane's id, then its name, icon, icon color and contents.
2. Add `mod <name>;` and `.pane(<name>::pane())` to one of the groups of the
   sidebar in `crates/settings/src/main.rs`.
3. A page inside a pane is a `Pane` too, added with `.page(…)`, and its id starts
   with its parent's: `accessibility-keyboard`.
4. Add the id to `PANE` in `crates/settings/src/bin/malaysia-prefsd/tools.rs`, for
   AI apps, and to `PANES` in `crates/shell/src/haibara/actions.rs`, for
   [Haibara](haibara.md), with its text `pane-<name>` in the shell's texts.

The test `haibara_and_the_tools_list_every_pane_of_settings` fails if one of the
two lists misses a pane. `malaysia-settings x-malaysia-settings:<id>` opens it.

## Add a shell component

This follows the Accessibility Shortcuts window. A component is a process of
`malaysia-shell`, so its crash closes nothing else.

1. Write `crates/shell/src/windows/accessibility_shortcuts.rs` with a `run`
   function. For a window, `bk`'s `Application` does the rest:

   ```rust
   Application::new(APP_ID)
       .window(tr!("cc-accessibility-shortcuts"), move || {
           shortcuts_view(instance.clone())
       })
       .options(move |window| window.size(size).min_size(Some(size)))
       .run()
   ```

   `bk::app::launch(APP_ID)` before it brings the open window forward instead of
   opening a second.
2. Add its `mod` to `crates/shell/src/windows/mod.rs`, and to
   `crates/shell/src/main.rs` a line in `match` and its name in the usage text.
3. Add `crates/shell/org.malaysia.<Name>.desktop` with `NoDisplay=true` and
   `OnlyShowIn=X-Malaysia;`, and its path to the `install` line of `flake.nix`.
4. For a small window of the system, without a place in the Dock, add its id to
   `SYSTEM_WINDOWS` in `crates/compositor/src/windows/sheet.rs`.

A panel that is not a window, such as the switcher, uses a layer surface:
`crates/shell/src/shared/base/layer.rs` has the code, and `switcher.rs` is a short example.

### Open it

| From | Where |
|---|---|
| A key | An `Action` in `crates/config/src/shortcuts.rs`, with its default keys; and in `crates/compositor/src/shell_call.rs` the program it starts, with its line in `run_shortcut` of `input.rs`. For a panel that already runs, a `ShellCall` with a row in `SHELL_CALLS` of `input.rs`, and the method that answers in that panel. |
| Control Center | A `Control` in `crates/shell/src/control_center/catalog.rs` and its look in `tiles.rs`. |
| The start of the session | `Wants=` of `data/systemd/user/malaysia-desktop.target`, as `malaysia-shell@<name>.service`, and `dev.sh` for the nested session. |
| The first D-Bus call | A file in `data/dbus-1/services/`; `org.malaysia.Haibara.service` is an example. |

The whole change was `git show b6debfb0`; the folders are newer.

### Which folder

A part never uses the code of another part. What two of them need goes to
`crates/shell/src/shared/`, and there a layer uses only the ones below it. The
test `a_part_uses_only_what_is_shared_and_a_shared_layer_only_those_below_it`
(`crates/shell/src/layers.rs`) names the file and the import that break this. [The
README](../README.md#inside-the-shell) draws the layers. To ask another part for
something, add its order to `shared/orders.rs`.

## Add a tool for AI apps

A tool is something an AI app may ask Malaysia to do. [Tools for AI
apps](ai-tools.md) says how they reach it and who gives permission.

1. Choose the provider that already has the data:

   | About | File |
   |---|---|
   | Apps, modes, notifications | `crates/shell/src/tools/mod.rs` |
   | Devices, disks, services | `crates/shell/src/tools/system.rs` |
   | Settings | `crates/settings/src/bin/malaysia-prefsd/tools.rs` |
   | Windows and Desktops | `crates/compositor/src/tools.rs` |
   | The controls inside apps | `crates/tools/src/bin/malaysia-accessibility/tools.rs` |

2. Add it to `TOOLS`:

   ```rust
   Tool {
       name: "quit_app",
       title: "Quit an app",
       description: "Asks every window of an app to close, like its close buttons: …",
       properties: r#"{"app": {"type": "string", "description": "The app's id, as list_apps gives it."}}"#,
       required: &["app"],
       effect: Effect::Destroys,
   },
   ```

3. Add its line to the `match` that answers, in the same file: in `called`, in
   `tool` in the compositor, or in `call` in `malaysia-accessibility`.
4. Write it in the provider's table in [Providers](ai-tools.md#providers).

- **`effect` is the safety.** `Reads` changes nothing, `Sets` changes a value,
  `Acts` does something, and `Destroys` can lose something, so the person is asked
  first. When in doubt, choose the stronger one.
- **Write the description for a reader who cannot see the screen:** what it
  returns, and what to call before it. [Rules for a
  tool](ai-tools.md#rules-for-a-tool) has the rest.

## Add a private protocol

First look in [Protocols](protocols.md) for a public one that does it. If none
does, `limitless_arrange_v1` is the smallest example: the Window menu asks the
compositor to tile a window.

```mermaid
flowchart LR
  xml["BarrierKit<br/>limitless-arrange-v1.xml"] --> client["limitless::client"]
  xml --> server["limitless::server"]
  client --> shell["shell<br/>menubar/window.rs"]
  server --> comp["compositor<br/>protocols/arrange.rs"]
  shell -->|"arrange(layout)"| comp
```

1. In BarrierKit, write `crates/limitless/protocols/limitless-<name>-v1.xml` and
   add its module to `side!` in `crates/limitless/src/lib.rs`. That makes both
   halves.
2. [Point Malaysia at your copy of the
   kit](development.md#work-on-barrierkit-or-fushi-too) while you work, and
   publish the kit first.
3. Write `crates/compositor/src/protocols/<name>.rs`. `bind` decides who may use
   it:

   ```rust
   let granted = sibling::runs_sibling(client, handle, "malaysia-shell");
   data_init.init(resource, Granted(granted));
   ```

   `request` then does nothing unless it was granted.
4. Add `pub mod <name>;` to `protocols/mod.rs`, and offer it in
   `crates/compositor/src/main.rs` with `create_global` and its `VERSION`.
5. Call it from the app through `limitless::client`.
6. Add a row to [Protocols](protocols.md#private-to-malaysia).

To add a request to one that exists, mark it with `since` in the XML and raise its
version there and in `VERSION`, so that older apps keep working.

## Add a text or a language

Every text a person reads is in a file, never in the code. The compositor, the
shell, Settings and the macOS bridge have theirs in
`crates/<crate>/i18n/<language>/<crate>.ftl`.

1. Add the text to `en` and `es`, with the same id:

   ```text
   slow-keys = Slow Keys
   ```

   ```text
   slow-keys = Teclas lentas
   ```

2. Read it with `tr!("slow-keys")`. With a value inside, as `{ $minutes } min`, it
   is `tr!("minutes-left", minutes = left)`.

The build fails if the English text is missing. If a translation is missing,
English shows. A `.desktop` file carries its own: `Name[es]=`.

**A new language** is a new folder with a copy of each `en` file, translated. The
shell has a folder for 13 more, but they hold only Greetings' «Continue», so for
now only English and Spanish are complete. BarrierKit's menus and its language
picker need it too; its [guide to
languages](https://github.com/ES-MRT/barrierkit/blob/main/docs/barrierkit/17-languages.md)
has the steps.
