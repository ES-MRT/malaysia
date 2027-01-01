# Tools for AI apps

An AI app such as Claude Code, Gemini CLI, Codex or opencode can use the
desktop for you: list and move windows, open apps, change settings, search
files, press buttons. It works through tools, small named actions, so it does
not need a screenshot.

## Use it

It is off at first. While the Assistant is off, no AI app can see or change
anything in Malaysia.

### Connect an AI app

1. Open Settings › Assistant and press **Turn On Assistant…**, then **Turn On**.
   It connects every AI app it finds in `PATH`: Claude Code, Gemini CLI, Codex
   and opencode.
2. In **Apps They Can Use**, turn on each app whose tools AI apps may call.
3. Open the AI app and ask, for example, for the list of open windows.

**AI Apps** in the same pane has one switch for each AI app; turn one off to
disconnect it. For any other app that speaks MCP (Model Context Protocol, the
common language of these tools), press **Copy Configuration** and paste it into
that app's settings. [Greetings](lock-and-login.md#greetings) can turn the
Assistant on too, with **Allow AI Apps to Control Malaysia**.

### Connect Claude Code by hand

On the same computer, as the person who is logged in to Malaysia:

```sh
claude mcp add --scope user malaysia -- malaysia-mcp
```

It adds the server to `~/.claude.json`. **Copy Configuration** copies the same
in its short form:

```json
"mcpServers": {
  "malaysia": { "command": "malaysia-mcp" }
}
```

Claude Code may start from a terminal inside Malaysia, from a text console or
from a service: `malaysia-mcp` finds the session by itself.

### Connect from another computer

The AI app runs on the other computer and starts `malaysia-mcp` on the
Malaysia computer through SSH. Malaysia sets up no SSH: the Malaysia computer
must already accept that person's key without asking anything. On the other
computer:

```sh
claude mcp add --scope user malaysia -- ssh -T -o BatchMode=yes person@computer malaysia-mcp
```

```json
"mcpServers": {
  "malaysia": {
    "command": "ssh",
    "args": ["-T", "-o", "BatchMode=yes", "person@computer", "malaysia-mcp"]
  }
}
```

- The person must be logged in to Malaysia on that computer and the screen
  unlocked. While it is locked, the tools for windows, the screen and other
  apps answer that it is locked.
- The Assistant switch and Apps They Can Use decide exactly as they do for an
  AI app on the computer itself. The alert that asks before a change shows on
  the Malaysia computer's screen, so someone must be there to allow it.
- If SSH answers that `malaysia-mcp` is not found, give its whole path; on
  NixOS it is `/run/current-system/sw/bin/malaysia-mcp`.

### When it does not connect

`claude mcp list` says whether the server answers. This asks the server itself
what it sees; over SSH, put `ssh person@computer` before `malaysia-mcp`:

```sh
{ printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"describe_desktop"}}'
  sleep 5; } | malaysia-mcp
```

| It answers | Do |
|---|---|
| `malaysia-mcp: command not found` | Malaysia is not installed for that person, or SSH has a shorter `PATH`: give the whole path. |
| `Malaysia's session bus is not reachable` | Log in to Malaysia on that computer as the same person. |
| `The person has not allowed AI apps to control Malaysia` | Settings › Assistant › **Turn On Assistant…**. |
| An app in `apps_with_tools` with `"allowed": false` | Turn it on in **Apps They Can Use**. |
| An app there with a `problem` that says it is not running | Log in to Malaysia on that computer; if you are logged in, the app failed to start: `journalctl --user -b` has its reason. |
| `the screen is locked` from a tool | Unlock the screen. |
| `may not control the pointer and keyboard` from a click or a key | Turn on **Click and Type in Other Apps**. |
| `Malaysia could not ask the person` | The alert had no screen to show on: log in to Malaysia on that computer. |

### Let it click and type

1. Turn on **Click and Type in Other Apps**.
2. In **Apps They Can Use**, turn on App Control.

A halo in your accent color follows the pointer while an AI app holds it.

### Allow or refuse a change

Finding and looking never ask. Before a tool that may destroy or overwrite
something, a window names the AI app, the app, the action and what it sends.

- **Allow** needs your password.
- **Don't Allow** or Escape refuses, and the AI app is told so.
- Turning off **Ask Before Changing Anything** skips the window for every AI
  app.
- Changes that destroy nothing run without asking: a setting, a window's place,
  the volume. So does each click and key, once you allowed App Control.

### Stop it

| To | Do |
|---|---|
| Take the pointer and keyboard back | Move the real mouse, or press Esc twice. |
| See which AI app uses what, and stop its hold | Click the [Activity](menu-bar.md#activity) capsule in the menu bar. |
| Take one app away from AI apps | Turn it off in Apps They Can Use. |
| Stop everything | Turn off the Assistant switch. |

### What it can never do

- Log out, restart or shut down without you: Haibara's `run_action` only opens
  the alert that counts down a minute, which you can cancel. The keys that end
  the session at once do nothing while it holds a key, and it cannot use Option
  in the shell's menus. It can lock the screen and put the computer to sleep, and
  asks first as any tool that asks.
- Turn the Assistant on for itself.
- Click or type in System Settings.
- See or answer a window that waits for you, such as one that asks for a
  password or a pairing code.
- Delete for good on its own. A tool moves things to the Trash; Empty Trash
  opens the Trash's own question, which you answer.

This holds for Malaysia's tools, keys and menus. An AI app that may type can
also type a command in a terminal, which does what it says: turn on
**Click and Type in Other Apps** only for one you trust.

## How it is built

```mermaid
flowchart LR
  ai["AI app"]
  mcp["malaysia-mcp"]
  alert["malaysia-shell agent-alert"]
  compositor["Compositor"]
  control["malaysia-accessibility"]
  prefsd["malaysia-prefsd"]
  shell["malaysia-shell tools"]
  haibara["Haibara"]
  fushi["Fushi"]
  apps["Other apps (AT-SPI)"]
  ai -->|"MCP on stdin and stdout"| mcp
  mcp -->|"before a change"| alert
  mcp -->|"org.malaysia.Tools1"| compositor
  mcp --> control
  mcp --> prefsd
  mcp --> shell
  mcp --> haibara
  mcp --> fushi
  control -->|"read and press"| apps
  control -->|"agent input (libei)"| compositor
```

- **`malaysia-mcp`** (`crates/tools/src/bin/malaysia-mcp`) is the server the AI
  app starts. It gathers the tools of every allowed app into one list and adds
  `list_apps` and `describe_desktop`, which tell the AI app what Malaysia is,
  which apps the person allowed and why an app did not answer.
- **A provider** is a program that offers tools. Malaysia's are built on
  `crates/tools/src/lib.rs`.
- **Why D-Bus:** any app can offer tools without a port or a configuration, and
  the bus says which process is calling.

### Permissions

The switches live in `privacy.domain`; see [its
keys](configuration.md#privacy).

- Nothing runs while `agent-control` is off. An app's tools are listed and its
  service started only once you allow the app.
- The window is `malaysia-shell agent-alert`
  (`crates/shell/src/windows/agent_alert.rs`), [a system
  alert](system-windows.md#the-alert-window) with a black lock in a white circle
  and the app's icon as its badge. The AI app's name is the `clientInfo` of
  MCP's `initialize`.
- Allow needs the name or the login of the session's own account and its
  password, checked with PAM as the lock screen's.
- `agent-changes-without-asking` is Ask Before Changing Anything, inverted.
- `privacy.domain` is left out of the settings tools, so no agent can turn
  `agent-control` on for itself.

**Who a provider answers.** Only unsandboxed callers. One of Malaysia's own
programs, whose executable sits beside the provider's and has one of Malaysia's
names (`malaysia-…`, `haibara…`), is answered. Any other is answered only while
`agent-control` is on and the provider's app is allowed in `agent-apps`, and
never for a tool that destroys while Ask Before Changing Anything is on.

**Why:** only `malaysia-mcp` shows that alert, so a program that called the
provider directly would skip it.

## Providers

Each provider serves the [tools protocol](#tools-protocol). `malaysia-mcp` hands
their tools to AI apps. **Asks first** marks the tools that show the alert.

### The compositor

`org.malaysia.Compositor.Tools`, from `org.malaysia.Expansion.provider`. The
code is `crates/compositor/src/tools.rs`.

| Tools | |
|---|---|
| `list_windows`, `focus_window`, `minimize_window`, `zoom_window`, `fullscreen_window`, `tile_window` | |
| `close_window` | Asks the app, as the close button does. Asks first. |
| `move_window` | To a display or a Space. |
| `list_displays`, `list_spaces`, `switch_space`, `show_expansion`, `show_desktop` | |
| `take_screenshot` | A PNG of a window or a display, in the display's physical pixels, described as the last resort. |

- They act the way their keys and menus do: a window is brought forward (out of
  the Dock, out of a hidden app, onto its Space) before it is zoomed, tiled or
  put in full screen.
- Window ids are the compositor's and last while the window is open. Space
  indexes follow Mission Control's strip and shift when Spaces come and go.
- While the screen is locked or [a system
  alert](system-windows.md#the-alert-window) shows, it answers every call with
  an error. App Control asks it before it reads or presses anything, so AT-SPI
  is closed then too.

### App Control

`org.malaysia.Accessibility`, from `org.malaysia.Accessibility.provider`. The
code is `crates/tools/src/bin/malaysia-accessibility`.

| Tools | |
|---|---|
| `ui_tree` | One window's elements, one line each with role, name, states, actions, place and id. |
| `find_element`, `get_text`, `set_text`, `focus_element` | |
| `do_action` | Presses a button by its id, without the pointer. |
| `pointer_move`, `click`, `scroll`, `type_text`, `press_keys` | Through [agent input](#agent-input). |

The first ones go through AT-SPI, the accessibility bus that screen readers use.
GTK, Qt and BarrierKit apps are read; places are in desktop pixels, from
`list_windows`.

### Haibara

`org.malaysia.Haibara`, at `/org/malaysia/Haibara`, from
`org.malaysia.Haibara.provider`. The code is
`crates/shell/src/haibara/tools.rs`.

| Tools | |
|---|---|
| `search` | Apps, files, Settings panes, actions and the calculator's answer, as structured results. |
| `run_action` | An action by its id from `search`, Lock Screen and Sleep among them; Restart, Shut Down and Log Out open their one-minute alert. Asks first. |

It answers neither while `agent-control` is off or Haibara is not allowed.

### Settings

`org.malaysia.Settings.Tools`, from `org.malaysia.Settings.provider`, served by
`malaysia-prefsd`, which D-Bus starts.

| Tools | |
|---|---|
| `list_settings` | Every key of each domain with its type, range or choices, default, current value, whether it is writable and a one-line description. |
| `get_setting` | |
| `set_setting` | Checked against the key's type and range and the domain's own types, then saved, and every part of the desktop applies it at once. `null` restores the default. |
| `open_settings_pane` | A pane or sub-pane by its id; any other id is an error. |

- The keys the desktop keeps for itself are listed but not writable: the
  displays' modes, the Dock's recent apps, the last wallpaper shuffle, the power
  profile to restore, the lock screen's idle timeout, and the Screenshot
  toolbar's last mode and selection.
- The description of each setting lives next to the key it describes: a
  `Setting` table in each `config` domain and in `ctappearance`'s
  `AppearanceConfig`, which `set_setting` also uses to check a value.

### The shell

`org.malaysia.Shell.Tools`, from `org.malaysia.Shell.provider`:
`malaysia-shell tools`, which D-Bus starts as `malaysia-shell@tools.service`.
The code is `crates/shell/src/tools`.

| Tools | |
|---|---|
| `list_apps` | Each app's id, name, description, keywords, categories, the file types it opens and whether it is running. |
| `launch_app` | With files to open. |
| `quit_app` | Asks every window to close. Asks first. |
| `get_modes`, `set_mode` | Appearance, accent, Do Not Disturb, Low Power Mode, Night Shift, Reduce motion and Reduce transparency. |
| `get_services`, `set_service` | Wi-Fi, Bluetooth, volume, mute and brightness, with the code Control Center uses. |
| `list_notifications`, `dismiss_notification`, `post_notification` | A posted one comes from «AI App». Dismissing asks first. |
| `open_control_center`, `open_notification_center` | |

Each set tool answers with the new state.

### System

`org.malaysia.System.Tools`, from `org.malaysia.System.provider`, served by the
same `malaysia-shell tools` process.

| Tools | |
|---|---|
| `list_backlights`, `set_backlight` | Each display's and the keyboard's, through logind. |
| `list_audio_devices`, `set_audio_device` | Each output's and input's volume and mute, and the default one, through `pactl`. |
| `list_media_players`, `control_media_player` | MPRIS: play, pause, stop, next, previous and seek. |
| `get_power`, `set_power_profile` | Battery, time left, AC and the power profile. |
| `list_networks`, `connect_wifi`, `set_vpn` | NetworkManager; `connect_wifi` joins a network joined before. |
| `list_bluetooth_devices`, `set_bluetooth_device` | Connects a paired device. |
| `list_disks`, `mount_disk`, `unmount_disk`, `eject_disk` | UDisks2, removable disks only. |
| `list_printers` | CUPS, read only. |
| `list_services`, `service_status`, `start_service`, `enable_service` | systemd, for the person's services or the computer's; `service_status` gives the last lines of its log. |
| `stop_service`, `restart_service`, `disable_service` | The same services. Asks first. |

The power and sleep services, logind, the display managers, D-Bus, polkit,
`user@` and the desktop's own services are refused.

### Fushi

`org.malaysia.Fushi.Tools`, at `/org/malaysia/Fushi/Tools`, from the provider
file [Fushi](fushi.md) installs. The code is `src/tools` in Fushi's repository.

| Tools | |
|---|---|
| `front_location`, `selection`, `list_windows`, `list_folder`, `get_info`, `search`, `read_text`, `open_with_apps`, `list_trash`, `list_devices` | They only read. |
| `open_window`, `reveal`, `set_view` | |
| `new_folder`, `rename`, `duplicate`, `compress`, `expand`, `set_tags`, `restore_from_trash`, `eject` | |
| `empty_trash` | Only opens Fushi's own question. |
| `new_file`, `write_text`, `copy`, `move`, `open`, `move_to_trash` | Asks first. |

Paths are limited to the home folder, the temporary folder, `/run/media`,
`/media`, `/mnt` and the folder of connected servers, and never to hidden names.

## Agent input

The compositor gives an agent an absolute pointer over every display, buttons,
the wheel and text. Text goes to the focused field through text-input, or by key
when the agent names a key. The code is `crates/compositor/src/agent.rs`.

**When it ends.** The pointer and keyboard go back to the person when they:

- move the real mouse, or press Esc twice within `cursor.agent-release-ms`;
- press the stop button of the Activity capsule;
- turn either setting off or lock the screen.

An `agent-alert` or a power alert that shows ends it too. After the person takes
them back, `ConnectToEIS()` is refused until five seconds pass without input
from the person.

**System Settings is out of reach.** A button, the wheel, a key or text aimed at
it is dropped and ends the agent's hold, and `do_action`, `set_text` and
`focus_element` refuse its elements. An agent reads Settings and changes
settings with `set_setting`.

**The keys that end the session are not its own.** While an agent holds a key,
Log Out Now (Alt+Shift+Super+Q) and Ctrl+Alt+Backspace do not run, whoever
presses the rest of them: the keys go to the focused app. In a menu of the shell
Option swaps **Log Out…**, **Restart…** and **Shut Down…** for items that do not
ask, so an agent's key or click there with Option held is dropped and ends its
hold.

**The connection.**

- The compositor runs an EIS server
  ([libei](https://libinput.pages.freedesktop.org/libei/)), as mutter and KWin
  do for remote desktops.
- `org.malaysia.AgentInput1` at `/org/malaysia/AgentInput` on the session bus
  hands a socket to a caller through `ConnectToEIS()`. The property `Controlled`
  says whether an agent holds the input.
- It answers only while `agent-control` is on and the caller's executable sits
  beside the compositor's and is named in `input-control-apps` of
  `privacy.domain`, the way macOS lists the apps allowed in Privacy & Security ›
  Accessibility.
- The halo's sizes are `cursor.agent-halo-*` in `design`.

The NixOS module turns on the accessibility bus
(`services.gnome.at-spi2-core.enable`), which GTK, Qt and AccessKit need.

## Tools protocol

Any app can offer tools to AI apps. It serves `org.malaysia.Tools1` on the
session bus, at any object path, and installs a key file and a D-Bus activation
file, as a GNOME Shell search provider does. This is version 1.

`malaysia-mcp` reads every file, starts an app through D-Bus only when its tools
are listed, and serves all of them, with its own, as one MCP server ([MCP
2025-11-25](https://modelcontextprotocol.io/specification/2025-11-25/server/tools),
and 2025-06-18 and 2025-03-26 for older clients).

```
<datadir>/malaysia/tool-providers/<app-id>.provider
[Tool Provider]
DesktopId=<app-id>.desktop
BusName=org.example.App
ObjectPath=/org/example/App
Version=1
Prefix=example

<datadir>/dbus-1/services/org.example.App.service
[D-BUS Service]
Name=org.example.App
Exec=/usr/bin/example-app --gapplication-service
```

- `<datadir>` is `$XDG_DATA_HOME` or any of `$XDG_DATA_DIRS`; a file in an
  earlier folder hides one of the same name later.
- `DesktopId` must name an installed desktop entry that is not `Hidden`; a
  service with no window of its own may use one with `NoDisplay=true`. Its name
  and icon are what the person sees.

| Member | Signature | What it does |
|---|---|---|
| `ListTools` | `() → s` | A JSON array of MCP `Tool` objects: `name` (`[a-zA-Z0-9_-]{1,40}`), `title`, `description`, `inputSchema`, optional `outputSchema` and `annotations` |
| `CallTool` | `(s name, s arguments_json) → s` | A JSON MCP `CallToolResult`: `content`, optional `structuredContent`, `isError` |
| `ToolsChanged` | signal `()` | The list changed; `malaysia-mcp` lists it again and sends `notifications/tools/list_changed` |

`malaysia-mcp` waits 60 seconds for an answer, then gives the call up.

### Rules for a tool

- **Names.** `malaysia-mcp` calls a tool `<app>_<name>`. `<app>` is up to nine
  lowercase letters and digits of the optional `Prefix`, or else of the last
  part of the app id (`haibara`, `fushi`; App Control sets `control`).
- A digit is added when two apps share it, in file name order, and `-` is turned
  into `_`. That keeps every name within 50 characters of `[A-Za-z0-9_]`, which
  Claude Code, Codex and Gemini CLI all take with their own prefix.
- **Descriptions** are written for an AI that has never seen Malaysia: what the
  tool does, its units and its side effects. `malaysia-mcp` starts each with
  `[<App name>]`.
- **Annotations.** A tool that changes nothing sets `readOnlyHint: true`. A tool
  that may destroy or overwrite sets `destructiveHint: true`; as in MCP, a tool
  that sets neither counts as destructive.
- A destructive tool moves to the Trash and never deletes for good: only Empty
  Trash deletes, behind the shell's own alert.
- **The same tool twice.** Of two apps with a tool of the same name that open a
  common type, the one that is the default for it in `mimeapps.list` is marked
  preferred in both descriptions.

### What malaysia-mcp follows

It follows `ToolsChanged`, provider files that appear, change or go, and changes
of `agent-control` and the allowed apps.

**Where it may start.** It reaches the session through the session bus: the
address in `DBUS_SESSION_BUS_ADDRESS`, or else `$XDG_RUNTIME_DIR/bus`, or else
`/run/user/<uid>/bus`. Started outside the session, over SSH or from a
service, it lacks what the session set, `WAYLAND_DISPLAY` among them. It reads
the environment that systemd's user manager holds, which `malaysia-session`
fills, and starts itself again with each variable it lacked, so that the alert
opens on the session's screen. Without a bus it answers the first request with
an error that says so, and ends.

**What an AI app is told when something fails.** A sentence that says what to
do: the app is not allowed, the app is not running, it did not answer in 60
seconds, the screen is locked, or the alert had no screen to show on. A tool
of an app that did not list its tools answers with that app's problem, and
`describe_desktop` gives it for each app.

Each `malaysia-mcp` owns `org.malaysia.Mcp.p<pid>` and publishes at
`/org/malaysia/Activity` (`org.malaysia.Activity1`) the AI app's name (`Client`)
and the ids of the apps whose tools it called, the latest last (`Accessed`). The
Activity capsule lists them, and gives the control of the pointer to the AI app
whose latest call went to `org.malaysia.Accessibility`.

## Limits

- The alert asks on each call, or never: there is no «Allow for this session».
  The AI app's name in it is the one it gives itself.
- App Control reads no text from BarrierKit apps, and `set_text` and `type_text`
  do not reach their fields; `press_keys` does.
- Settings does not find AI apps installed as Flatpaks, nor Claude Desktop.
- The rest, and what was not run end to end, is in [ROADMAP.md](../ROADMAP.md#search).
