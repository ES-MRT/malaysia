# Protocols

A Wayland protocol is a list of requests an app may make: open a window, read
the clipboard, lock the screen. This page lists those the compositor serves. A
number in parentheses is the version.

## How a request arrives

```mermaid
flowchart LR
  app["Any app"] -->|"public protocol"| smithay["Smithay's code"]
  box["Flatpak app"] -->|"public protocol,<br/>fewer of them"| smithay
  shell["malaysia-shell"] -->|"private protocol"| check["protocols/sibling.rs<br/>which program is it?"]
  smithay --> state["The compositor's state"]
  check -->|"installed beside<br/>the compositor"| own["crates/compositor/src/protocols/"]
  own --> state
```

- **Public protocols** are shared by every Linux desktop. Smithay reads most of
  them; `crates/compositor/src/protocols/` adds the few it does not have.
- **Private ones** are Malaysia's, for what no public protocol offers, such as
  glass. Their definitions live in BarrierKit's `limitless` crate, so the app's
  half and the compositor's half always match.
- **«Only» a program.** The compositor looks up the file behind
  `/proc/<pid>/exe`. It must be the one installed beside the compositor, so
  another program cannot pass as the Dock by taking its name.
- **Sandboxed apps** see fewer protocols; see
  [the security context](#shell-lock-and-capture).

[Add a private protocol](extend.md#add-a-private-protocol) shows the steps.

## Windows

| Protocol | Notes |
|---|---|
| `wl_compositor`, `wl_shm`, `wl_output`, `wl_seat`, `wl_data_device_manager` | |
| `xdg_shell`, `xdg_activation_v1`, `xdg_wm_dialog_v1` | Modal dialogs are sheets. |
| `zxdg_exporter_v2`, `zxdg_importer_v2` | A dialog of another process, such as the portal's Save As, takes the window of the app that asked for it as its parent and opens over it, also in full screen. |
| `xdg-decoration`, `org_kde_kwin_server_decoration` | Server-side title bars. |
| `org_kde_kwin_appmenu` (2) | The D-Bus address of a window's [menu](menu-bar.md#where-the-menus-come-from), from Qt, BarrierKit and Firefox. |
| `gtk_shell1` (4) | A GTK window's `set_dbus_properties` gives the menu bar its `org.gtk.Menus` and `org.gtk.Actions`; of two `gtk_surface1` for one surface the newest wins. The app menu and menu bar capabilities go only to a client that binds it while the menu bar runs. |

## Drawing and displays

| Protocol | Notes |
|---|---|
| `wp_fractional_scale_v1`, `wp_viewporter` | A window's preferred scale is that of the display that shows most of it. |
| `zxdg_output_manager_v1` (3) | The logical size of each display; `grim` and `slurp` need it. |
| `wp_color_manager_v1` (1) | An app says that its picture is sRGB or BT.2020 with the gamma, sRGB or PQ curve, and its luminances, and is told what the display prefers. No ICC profiles, scRGB or mastering display. See [HDR](displays.md#hdr). |
| `wp_presentation` | Hardware vblank times on a display, with a variable refresh under adaptive sync; nested, the time of the swap. |
| `wp_fifo_manager_v1`, `wp_commit_timing_manager_v1` | One frame for each refresh, and frames held until the time they ask for. A surface out of view (minimized, hidden, on another Space, or with the display asleep) moves on once a second, so its app never waits forever. |
| `zwp_linux_dmabuf_v1` (6) | Only with a hardware GPU. A commit waits until its buffer's GPU work is done. Directly on a display, a full-screen window is told the formats that the display shows without composing. |
| `wp_single_pixel_buffer_manager_v1`, `wl_fixes` | |
| `wp_linux_drm_syncobj_manager_v1` | Explicit sync, only directly on a display whose driver has syncobj eventfds. |

## Input

| Protocol | Notes |
|---|---|
| `wp_cursor_shape_v1` | The compositor draws [its own pointer](accessibility.md#find-the-pointer) for each of the 36 shapes, nested too. |
| `zwp_primary_selection_device_manager_v1` | Middle-click paste. |
| `zwp_pointer_constraints_v1`, `zwp_relative_pointer_manager_v1` | Pointer lock and confinement for games and remote desktops, only for the window with the keyboard: another window that takes the keys frees the pointer. Relative motion, accelerated and raw. |
| `zwp_pointer_gestures_v1` (3) | Pinches, holds, and the swipes with a number of fingers that no desktop gesture uses go to the app under the pointer. Only directly on a display. |
| `zwp_text_input_manager_v3`, `zwp_input_method_manager_v2` | An input method types into the focused text field; its popup is placed against the field. Without one, the compositor types [text replacements](settings/keyboard.md#keyboard-navigation-and-text-replacements) and [accents](settings/keyboard.md#accents-and-compose-sequences) into it. An input method gets no keys while the screen is locked or an alert asks the person. |
| `zwp_virtual_keyboard_manager_v1` | `wtype` and on-screen keyboards. The device's keymap holds until a physical key brings back the seat's own; Caps Lock and Num Lock stay as they were. |
| `zwp_keyboard_shortcuts_inhibit_manager_v1` | While an app that is not sandboxed inhibits them, the desktop's shortcuts reach its focused surface as keys; Lock Screen, Force Quit, VT switching and Ctrl+Alt+Backspace still work. |
| `zwlr_virtual_pointer_manager_v1` (2) | `wlrctl` and remote desktops move the pointer, click and scroll. |

## Shell, lock and capture

| Protocol | Notes |
|---|---|
| wlr-layer-shell | Background: `malaysia-wallpaper`. Bottom: `fushi`, and `malaysia-shell` for the [widgets](widgets.md). Top and Overlay: `malaysia-shell`. Others are closed. A surface goes on the display it asks for, else on the main display. The menu bar takes its place before the Dock, whichever opens first, so it keeps the display's full width. |
| `zwlr_foreign_toplevel_manager_v1` (2) | The list of windows, for the Dock, the menu bar and the app switcher. Only `malaysia-shell`. |
| `ext_idle_notifier_v1` (2), `zwp_idle_inhibit_manager_v1` | Idle times for `swayidle` and the like; an inhibitor holds them, the screen lock and the display sleep off while its window or layer is on a Space in view and the screen is not locked. |
| `ext_session_lock_manager_v1` | While locked only the lock surface and the pointer are drawn and keys go only to it. `locked` is sent after the first frame drawn without the desktop. A second lock is refused while the first lock client lives. |
| `ext_image_copy_capture_manager_v1`, `ext_output_image_capture_source_manager_v1` | Screen capture for `malaysia-record`, `grim` and xdg-desktop-portal-wlr: the whole display into a `wl_shm` XRGB8888 or ARGB8888 buffer or, with a hardware GPU, into a dmabuf of those formats that the compositor draws straight into, with the damage since the session's last frame. The pointer is drawn in when asked, only directly on a display. |
| `ext_foreign_toplevel_image_capture_source_manager_v1`, `ext_foreign_toplevel_list_v1` | One window for `malaysia-record`. The list holds only the window last chosen to [record](screenshots.md#recordings), not every open window. |
| `wp_security_context_manager_v1` | Flatpak marks its sandboxed apps; they do not see layer shell, the screen lock, capture, input method, virtual keyboard or virtual pointer, and the shell-only requests of the private protocols are refused to them. |

## Private to Malaysia

| Protocol | Notes |
|---|---|
| `limitless_window_style_v1` (9) | What a surface is, so that it gets the right corner, shadow and glass: the kind of title bar, a panel, a popover with an arrow, a Dock icon, a widget card or a glass knob. |
| `limitless_focus_manager_v1` (11) | What a window learns about its place: the bar that slides over it in full screen, the wallpaper's color behind it, its Desktop, the focused window's menu, and when to move its keyboard focus to its toolbar or menu bar. |
| `limitless_effects_v1` (9) | The [glass and materials](windows.md#materials-and-glass) an app asks for and the compositor draws. |
| `limitless_arrange_v1` (1) | Only from `malaysia-shell`. |
| `limitless_backdrop_manager_v1` (2) | The frames of the windows and the Dock, and where the pointer is, only to `malaysia-wallpaper` and only while it draws a shader; back from it, the snow that lies on each one, which the compositor draws. |
| `limitless_expansion_v1` (3) | `toggle` only from `malaysia-expansion`; `show_app_windows`, `hide_app` and `edit_controls` only from `malaysia-shell`. |
