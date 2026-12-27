use std::path::PathBuf;
use std::{env, fs};

use serde_json::Value;

const SHELL_PALETTES: [(&str, &str); 6] = [
    ("SHELL_LIGHT", "light"),
    ("SHELL_LIGHT_OPAQUE", "light-reduced"),
    ("SHELL_DARK", "dark"),
    ("SHELL_DARK_OPAQUE", "dark-reduced"),
    ("SHELL_DARK_TINT", "dark-tint"),
    ("SHELL_DARK_TINT_OPAQUE", "dark-tint-reduced"),
];

const SHELL_FIELDS: [&str; 10] = [
    "bar",
    "full_screen_bar",
    "dock",
    "text",
    "full_screen_text",
    "tile",
    "tile_active",
    "tile_text_active",
    "separator",
    "indicator",
];

const CONSTANTS: &str = r"
THEME_FADE_WAIT_MS u64 duration.wait-max
LOCK_FADE_MS u64 duration.lock-fade
LOCK_SETTLE_MS u64 duration.lock-settle
GREETINGS_FADE_MS u64 duration.greetings-fade
GREETINGS_DESKTOP_WAIT_MS u64 duration.greetings-desktop-wait-max
GREETINGS_POLL_MS u64 duration.greetings-poll
DESKTOP_SWITCH_OMEGA f32 spring.desktop-switch-omega
DESKTOP_SWITCH_DAMPING f32 spring.desktop-switch-damping
DESKTOP_GAP f32 spring.desktop-gap
DESKTOP_GAP_COLOR Rgba spring.desktop-gap-color
DESKTOP_BACKGROUND Rgba spring.desktop-background
DESKTOP_SHADE Rgba spring.desktop-shade
CURSOR_FALLBACK_SIZE i32 cursor.fallback-size
CURSOR_FALLBACK_COLOR Rgba cursor.fallback-color
CURSOR_AGENT_HALO_DIAMETER f32 cursor.agent-halo-diameter
CURSOR_AGENT_HALO_OPACITY f32 cursor.agent-halo-opacity
CURSOR_AGENT_RELEASE_MS u64 cursor.agent-release-ms
CURSOR_SHAKE_SCALE f32 cursor.shake-scale
CURSOR_SHAKE_OMEGA f32 cursor.shake-omega
CURSOR_SHAKE_DAMPING f32 cursor.shake-damping
CURSOR_SHAKE_MIN_STEP f32 cursor.shake-min-step
CURSOR_SHAKE_MIN_SWING f32 cursor.shake-min-swing
CURSOR_SHAKE_MAX_SWING_MS u64 cursor.shake-max-swing-ms
CURSOR_SHAKE_REVERSALS u32 cursor.shake-reversals
ACCESSIBILITY_TAPS_COUNT u32 accessibility-taps.count
ACCESSIBILITY_TAPS_GAP_MS u64 accessibility-taps.gap-ms
MOUSE_KEYS_FIRST_STEP f64 mouse-keys.first-step
MOUSE_KEYS_TICK_MS u64 mouse-keys.tick-ms
MOUSE_KEYS_SPEED_UP_MS u64 mouse-keys.speed-up-ms
STICKY_KEYS_FONT Font sticky-keys.font
STICKY_KEYS_WIDTH i32 sticky-keys.width
STICKY_KEYS_HEIGHT i32 sticky-keys.height
STICKY_KEYS_RADIUS f32 sticky-keys.radius
STICKY_KEYS_GAP i32 sticky-keys.gap
STICKY_KEYS_MARGIN i32 sticky-keys.margin
STICKY_KEYS_FILL Rgba sticky-keys.fill
STICKY_KEYS_INK Rgba sticky-keys.ink
STICKY_KEYS_LOCKED_FILL Rgba sticky-keys.locked-fill
STICKY_KEYS_LOCKED_INK Rgba sticky-keys.locked-ink
GAME_SHARPNESS_MEDIUM f32 game.sharpness-medium
GAME_SHARPNESS_HIGH f32 game.sharpness-high
GAME_BARS Rgba game.bars
ZOOM_STEP f32 zoom.step
ZOOM_FIRST f32 zoom.first
ZOOM_OMEGA f32 zoom.omega
ZOOM_DAMPING f32 zoom.damping
SCREENSHOT_DIM Rgba screenshot.dim
SCREENSHOT_IDLE_DIM Rgba screenshot.idle-dim
SCREENSHOT_BORDER Rgba screenshot.border
SCREENSHOT_BORDER_GAP Rgba screenshot.border-gap
SCREENSHOT_BORDER_WIDTH i32 screenshot.border-width
SCREENSHOT_HANDLE_FILL Rgba screenshot.handle-fill
SCREENSHOT_THUMBNAIL_EDGE Rgba screenshot.thumbnail-border
SCREENSHOT_THUMBNAIL_SHADOW Rgba screenshot.thumbnail-shadow
EXPANSION_OMEGA f32 spring.expansion-omega
EXPANSION_DAMPING f32 spring.expansion-damping
FULL_SCREEN_OMEGA f32 spring.full-screen-omega
FULL_SCREEN_DAMPING f32 spring.full-screen-damping
TILE_OMEGA f32 spring.tile-omega
TILE_DAMPING f32 spring.tile-damping
WINDOW_CLOSE_OMEGA f32 spring.window-close-omega
WINDOW_CLOSE_DAMPING f32 spring.window-close-damping
SPACES_STRIP_EXPAND_OMEGA f32 spring.spaces-strip-expand-omega
SPACES_STRIP_EXPAND_DAMPING f32 spring.spaces-strip-expand-damping
SPACES_STRIP_ENTRY_OMEGA f32 spring.spaces-strip-entry-omega
SPACES_STRIP_ENTRY_DAMPING f32 spring.spaces-strip-entry-damping
SPACES_STRIP_EXIT_OMEGA f32 spring.spaces-strip-exit-omega
SPACES_STRIP_EXIT_DAMPING f32 spring.spaces-strip-exit-damping
EXPANSION_DROP_OMEGA f32 spring.expansion-drop-omega
EXPANSION_DROP_DAMPING f32 spring.expansion-drop-damping
SPACES_STRIP_SHADOW BoxShadow shadow.spaces-strip
EXPANSION_MARGIN_SIDE i32 expansion.margin-side
EXPANSION_MARGIN_TOP i32 expansion.margin-top
EXPANSION_MARGIN_BOTTOM i32 expansion.margin-bottom
EXPANSION_HOVER_RING_WIDTH i32 expansion.hover-ring-width
EXPANSION_HOVER_RING_OFFSET i32 expansion.hover-ring-offset
EXPANSION_DRAG_FLOOR_SCALE f32 expansion.drag-floor-scale
EXPANSION_WINDOW_GAP f32 expansion.window-gap
EXPANSION_WINDOW_GAP_MIN f32 expansion.window-gap-min
EXPANSION_LONE_INSET f32 expansion.lone-inset
EXPANSION_LONE_HEIGHT_INSET f32 expansion.lone-height-inset
EXPANSION_REVEAL_EDGE i32 expansion.reveal-edge
EXPANSION_REVEAL_FRAME i32 expansion.reveal-frame
EXPANSION_REVEAL_FRAME_CORNER f32 expansion.reveal-frame-corner
EXPANSION_REVEAL_FRAME_COLOR Rgba expansion.reveal-frame-color
EXPANSION_TITLE_FONT Font expansion.title-font
EXPANSION_TITLE_HEIGHT i32 expansion.title-height
EXPANSION_TITLE_PADDING i32 expansion.title-padding
EXPANSION_TITLE_COLOR Rgba expansion.title-color
EXPANSION_TITLE_FILL Rgba expansion.title-fill
EXPANSION_CAPTION_COLOR Rgba expansion.caption-color
EXPANSION_GRID_GAP i32 expansion.grid-gap
FULL_SCREEN_BACKGROUND Rgba full-screen.background
SWIPE_DISTANCE_VERTICAL f64 swipe.distance-vertical
SWIPE_DISTANCE_HORIZONTAL f64 swipe.distance-horizontal
SWIPE_LOCK_DISTANCE f64 swipe.lock-distance
SWIPE_HISTORY_MS u64 swipe.history-ms
SWIPE_FLING_VELOCITY f64 swipe.fling-velocity
SWIPE_DECELERATION f64 swipe.deceleration
SPLIT_DIVIDER_WIDTH i32 full-screen-split.divider-width
SPLIT_HANDLE_WIDTH i32 full-screen-split.handle-width
FULL_SCREEN_UI_BLUR f32 full-screen-ui.blur
FULL_SCREEN_UI_VEIL_LIGHT Rgba full-screen-ui.veil-light
FULL_SCREEN_UI_VEIL_DARK Rgba full-screen-ui.veil-dark
FULL_SCREEN_UI_REDUCED_LIGHT Rgba full-screen-ui.reduced-light
FULL_SCREEN_UI_REDUCED_DARK Rgba full-screen-ui.reduced-dark
SPLIT_HANDLE_HEIGHT i32 full-screen-split.handle-height
SPLIT_MIN_TILE i32 full-screen-split.min-tile
SPLIT_HANDLE_ACTIVE Rgba full-screen-split.handle-active
SPLIT_HANDLE_INACTIVE Rgba full-screen-split.handle-inactive
TILE_PREVIEW_LINE i32 tile-drag.preview-line
TILE_PREVIEW_RADIUS f32 tile-drag.preview-radius
TILE_PREVIEW_COLOR Rgba tile-drag.preview-color
TILE_PREVIEW_FILL Rgba tile-drag.preview-fill
TILE_CORNER_REACH i32 tile-drag.corner-reach
TILE_NEAR_SHARE f64 tile-drag.near-share
TILE_HANDLE_WIDTH i32 tile-drag.handle-width
TILE_HANDLE_HEIGHT i32 tile-drag.handle-height
TILE_HANDLE_REACH i32 tile-drag.handle-reach
TILE_HANDLE_COLOR Rgba tile-drag.handle-color
TILE_HANDLE_SHADOW_SIGMA f32 tile-drag.handle-shadow-sigma
TILE_HANDLE_SHADOW_OPACITY f32 tile-drag.handle-shadow-opacity
SPACES_STRIP_HEIGHT i32 spaces-strip.height
SPACES_STRIP_EXPANDED_HEIGHT i32 spaces-strip.expanded-height
SPACES_STRIP_TINT Rgba spaces-strip.tint
SPACES_STRIP_BLUR f32 spaces-strip.blur
SPACES_STRIP_SATURATION f32 spaces-strip.saturation
SPACES_STRIP_CAP f32 spaces-strip.cap
SPACES_STRIP_LINE Rgba spaces-strip.line
SPACES_THUMBNAIL_HEIGHT i32 spaces-strip.thumbnail-height
SPACES_THUMBNAIL_TOP i32 spaces-strip.thumbnail-top
SPACES_THUMBNAIL_GAP i32 spaces-strip.thumbnail-gap
SPACES_LABEL_CELL i32 spaces-strip.label-cell
SPACES_LABEL_PILL_HEIGHT i32 spaces-strip.label-pill-height
TEXT_HIGHLIGHT_AUTOMATIC [Rgba;2] settings-general.text-highlight-automatic
SETTINGS_HERO_TILE f32 settings-general.hero-tile
SETTINGS_HERO_TILE_RADIUS f32 settings-general.hero-tile-radius
SETTINGS_HERO_GLYPH f32 settings-general.hero-glyph
SETTINGS_PICKER_WIDTH f32 settings-general.picker-width
SETTINGS_PICKER_HEIGHT f32 settings-general.picker-height
SETTINGS_UPDATE_ICON f32 settings-general.update-icon
SETTINGS_UPDATE_ICON_LARGE f32 settings-general.update-icon-large
SETTINGS_UPDATE_SIZE_WIDTH f32 settings-general.update-size-width
SETTINGS_UPDATE_VERSION_WIDTH f32 settings-general.update-version-width
ACCOUNT_PICTURE f32 settings-general.account-picture
ACCOUNT_PICTURE_LARGE f32 settings-general.account-picture-large
ACCOUNT_PICTURE_PAGE f32 settings-general.account-picture-page
ACCOUNT_DEVICE [f32;2] settings-general.account-device
PICTURE_FACE f32 settings-general.picture-face
PICTURE_FACE_RING f32 settings-general.picture-face-ring
PICTURE_FACE_PLUS f32 settings-general.picture-face-plus
PICTURE_SHEET [f32;2] settings-general.picture-sheet
PICTURE_SECTIONS f32 settings-general.picture-sections
PICTURE_PREVIEW f32 settings-general.picture-preview
PICTURE_ZOOM f32 settings-general.picture-zoom
PICTURE_TILE f32 settings-general.picture-tile
PICTURE_CHOICE f32 settings-general.picture-choice
PICTURE_TABS [f32;2] settings-general.picture-tabs
PICTURE_TAB [f32;2] settings-general.picture-tab
PICTURE_GRIDS [[f32;4];3] settings-general.picture-grids
PICTURE_CELLS [[f32;3];3] settings-general.picture-cells
PICTURE_FRAME [f32;2] settings-general.picture-frame
PICTURE_STYLES [[Rgba;2];18] settings-general.picture-styles
PICTURE_EMOJI f32 settings-general.picture-emoji
PICTURE_LETTERS f32 settings-general.picture-letters
PICTURE_MONOGRAMS [[Rgba;2];18] settings-general.picture-monograms
PICTURE_FOOTER f32 settings-general.picture-footer
PICTURE_ROWS [f32;2] settings-general.picture-rows
SETTINGS_SHORTCUTS_WIDTH f32 settings-general.shortcuts-width
SETTINGS_SHORTCUTS_HEIGHT f32 settings-general.shortcuts-height
SETTINGS_SHORTCUT_GROUPS_WIDTH f32 settings-general.shortcut-groups-width
SETTINGS_SHORTCUT_RADIUS f32 settings-general.shortcut-radius
SETTINGS_STORAGE_BAR_HEIGHT f32 settings-general.storage-bar-height
SETTINGS_STORAGE_BAR_RADIUS f32 settings-general.storage-bar-radius
SETTINGS_STORAGE_DOT f32 settings-general.storage-dot
SETTINGS_USAGE_CHART_HEIGHT f32 settings-general.usage-chart-height
SETTINGS_GRAPHICS_TILE Rgba settings-general.graphics-tile
SETTINGS_GRAPHICS_DRAWING [f32;2] settings-general.graphics-drawing
SETTINGS_GRAPHICS_LIST_DRAWING [f32;2] settings-general.graphics-list-drawing
SETTINGS_GRAPHICS_BAR f32 settings-general.graphics-bar
SETTINGS_GRAPHICS_VALUE f32 settings-general.graphics-value
SETTINGS_EQUALIZER_FADER f32 settings-general.equalizer-fader
SETTINGS_EQUALIZER_BAND f32 settings-general.equalizer-band
SETTINGS_EQUALIZER_VALUE f32 settings-general.equalizer-value
SETTINGS_EQUALIZER_SCALE f32 settings-general.equalizer-scale
SETTINGS_EQUALIZER_DASH f32 settings-general.equalizer-dash
SETTINGS_APP_VOLUME_SLIDER f32 settings-general.app-volume-slider
SETTINGS_APP_OUTPUT_MENU f32 settings-general.app-output-menu
SETTINGS_DISPLAY_RIM_TOP Rgba settings-general.display-rim-top
SETTINGS_DISPLAY_RIM_BOTTOM Rgba settings-general.display-rim-bottom
SETTINGS_DISPLAY_BEZEL Rgba settings-general.display-bezel
SETTINGS_DISPLAY_STAND_TOP Rgba settings-general.display-stand-top
SETTINGS_DISPLAY_STAND_MIDDLE Rgba settings-general.display-stand-middle
SETTINGS_DISPLAY_STAND_BOTTOM Rgba settings-general.display-stand-bottom
SETTINGS_DISPLAY_FEET Rgba settings-general.display-feet
SETTINGS_DISPLAY_TURN_MS u64 settings-general.display-turn-ms
SPACES_LABEL_PILL_TOP i32 spaces-strip.label-pill-top
SPACES_LABEL_PILL_RADIUS f32 spaces-strip.label-pill-radius
SPACES_LABEL_PILL_LIFT f32 spaces-strip.label-pill-lift
SPACES_LABEL_FONT Font spaces-strip.label-font
SPACES_EXPANDED_LABEL_FONT Font spaces-strip.expanded-label-font
SPACES_LABEL_GAP i32 spaces-strip.label-gap
SPACES_LABEL_COLOR Rgba spaces-strip.label-color
SPACES_RING_WIDTH i32 spaces-strip.ring-width
SPACES_RING_GAP i32 spaces-strip.ring-gap
SPACES_RING_COLOR_DARK Rgba spaces-strip.ring-color-dark
SPACES_ADD_SIZE i32 spaces-strip.add-size
SPACES_ADD_STROKE i32 spaces-strip.add-stroke
SPACES_ADD_INSET f32 spaces-strip.add-inset
SPACES_ADD_EXPANDED_CENTER f32 spaces-strip.add-expanded-center
SPACES_ADD_COLOR Rgba spaces-strip.add-color
SPACES_ADD_PREVIEW_REACH i32 spaces-strip.add-preview-reach
SPACES_CLOSE_SIZE i32 spaces-strip.close-size
SPACES_CLOSE_COLOR Rgba spaces-strip.close-color
SPACES_CLOSE_CROSS_COLOR Rgba spaces-strip.close-cross-color
SPACES_CLOSE_CROSS_SIZE i32 spaces-strip.close-cross-size
SPACES_CLOSE_CROSS_STROKE f32 spaces-strip.close-cross-stroke
SPACES_CLOSE_DELAY_MS u64 spaces-strip.close-delay-ms
SPACES_CLOSE_PRESSED_COLOR Rgba spaces-strip.close-pressed-color
SPACES_STRIP_ENTRY_DELAY_MS u64 spaces-strip.entry-delay-ms
SPACES_SPLIT_PLACEHOLDER_LEFT Rgba spaces-strip.split-placeholder-left
SPACES_SPLIT_PLACEHOLDER_RIGHT Rgba spaces-strip.split-placeholder-right
SPACES_SPLIT_PLACEHOLDER_PLUS Rgba spaces-strip.split-placeholder-plus
SPACES_SPLIT_LABEL_FADE_MS u64 spaces-strip.split-label-fade-ms
WINDOW_CASCADE_STEP i32 window.cascade-step
WINDOW_CENTER_TOP f32 window.center-top
WINDOW_TILE_MARGIN i32 window.tile-margin
WINDOW_ZOOM_LONGEST_S f32 window.zoom.longest-s
WINDOW_ZOOM_SECONDS_PER_LOG f32 window.zoom.seconds-per-log
WINDOW_ZOOM_LOG_STEP f32 window.zoom.log-step
WINDOW_CLOSE_SCALE f32 window.close-scale
MENUBAR_INSET_X f32 shell.menubar.inset-x
MENUBAR_LARGE_TEXT u32 shell.menubar.large-text
MENUBAR_ITEM_PADDING_X f32 shell.menubar.item-padding-x
MENUBAR_MENU_GAP f32 shell.menubar.menu-gap
MENUBAR_POPUP_MARGIN i32 shell.menubar.popup-margin
MENUBAR_DARK_INK_ABOVE f32 shell.menubar.dark-ink-above
MENUBAR_INK_OVER_LIGHT Rgba shell.menubar.ink-over-light
MENUBAR_INK_OVER_DARK Rgba shell.menubar.ink-over-dark
MENUBAR_TITLE_OPEN_OUTSET_X f32 shell.menubar.title-open.outset-x
MENUBAR_TITLE_OPEN_OVER_LIGHT Rgba shell.menubar.title-open.over-light
MENUBAR_TITLE_OPEN_OVER_DARK Rgba shell.menubar.title-open.over-dark
MENUBAR_STATUS_ITEM_WIDTH f32 shell.menubar.status-item.width
MENUBAR_STATUS_ITEM_OPEN_HEIGHT f32 shell.menubar.status-item.open-height
MENUBAR_STATUS_ITEM_OPEN_OUTSET_X f32 shell.menubar.status-item.open-outset-x
MENUBAR_STATUS_GLYPH f32 shell.menubar.status-item.glyph
MENUBAR_STATUS_SYMBOL f32 shell.menubar.status-item.symbol
MENUBAR_STATUS_BLUETOOTH f32 shell.menubar.status-item.bluetooth
MENUBAR_STATUS_IDLE_INK f32 shell.menubar.status-item.idle-ink
MENUBAR_TRAY_ICON f32 shell.menubar.status-item.tray-icon
MENUBAR_BATTERY_ICON [f32;2] shell.menubar.battery.icon
MENUBAR_BATTERY_LOW f64 shell.menubar.battery.low
MENUBAR_BATTERY_TRACK f32 shell.menubar.battery.track
MENUBAR_BATTERY_BODY_WIDTH f32 shell.menubar.battery.body-width
MENUBAR_BATTERY_BODY_HEIGHT f32 shell.menubar.battery.body-height
MENUBAR_BATTERY_DIGIT_PITCH f32 shell.menubar.battery.digit-pitch
MENUBAR_BATTERY_DIGIT_HEIGHT f32 shell.menubar.battery.digit-height
MENUBAR_BATTERY_HUNDRED_HEIGHT f32 shell.menubar.battery.hundred-height
MENUBAR_BATTERY_HUNDRED_GAP f32 shell.menubar.battery.hundred-gap
MENUBAR_BATTERY_BOLT_GAP f32 shell.menubar.battery.bolt-gap
MENUBAR_BATTERY_LEVEL_MIN f32 shell.menubar.battery.level-min
MENUBAR_CLOCK_TRACKING f32 shell.menubar.clock.tracking
MENUBAR_CLOCK_LIFT f32 shell.menubar.clock.lift
MENUBAR_STATUS_MENU_WIDTH f32 shell.menubar.status-menu.width
MENUBAR_STATUS_MENU_INSET f32 shell.menubar.status-menu.inset
MENUBAR_STATUS_MENU_ROW f32 shell.menubar.status-menu.row
MENUBAR_STATUS_MENU_ICON f32 shell.menubar.status-menu.icon
MENUBAR_STATUS_MENU_ICON_FILL_LIGHT Rgba shell.menubar.status-menu.icon-fill-light
MENUBAR_STATUS_MENU_ICON_INK_LIGHT f32 shell.menubar.status-menu.icon-ink-light
MENUBAR_STATUS_MENU_HEADER f32 shell.menubar.status-menu.header
MENUBAR_STATUS_MENU_SLIDER f32 shell.menubar.status-menu.slider
MENUBAR_STATUS_MENU_SLIDER_ROW f32 shell.menubar.status-menu.slider-row
MENUBAR_STATUS_MENU_SLIDER_SYMBOL f32 shell.menubar.status-menu.slider-symbol
MENUBAR_STATUS_MENU_SLIDER_GAP f32 shell.menubar.status-menu.slider-gap
MENUBAR_STATUS_MENU_RULE_GAP f32 shell.menubar.status-menu.rule-gap
MENUBAR_SOUND_ENHANCEMENTS_WIDTH f32 shell.menubar.sound-enhancements.width
MENUBAR_SOUND_ENHANCEMENTS_FADER f32 shell.menubar.sound-enhancements.fader
MENUBAR_SOUND_ENHANCEMENTS_TONE_LABEL f32 shell.menubar.sound-enhancements.tone-label
MENUBAR_SOUND_ENHANCEMENTS_TONE_VALUE f32 shell.menubar.sound-enhancements.tone-value
CONTROL_CENTER_COLUMNS f32 shell.menubar.control-center.columns
CONTROL_CENTER_MODULE f32 shell.menubar.control-center.module
CONTROL_CENTER_GAP f32 shell.menubar.control-center.gap
CONTROL_CENTER_PADDING f32 shell.menubar.control-center.padding
CONTROL_CENTER_CIRCLE f32 shell.menubar.control-center.circle
CONTROL_CENTER_LABEL_GAP f32 shell.menubar.control-center.label-gap
CONTROL_CENTER_TOP_GAP f32 shell.menubar.control-center.top-gap
CONTROL_CENTER_SCREEN_MARGIN f32 shell.menubar.control-center.screen-margin
CONTROL_CENTER_SLIDER_RADIUS f32 shell.menubar.control-center.slider-radius
CONTROL_CENTER_CARD_RADIUS f32 shell.menubar.control-center.card-radius
CONTROL_CENTER_DISPLAY_TOGGLES f32 shell.menubar.control-center.display-toggles
CONTROL_CENTER_DISPLAY_TOGGLES_GAP f32 shell.menubar.control-center.display-toggles-gap
CONTROL_CENTER_DISPLAY_TOGGLE_LABEL_GAP f32 shell.menubar.control-center.display-toggle-label-gap
CONTROL_CENTER_PILL_HEIGHT f32 shell.menubar.control-center.pill-height
CONTROL_CENTER_PRIVACY_BAND f32 shell.menubar.control-center.privacy-band
CONTROL_CENTER_EDIT_GAP f32 shell.menubar.control-center.edit-gap
CONTROL_CENTER_EDIT_BOTTOM f32 shell.menubar.control-center.edit-bottom
CONTROL_CENTER_BADGE f32 shell.menubar.control-center.badge
CONTROL_CENTER_BADGE_OFFSET [f32;2] shell.menubar.control-center.badge-offset
CONTROLS_GALLERY_WIDTH f32 shell.menubar.control-center.gallery-width
CONTROLS_GALLERY_HEIGHT f32 shell.menubar.control-center.gallery-height
CONTROLS_GALLERY_SIDEBAR f32 shell.menubar.control-center.gallery-sidebar
CONTROLS_GALLERY_SEARCH f32 shell.menubar.control-center.gallery-search
CONTROLS_GALLERY_ROW f32 shell.menubar.control-center.gallery-row
CONTROLS_GALLERY_ICON f32 shell.menubar.control-center.gallery-icon
CONTROLS_GALLERY_GAP f32 shell.menubar.control-center.gallery-gap
CONTROLS_GALLERY_INSET f32 shell.menubar.control-center.gallery-inset
CONTROLS_GALLERY_CORNER f32 shell.menubar.control-center.gallery-corner
CONTROL_CENTER_REFLOW_MS u64 shell.menubar.control-center.reflow-ms
CONTROL_CENTER_GLYPH Font shell.menubar.control-center.glyph
CONTROL_CENTER_SMALL_GLYPH Font shell.menubar.control-center.small-glyph
CONTROL_CENTER_SLIDER_TOP f32 shell.menubar.control-center.slider-top
CONTROL_CENTER_SLIDER_BOTTOM f32 shell.menubar.control-center.slider-bottom
CONTROL_CENTER_SLIDER_GAP f32 shell.menubar.control-center.slider-gap
CONTROL_CENTER_SLIDER_INSET f32 shell.menubar.control-center.slider-inset
CONTROL_CENTER_SLIDER_OUTPUT_GAP f32 shell.menubar.control-center.slider-output-gap
CONTROL_CENTER_PANEL_SLIDER_TOP f32 shell.menubar.control-center.panel-slider-top
CONTROL_CENTER_PANEL_SLIDER_BOTTOM f32 shell.menubar.control-center.panel-slider-bottom
CONTROL_CENTER_OUTPUT_BUTTON f32 shell.menubar.control-center.output-button
CONTROL_CENTER_ARTWORK f32 shell.menubar.control-center.artwork
CONTROL_CENTER_ARTWORK_RADIUS f32 shell.menubar.control-center.artwork-radius
CONTROL_CENTER_TRANSPORT f32 shell.menubar.control-center.transport
CONTROL_CENTER_TRANSPORT_GAP f32 shell.menubar.control-center.transport-gap
CONTROL_CENTER_IDLE_PLAYING_CARD f32 shell.menubar.control-center.idle-playing-card
CONTROL_CENTER_OUTPUTS_AREA f32 shell.menubar.control-center.outputs-area
CONTROL_CENTER_PLAY_GLYPH Font shell.menubar.control-center.play-glyph
CONTROL_CENTER_DISABLED_OPACITY f32 shell.menubar.control-center.disabled-opacity
CONTROL_CENTER_LIFT_SCALE f32 shell.menubar.control-center.lift-scale
CONTROL_CENTER_BADGE_FILL Rgba shell.menubar.control-center.badge-fill
CONTROL_CENTER_BADGE_INK Rgba shell.menubar.control-center.badge-ink
CONTROLS_GALLERY_SELECTION_LIGHT Rgba shell.menubar.control-center.gallery-selection-light
CONTROLS_GALLERY_SELECTION_DARK Rgba shell.menubar.control-center.gallery-selection-dark
CONTROLS_GALLERY_HEADING_DARK Rgba shell.menubar.control-center.gallery-heading-dark
CONTROLS_GALLERY_SEARCH_FILL_DARK Rgba shell.menubar.control-center.gallery-search-fill-dark
CONTROLS_GALLERY_SEARCH_RIM_DARK Rgba shell.menubar.control-center.gallery-search-rim-dark
CONTROL_CENTER_TINT_LIGHT Rgba shell.menubar.control-center.tint-light
CONTROL_CENTER_TINT_DARK Rgba shell.menubar.control-center.tint-dark
CONTROL_CENTER_MODULE_LIGHT Rgba shell.menubar.control-center.module-light
CONTROL_CENTER_MODULE_DARK Rgba shell.menubar.control-center.module-dark
CONTROL_CENTER_LIT Rgba shell.menubar.control-center.lit
CONTROL_CENTER_LIT_INK Rgba shell.menubar.control-center.lit-ink
CONTROL_CENTER_SUBTITLE_DARK Rgba shell.menubar.control-center.subtitle-dark
CONTROL_CENTER_OFF_LIGHT Rgba shell.menubar.control-center.off-light
CONTROL_CENTER_OFF_DARK Rgba shell.menubar.control-center.off-dark
CONTROL_CENTER_OFF_GLASS Rgba shell.menubar.control-center.off-glass
CONTROL_CENTER_ARTWORK_LIGHT Rgba shell.menubar.control-center.artwork-light
CONTROL_CENTER_ARTWORK_DARK Rgba shell.menubar.control-center.artwork-dark
CONTROL_CENTER_WELL_LIGHT Rgba shell.menubar.control-center.well-light
CONTROL_CENTER_WELL_DARK Rgba shell.menubar.control-center.well-dark
CONTROL_CENTER_PANEL_BLUR f32 shell.menubar.control-center.panel-blur
CONTROL_CENTER_PANEL_FEATHER f32 shell.menubar.control-center.panel-feather
MENUBAR_CAPSULE_HEIGHT f32 shell.menubar.capsule.height
MENUBAR_CAPSULE_PADDING_X f32 shell.menubar.capsule.padding-x
MENUBAR_CAPSULE_MARGIN_X f32 shell.menubar.capsule.margin-x
MENUBAR_CAPSULE_GAP f32 shell.menubar.capsule.gap
MENUBAR_CAPSULE_COUNT_GAP f32 shell.menubar.capsule.count-gap
MENUBAR_CAPSULE_CONTENT f32 shell.menubar.capsule.content
MENUBAR_CAPSULE_ARTWORK_RADIUS f32 shell.menubar.capsule.artwork-radius
MENUBAR_CAPSULE_FILL Rgba shell.menubar.capsule.fill
MENUBAR_CAPSULE_INK Rgba shell.menubar.capsule.ink
MENUBAR_CAPSULE_RIM Rgba shell.menubar.capsule.rim
MENUBAR_CAPSULE_RIM_STRONG Rgba shell.menubar.capsule.rim-strong
MENUBAR_CAPSULE_RIM_ACTIVITY Rgba shell.menubar.capsule.rim-activity
MENUBAR_CAPSULE_RIM_STRONG_BELOW f32 shell.menubar.capsule.rim-strong-below
MENUBAR_CAPSULE_PANEL_RADIUS f32 shell.menubar.capsule.panel-radius
MENUBAR_CAPSULE_PANEL_VEIL Rgba shell.menubar.capsule.panel-veil
ACTIVITY_WIDTH f32 shell.menubar.activity.width
ACTIVITY_ROW f32 shell.menubar.activity.row
ACTIVITY_PADDING_Y f32 shell.menubar.activity.padding-y
ACTIVITY_INSET_X f32 shell.menubar.activity.inset-x
ACTIVITY_SEPARATOR_INSET f32 shell.menubar.activity.separator-inset
ACTIVITY_ICON f32 shell.menubar.activity.icon
ACTIVITY_GAP f32 shell.menubar.activity.gap
ACTIVITY_BUTTON f32 shell.menubar.activity.button
ACTIVITY_GLYPH f32 shell.menubar.activity.glyph
ACTIVITY_BUTTON_FILL Rgba shell.menubar.activity.button-fill
NOW_PLAYING_WIDTH f32 shell.menubar.now-playing.width
NOW_PLAYING_ARTWORK f32 shell.menubar.now-playing.artwork
NOW_PLAYING_ARTWORK_RADIUS f32 shell.menubar.now-playing.artwork-radius
NOW_PLAYING_PADDING f32 shell.menubar.now-playing.padding
NOW_PLAYING_TEXT_GAP f32 shell.menubar.now-playing.text-gap
NOW_PLAYING_PROGRESS_GAP f32 shell.menubar.now-playing.progress-gap
NOW_PLAYING_TRACK f32 shell.menubar.now-playing.track
NOW_PLAYING_TIME_GAP f32 shell.menubar.now-playing.time-gap
NOW_PLAYING_TRANSPORT_GAP f32 shell.menubar.now-playing.transport-gap
NOW_PLAYING_TRANSPORT f32 shell.menubar.now-playing.transport
NOW_PLAYING_TRANSPORT_PITCH f32 shell.menubar.now-playing.transport-pitch
NOW_PLAYING_GLYPH Font shell.menubar.now-playing.glyph
NOW_PLAYING_SKIP_GLYPH Font shell.menubar.now-playing.skip-glyph
WAVEFORM_BARS usize shell.menubar.waveform.bars
WAVEFORM_BAR f32 shell.menubar.waveform.bar
WAVEFORM_GAP f32 shell.menubar.waveform.gap
WAVEFORM_HEIGHT f32 shell.menubar.waveform.height
WAVEFORM_TAPER f32 shell.menubar.waveform.taper
WAVEFORM_LIGHTNESS f32 shell.menubar.waveform.lightness
WAVEFORM_PAUSED_OPACITY f32 shell.menubar.waveform.paused-opacity
LOCK_DATE_TOP f32 shell.lock.date-top
LOCK_DATE_FONT Font shell.lock.date-font
LOCK_DATE_INK Rgba shell.lock.date-ink
LOCK_DATE_TRACKING f32 shell.lock.date-tracking
LOCK_DATE_RADIUS u32 shell.lock.date-radius
LOCK_DATE_FACE [f32;3] shell.lock.date-face
LOCK_REFERENCE_HEIGHT f32 shell.lock.reference-height
LOCK_CLOCK_HEIGHT f32 shell.lock.clock-height
LOCK_CLOCK_MARGIN [f32;2] shell.lock.clock-margin
LOCK_CLOCK_RADIUS u32 shell.lock.clock-radius
LOCK_CLOCK_LENS [f32;3] shell.lock.clock-lens
LOCK_CLOCK_BLUR f32 shell.lock.clock-blur
LOCK_CLOCK_FACE [f32;3] shell.lock.clock-face
LOCK_CLOCK_LIGHT [f32;3] shell.lock.clock-light
LOCK_CLOCK_OUTLINE [f32;2] shell.lock.clock-outline
LOCK_TIME_INK Rgba shell.lock.time-ink
LOCK_PICTURE f32 shell.lock.picture
LOCK_NAME_FONT Font shell.lock.name-font
LOCK_PICTURE_GAP f32 shell.lock.picture-gap
LOCK_NAME_GAP f32 shell.lock.name-gap
LOCK_FIELD_WIDTH f32 shell.lock.field-width
LOCK_FIELD_HEIGHT f32 shell.lock.field-height
LOCK_FIELD_BOTTOM f32 shell.lock.field-bottom
LOCK_FIELD_PADDING f32 shell.lock.field-padding
LOCK_FIELD_VEIL Rgba shell.lock.field-veil
LOCK_FIELD_CHECKING_OPACITY f32 shell.lock.field-checking-opacity
LOCK_FIELD_FONT Font shell.lock.field-font
LOCK_PLACEHOLDER_INK Rgba shell.lock.placeholder-ink
LOCK_DOT f32 shell.lock.dot
LOCK_DOT_GAP f32 shell.lock.dot-gap
LOCK_BUTTON f32 shell.lock.button
LOCK_BUTTON_STROKE f32 shell.lock.button-stroke
LOCK_BUTTON_INK Rgba shell.lock.button-ink
LOCK_BANNER_WIDTH f32 shell.lock.banner-width
LOCK_BANNER_TOP f32 shell.lock.banner-top
LOCK_BANNER_MARGIN f32 shell.lock.banner-margin
LOCK_BANNER_ICON f32 shell.lock.banner-icon
LOCK_BANNER_PADDING f32 shell.lock.banner-padding
LOCK_STACK_PEEK f32 shell.lock.stack-peek
LOCK_STACK_INSET f32 shell.lock.stack-inset
LOCK_STATUS_TOP f32 shell.lock.status-top
LOCK_STATUS_MARGIN f32 shell.lock.status-margin
LOCK_STATUS_GAP f32 shell.lock.status-gap
LOCK_PILL_HEIGHT f32 shell.lock.pill-height
LOCK_PILL_PADDING f32 shell.lock.pill-padding
LOCK_PILL_ARTWORK f32 shell.lock.pill-artwork
LOCK_PILL_ARTWORK_RADIUS f32 shell.lock.pill-artwork-radius
LOCK_PILL_VEIL Rgba shell.lock.pill-veil
LOCK_PANEL_GAP f32 shell.lock.panel-gap
LOCK_PANEL_RADIUS f32 shell.lock.panel-radius
LOCK_PANEL_BLUR f32 shell.lock.panel-blur
LOCK_FOOT_BOTTOM f32 shell.lock.foot-bottom
LOCK_FOOT_GAP f32 shell.lock.foot-gap
LOCK_MESSAGE_WIDTH f32 shell.lock.message-width
LOCK_POWER_FONT Font shell.lock.power-font
LOCK_POWER_BUTTON f32 shell.lock.power-button
LOCK_POWER_SYMBOL f32 shell.lock.power-symbol
LOCK_POWER_GAP f32 shell.lock.power-gap
LOCK_POWER_WIDTH f32 shell.lock.power-width
POWER_ALERT_DISC f32 shell.power-alert.disc
POWER_ALERT_DISC_FILL Rgba shell.power-alert.disc-fill
POWER_ALERT_INK Rgba shell.power-alert.ink
POWER_ALERT_POWER_POINTS f32 shell.power-alert.power-points
POWER_ALERT_RESTART_POINTS f32 shell.power-alert.restart-points
POWER_ALERT_LOG_OUT_POINTS f32 shell.power-alert.log-out-points
POWER_ALERT_LOG_OUT_BACK f32 shell.power-alert.log-out-back
AUTH_PANEL_INSET f32 shell.auth.panel-inset
AUTH_PANEL_TEXT_GAP f32 shell.auth.panel-text-gap
AUTH_PANEL_FIELDS_TOP f32 shell.auth.panel-fields-top
AUTH_PANEL_FIELD_GAP f32 shell.auth.panel-field-gap
AUTH_PANEL_BUTTONS_TOP f32 shell.auth.panel-buttons-top
AUTH_PANEL_BUTTON_GAP f32 shell.auth.panel-button-gap
AUTH_LOCK_CIRCLE f32 shell.auth.lock-circle
AUTH_LOCK_GLYPH f32 shell.auth.lock-glyph
AUTH_LOCK_BADGE f32 shell.auth.lock-badge
AUTH_LOCK_BADGE_OVERHANG f32 shell.auth.lock-badge-overhang
AUTH_LOCK_CIRCLE_FILL Rgba shell.auth.lock-circle-fill
AUTH_LOCK_INK Rgba shell.auth.lock-ink
AUTH_SHAKE_DISTANCE f32 shell.auth.shake-distance
AUTH_SHAKE_MS u64 shell.auth.shake-ms
AUTH_SHAKES u32 shell.auth.shakes
NOTIFICATION_WIDTH f32 shell.notifications.width
NOTIFICATION_RADIUS f32 shell.notifications.radius
NOTIFICATION_PADDING f32 shell.notifications.padding
NOTIFICATION_GAP f32 shell.notifications.gap
NOTIFICATION_MARGIN f32 shell.notifications.margin
NOTIFICATION_TOP f32 shell.notifications.top
NOTIFICATION_ICON f32 shell.notifications.icon
NOTIFICATION_PICTURE_RADIUS f32 shell.notifications.picture-radius
NOTIFICATION_TEXT_FADE f32 shell.notifications.text-fade
NOTIFICATION_EMPTY_TOP f32 shell.notifications.empty-top
NOTIFICATION_EMPTY_GAP f32 shell.notifications.empty-gap
NOTIFICATION_TEXT_GAP f32 shell.notifications.text-gap
NOTIFICATION_CLOSE f32 shell.notifications.close
NOTIFICATION_CLOSE_INSET [f32;2] shell.notifications.close-inset
NOTIFICATION_BODY_LINES usize shell.notifications.body-lines
NOTIFICATION_STACK_PEEK f32 shell.notifications.stack-peek
NOTIFICATION_STACK_INSET f32 shell.notifications.stack-inset
NOTIFICATION_STACK_LAYERS usize shell.notifications.stack-layers
NOTIFICATION_MAX_BANNERS usize shell.notifications.max-banners
NOTIFICATION_KEPT usize shell.notifications.kept
NOTIFICATION_KEPT_PER_APP usize shell.notifications.kept-per-app
NOTIFICATION_BANNER_MS u64 shell.notifications.banner-ms
NOTIFICATION_SLIDE_IN_MS u64 shell.notifications.slide-in-ms
NOTIFICATION_SLIDE_OUT_MS u64 shell.notifications.slide-out-ms
NOTIFICATION_VEIL_LIGHT Rgba shell.notifications.veil-light
NOTIFICATION_VEIL_DARK Rgba shell.notifications.veil-dark
WIDGET_SMALL f32 shell.widget.small
WIDGET_RADIUS f32 shell.widget.radius
WIDGET_LIGHT_WIDTH f32 shell.widget.light-width
WIDGET_LIGHT_RIM [f32;2] shell.widget.light-rim
WIDGET_LIGHT_GLOW [f32;2] shell.widget.light-glow
WIDGET_LIGHT_POWER f32 shell.widget.light-power
WIDGET_CARD_BLACK [Rgba;2] shell.widget.card-black
WIDGET_CARD_FLAT [Rgba;2] shell.widget.card-flat
WIDGET_CARD_VEIL [Rgba;2] shell.widget.card-veil
WIDGET_CARD_GRAY [Rgba;2] shell.widget.card-gray
WIDGET_CARD_PODCASTS [Rgba;2] shell.widget.card-podcasts
WIDGET_CARD_JOURNAL [Rgba;2] shell.widget.card-journal
WIDGET_CARD_TIPS [Rgba;2] shell.widget.card-tips
WIDGET_BAND_NOTES [Rgba;2] shell.widget.band-notes
WIDGET_BAND f32 shell.widget.band
WIDGET_PADDING f32 shell.widget.padding
WIDGET_GAP f32 shell.widget.gap
WIDGET_OUTLINE f32 shell.widget.outline
WIDGET_INSET f32 shell.widget.inset
WIDGET_RING f32 shell.widget.ring
WIDGET_GALLERY_WIDTH f32 shell.widget.gallery-width
WIDGET_GALLERY_HEIGHT f32 shell.widget.gallery-height
WIDGET_GALLERY_CORNER f32 shell.widget.gallery-corner
WIDGET_GALLERY_ROW f32 shell.widget.gallery-row
WIDGET_GALLERY_BLUR f32 shell.widget.gallery-blur
WIDGET_GALLERY_VEIL_LIGHT Rgba shell.widget.gallery-veil-light
WIDGET_GALLERY_VEIL_DARK Rgba shell.widget.gallery-veil-dark
WIDGET_GALLERY_PREVIEW [f32;2] shell.widget.gallery-preview
WIDGET_GALLERY_PREVIEW_SCALE f32 shell.widget.gallery-preview-scale
WIDGET_GALLERY_PREVIEW_GAP f32 shell.widget.gallery-preview-gap
WIDGET_SUGGESTION_SCALE f32 shell.widget.suggestion-scale
WIDGET_DIGITS f32 shell.widget.digits
WIDGET_DATE_DIGITS f32 shell.widget.date-digits
WIDGET_DAY_DIGITS f32 shell.widget.day-digits
WIDGET_MONTH_ROW f32 shell.widget.month-row
WIDGET_HOURS f32 shell.widget.hours
WIDGET_LINE f32 shell.widget.line
WIDGET_LINE_OPACITY f32 shell.widget.line-opacity
WIDGET_DIMMED_VEIL Rgba shell.widget.dimmed-veil
WIDGET_DIMMED_INK f32 shell.widget.dimmed-ink
WIDGET_DIMMED_LABEL [f32;2] shell.widget.dimmed-label
WIDGET_EVENT_FILL f32 shell.widget.event-fill
WIDGET_CLOCK_DAY Rgba shell.widget.clock-day
WIDGET_CLOCK_NIGHT Rgba shell.widget.clock-night
WIDGET_CLOCK_DARK_DIAL Rgba shell.widget.clock-dark-dial
WIDGET_CLOCK_TICK [f32;2] shell.widget.clock-tick
WIDGET_CLOCK_TICK_WIDTH f32 shell.widget.clock-tick-width
WIDGET_CLOCK_NUMERAL f32 shell.widget.clock-numeral
WIDGET_CLOCK_NUMERAL_RING f32 shell.widget.clock-numeral-ring
WIDGET_CLOCK_HOUR_HAND f32 shell.widget.clock-hour-hand
WIDGET_CLOCK_MINUTE_HAND f32 shell.widget.clock-minute-hand
WIDGET_CLOCK_HAND_WIDTH f32 shell.widget.clock-hand-width
WIDGET_CLOCK_HAND_NECK [f32;2] shell.widget.clock-hand-neck
WIDGET_CLOCK_SECOND_HAND [f32;2] shell.widget.clock-second-hand
WIDGET_CLOCK_SECOND_WIDTH f32 shell.widget.clock-second-width
WIDGET_CLOCK_HUB [f32;3] shell.widget.clock-hub
WIDGET_CLOCK_WORDS [f32;2] shell.widget.clock-words
WIDGET_CLOCK_WORDS_FADE f32 shell.widget.clock-words-fade
WIDGET_CLOCK_WORDS_SIZE f32 shell.widget.clock-words-size
WIDGET_DIAL_TICK [f32;2] shell.widget.dial-tick
WIDGET_DIAL_TICK_WIDTH f32 shell.widget.dial-tick-width
WIDGET_DIAL_FADE f32 shell.widget.dial-fade
WIDGET_DIAL_DIGITS f32 shell.widget.dial-digits
WIDGET_DIAL_WORDS f32 shell.widget.dial-words
WIDGET_SKY_CLEAR_DAY [Rgba;2] shell.widget.sky-clear-day
WIDGET_SKY_CLEAR_NIGHT [Rgba;2] shell.widget.sky-clear-night
WIDGET_SKY_CLOUDY_DAY [Rgba;2] shell.widget.sky-cloudy-day
WIDGET_SKY_CLOUDY_NIGHT [Rgba;2] shell.widget.sky-cloudy-night
WIDGET_SKY_INK Rgba shell.widget.sky-ink
WIDGET_SKY_SECONDARY_OPACITY f32 shell.widget.sky-secondary-opacity
WIDGET_SKY_LINE_OPACITY f32 shell.widget.sky-line-opacity
WIDGET_SUN Rgba shell.widget.sun
WIDGET_RAIN Rgba shell.widget.rain
WIDGET_WEATHER_ICON f32 shell.widget.weather-icon
WIDGET_DAY_BAR f32 shell.widget.day-bar
WIDGET_DAY_WARMTH [Rgba;2] shell.widget.day-warmth
WIDGET_DAY_TRACK Rgba shell.widget.day-track
WIDGET_SUN_PATH f32 shell.widget.sun-path
WIDGET_PICTURE f32 shell.widget.picture
WIDGET_AVATAR [f32;2] shell.widget.avatar
WIDGET_LIST_GAP f32 shell.widget.list-gap
WIDGET_BADGE f32 shell.widget.badge
WIDGET_AVATAR_TOP f32 shell.widget.avatar-top
WIDGET_AVATAR_SHADOW [f32;2] shell.widget.avatar-shadow
WIDGET_PHOTO_SHADE Rgba shell.widget.photo-shade
WIDGET_PLAY [f32;2] shell.widget.play
WIDGET_PLAY_OPACITY f32 shell.widget.play-opacity
WIDGET_CHARGE [f32;2] shell.widget.charge
WIDGET_BATTERY_SYMBOL [f32;2] shell.widget.battery-symbol
WIDGET_AVATAR_SHADE [Rgba;2] shell.widget.avatar-shade
WIDGET_APP [f32;2] shell.widget.app
WIDGET_PANE [f32;2] shell.widget.pane
WIDGET_SHORTCUTS [Rgba;6] shell.widget.shortcuts
WIDGET_SHORTCUT_INSET f32 shell.widget.shortcut-inset
WIDGET_SHORTCUT_GAP f32 shell.widget.shortcut-gap
WIDGET_SHORTCUT_RADIUS f32 shell.widget.shortcut-radius
WIDGET_SHORTCUT_GLYPH [f32;2] shell.widget.shortcut-glyph
WIDGET_SHORTCUT_LONE f32 shell.widget.shortcut-lone
WIDGET_JOURNAL_INK [Rgba;2] shell.widget.journal-ink
WIDGET_JOURNAL_BUTTON [Rgba;2] shell.widget.journal-button
WIDGET_TIPS_INK [Rgba;2] shell.widget.tips-ink
WIDGET_BIG_COUNT f32 shell.widget.big-count
WIDGET_NOTE_ROW [f32;2] shell.widget.note-row
WIDGET_COVER [f32;2] shell.widget.cover
WIDGET_HERO f32 shell.widget.hero
WIDGET_HERO_COVER f32 shell.widget.hero-cover
WIDGET_PANE_OPACITY f32 shell.widget.pane-opacity
WIDGET_CHART [f32;2] shell.widget.chart
DOCK_MINIMIZE_MS u64 shell.dock.minimize-ms
DOCK_MINIMIZE_PINCH f32 shell.dock.minimize-pinch
DOCK_BOUNCE_MS u64 shell.dock.bounce-ms
DOCK_BOUNCE_HEIGHT f32 shell.dock.bounce-height
DOCK_LAUNCH_TIMEOUT_MS u64 shell.dock.launch-timeout-ms
DOCK_ICON f32 shell.dock.icon
DOCK_TILE_SIZE f32 shell.dock.tile-size
DOCK_HEIGHT f32 shell.dock.height
DOCK_EDGE_GAP f32 shell.dock.edge-gap
DOCK_END_PADDING f32 shell.dock.end-padding
DOCK_RADIUS f32 shell.dock.radius
DOCK_SEPARATOR_SLOT f32 shell.dock.separator-slot
DOCK_SEPARATOR_LENGTH f32 shell.dock.separator-length
DOCK_DOT f32 shell.dock.dot
DOCK_DOT_CENTER_INSET f32 shell.dock.dot-center-inset
DOCK_LABEL_RADIUS f32 shell.dock.label-radius
DOCK_LABEL_ARROW_WIDTH f32 shell.dock.label-arrow-width
DOCK_LABEL_ARROW_HEIGHT f32 shell.dock.label-arrow-height
DOCK_LABEL_ARROW_TIP_RADIUS f32 shell.dock.label-arrow-tip-radius
DOCK_LABEL_ARROW_FILLET f32 shell.dock.label-arrow-fillet
DOCK_LABEL_PADDING_X f32 shell.dock.label-padding-x
DOCK_LABEL_PADDING_Y f32 shell.dock.label-padding-y
DOCK_LABEL_SUBTITLE_PADDING_Y f32 shell.dock.label-subtitle-padding-y
DOCK_LABEL_GAP f32 shell.dock.label-gap
DOCK_MENU_ARROW_TIP_RADIUS f32 shell.dock.menu-arrow-tip-radius
DOCK_MENU_ARROW_FILLET f32 shell.dock.menu-arrow-fillet
DOCK_MENU_GAP f32 shell.dock.menu-gap
DOCK_MENU_RADIUS f32 shell.dock.menu-radius
DOCK_MENU_MIN_WIDTH f32 shell.dock.menu-min-width
DOCK_MENU_LEADING_COLUMN f32 shell.dock.menu-leading-column
DOCK_REDUCED_MIX_DARK [f32;4] shell.dock.reduced-mix-dark
DOCK_REDUCED_MIX_LIGHT [f32;4] shell.dock.reduced-mix-light
DOCK_REDUCED_OUTLINE_DARK Rgba shell.dock.reduced-outline-dark
DOCK_REDUCED_OUTLINE_LIGHT Rgba shell.dock.reduced-outline-light
DOCK_REDUCED_RIM_DARK [f32;3] shell.dock.reduced-rim-dark
DOCK_REDUCED_RIM_LIGHT [f32;3] shell.dock.reduced-rim-light
DOCK_REDUCED_RIM_GLOW_DEPTH f32 shell.dock.reduced-rim-glow-depth
DOCK_REDUCED_SEPARATOR_DARK f32 shell.dock.reduced-separator-dark
DOCK_REDUCED_SEPARATOR_LIGHT f32 shell.dock.reduced-separator-light
DOCK_GLASS_FACE_LIGHT [f32;4] shell.dock.glass-face-light
DOCK_GLASS_FACE_DARK [f32;4] shell.dock.glass-face-dark
HAIBARA_WIDTH f32 shell.haibara.width
HAIBARA_BAR_HEIGHT f32 shell.haibara.bar-height
HAIBARA_GLYPH f32 shell.haibara.glyph
HAIBARA_GLYPH_INSET f32 shell.haibara.glyph-inset
HAIBARA_TEXT_INSET f32 shell.haibara.text-inset
HAIBARA_RADIUS f32 shell.haibara.radius
HAIBARA_RESULTS_HEIGHT f32 shell.haibara.results-height
HAIBARA_LIST_PADDING f32 shell.haibara.list-padding
HAIBARA_DIVIDER_INSET f32 shell.haibara.divider-inset
HAIBARA_ROW_HEIGHT f32 shell.haibara.row-height
HAIBARA_ROW_INSET f32 shell.haibara.row-inset
HAIBARA_ROW_RADIUS f32 shell.haibara.row-radius
HAIBARA_APP_ICON f32 shell.haibara.app-icon
HAIBARA_FILE_ICON f32 shell.haibara.file-icon
HAIBARA_FIELD_ICON f32 shell.haibara.field-icon
HAIBARA_TITLE_INSET f32 shell.haibara.title-inset
HAIBARA_CHIP_HEIGHT f32 shell.haibara.chip-height
HAIBARA_BUTTON f32 shell.haibara.button
HAIBARA_BUTTON_PITCH f32 shell.haibara.button-pitch
HAIBARA_HOVER_FIELD f32 shell.haibara.hover-field
HAIBARA_APPS_WIDTH f32 shell.haibara.apps-width
HAIBARA_APPS_HEIGHT f32 shell.haibara.apps-height
HAIBARA_APPS_COLUMNS usize shell.haibara.apps-columns
HAIBARA_APPS_CELL_HEIGHT f32 shell.haibara.apps-cell-height
HAIBARA_APPS_ICON f32 shell.haibara.apps-icon
HAIBARA_FILES_HEIGHT f32 shell.haibara.files-height
HAIBARA_FILES_COLUMNS usize shell.haibara.files-columns
HAIBARA_CLIPBOARD_HEIGHT f32 shell.haibara.clipboard-height
HAIBARA_QUICK_LOOK_WIDTH f32 shell.haibara.quick-look-width
HAIBARA_QUICK_LOOK_HEIGHT f32 shell.haibara.quick-look-height
HAIBARA_OPEN_MS u64 shell.haibara.open-ms
HAIBARA_OPEN_CURVE [f32;4] shell.haibara.open-curve
HAIBARA_OPEN_STRETCH f32 shell.haibara.open-stretch
HAIBARA_OPEN_STRETCH_MS u64 shell.haibara.open-stretch-ms
HAIBARA_OPEN_STRETCH_CURVE [f32;4] shell.haibara.open-stretch-curve
HAIBARA_GROW_MS u64 shell.haibara.grow-ms
HAIBARA_GROW_CURVE [f32;4] shell.haibara.grow-curve
HAIBARA_COLLAPSE_MS u64 shell.haibara.collapse-ms
HAIBARA_COLLAPSE_CURVE [f32;4] shell.haibara.collapse-curve
HAIBARA_CLOSE_MS u64 shell.haibara.close-ms
HAIBARA_CLICK_CLOSE_MS u64 shell.haibara.click-close-ms
HAIBARA_CLOSE_CURVE [f32;4] shell.haibara.close-curve
HAIBARA_CLOSE_BLUR f32 shell.haibara.close-blur
HAIBARA_OPEN_BLUR f32 shell.haibara.open-blur
HAIBARA_IDLE_MS u64 shell.haibara.idle-ms
HAIBARA_APPS_OPEN_MS u64 shell.haibara.apps-open-ms
HAIBARA_APPS_CLOSE_MS u64 shell.haibara.apps-close-ms
HAIBARA_APPS_ZOOM f32 shell.haibara.apps-zoom
HAIBARA_GLASS_BLUR_LIGHT f32 shell.haibara.glass-blur-light
HAIBARA_GLASS_BLUR_DARK f32 shell.haibara.glass-blur-dark
HAIBARA_GLASS_SATURATION_LIGHT f32 shell.haibara.glass-saturation-light
HAIBARA_GLASS_SATURATION_DARK f32 shell.haibara.glass-saturation-dark
HAIBARA_GLASS_TINT_LIGHT Rgba shell.haibara.glass-tint-light
HAIBARA_GLASS_TINT_DARK Rgba shell.haibara.glass-tint-dark
HAIBARA_GLASS_LIFT_LIGHT f32 shell.haibara.glass-lift-light
HAIBARA_GLASS_LIFT_DARK f32 shell.haibara.glass-lift-dark
HAIBARA_GLASS_LUMA_CAP_LIGHT f32 shell.haibara.glass-luma-cap-light
HAIBARA_GLASS_LUMA_CAP_DARK f32 shell.haibara.glass-luma-cap-dark
HAIBARA_SELECTION Rgba shell.haibara.selection
HAIBARA_TOP_HIT_LIGHT Rgba shell.haibara.top-hit-light
HAIBARA_TOP_HIT_DARK Rgba shell.haibara.top-hit-dark
HAIBARA_RIM_LIGHT Rgba shell.haibara.rim-light
HAIBARA_RIM_DARK Rgba shell.haibara.rim-dark
HAIBARA_OUTLINE_LIGHT Rgba shell.haibara.outline-light
HAIBARA_OUTLINE_DARK Rgba shell.haibara.outline-dark
HAIBARA_SHADOW_LIGHT Rgba shell.haibara.shadow-light
HAIBARA_SHADOW_DARK Rgba shell.haibara.shadow-dark
HAIBARA_SHADOW_Y f32 shell.haibara.shadow-y
HAIBARA_SHADOW_BLUR_LIGHT f32 shell.haibara.shadow-blur-light
HAIBARA_SHADOW_BLUR_DARK f32 shell.haibara.shadow-blur-dark
ABOUT_WIDTH u32 shell.about.width
ABOUT_HEIGHT u32 shell.about.height
ABOUT_DRAWING_TOP f32 shell.about.drawing-top
ABOUT_DRAWING_WIDTH f32 shell.about.drawing-width
ABOUT_DRAWING_HEIGHT f32 shell.about.drawing-height
ABOUT_TITLE_GAP f32 shell.about.title-gap
ABOUT_SPECS_GAP f32 shell.about.specs-gap
ABOUT_COLUMN_GAP f32 shell.about.column-gap
ABOUT_LABEL_WIDTH f32 shell.about.label-width
ABOUT_VALUE_WIDTH f32 shell.about.value-width
ABOUT_ROW_GAP f32 shell.about.row-gap
ABOUT_FOOTER_BOTTOM f32 shell.about.footer-bottom
ABOUT_PANEL_WIDTH u32 shell.about-panel.width
ABOUT_PANEL_HEIGHT u32 shell.about-panel.height
ABOUT_PANEL_ICON f32 shell.about-panel.icon
ABOUT_PANEL_ICON_TOP f32 shell.about-panel.icon-top
ABOUT_PANEL_NAME_GAP f32 shell.about-panel.name-gap
ABOUT_PANEL_DESCRIPTION_GAP f32 shell.about-panel.description-gap
ABOUT_PANEL_VERSION_GAP f32 shell.about-panel.version-gap
ABOUT_PANEL_COPYRIGHT_GAP f32 shell.about-panel.copyright-gap
ABOUT_PANEL_COPYRIGHT_LINE_GAP f32 shell.about-panel.copyright-line-gap
ACCESSIBILITY_SHORTCUTS_WIDTH u32 shell.accessibility-shortcuts.width
ACCESSIBILITY_SHORTCUTS_HEIGHT u32 shell.accessibility-shortcuts.height
ACCESSIBILITY_SHORTCUTS_PADDING f32 shell.accessibility-shortcuts.padding
FORCE_QUIT_WIDTH u32 shell.force-quit.width
FORCE_QUIT_HEIGHT u32 shell.force-quit.height
FORCE_QUIT_PADDING f32 shell.force-quit.padding
FORCE_QUIT_GAP f32 shell.force-quit.gap
FORCE_QUIT_ROW_HEIGHT f32 shell.force-quit.row-height
FORCE_QUIT_ICON f32 shell.force-quit.icon
PRINT_CENTER_WIDTH u32 shell.print-center.width
PRINT_CENTER_HEIGHT u32 shell.print-center.height
PRINT_CENTER_MIN_WIDTH u32 shell.print-center.min-width
PRINT_CENTER_MIN_HEIGHT u32 shell.print-center.min-height
PRINT_CENTER_DOCUMENT f32 shell.print-center.document
PRINT_CENTER_STATUS f32 shell.print-center.status
PRINT_WIDTH u32 shell.print.width
PRINT_HEIGHT u32 shell.print.height
PRINT_SIDEBAR_WIDTH f32 shell.print.sidebar-width
PRINT_SIDEBAR_INSET f32 shell.print.sidebar-inset
PRINT_SIDEBAR_RADIUS f32 shell.print.sidebar-radius
PRINT_PAGE_WIDTH f32 shell.print.page-width
PRINT_PAGE_GAP f32 shell.print.page-gap
PRINT_PAPER Rgba shell.print.paper
PRINT_PAPER_EDGE f32 shell.print.paper-edge
PRINT_PAPER_SHADOW Rgba shell.print.paper-shadow
PRINT_CAPSULE_HEIGHT f32 shell.print.capsule-height
PRINT_CAPSULE_PADDING f32 shell.print.capsule-padding
PRINT_CAPSULE_GAP f32 shell.print.capsule-gap
PRINT_CAPSULE_BOTTOM f32 shell.print.capsule-bottom
PRINT_CAPSULE_OPACITY f32 shell.print.capsule-opacity
PRINT_BORDER_INK Rgba shell.print.border-ink
PRINT_BORDER_FINE f32 shell.print.border-fine
PRINT_BORDER_NORMAL f32 shell.print.border-normal
PRINT_BORDER_GAP f32 shell.print.border-gap
PRINT_FORM_MARGIN f32 shell.print.form-margin
PRINT_PINNED_HEIGHT f32 shell.print.pinned-height
PRINT_PAGES_GAP f32 shell.print.pages-gap
PRINT_NUMBER_WIDTH f32 shell.print.number-width
PRINT_BAR_PADDING_X f32 shell.print.bar-padding-x
PRINT_BAR_PADDING_Y f32 shell.print.bar-padding-y
PRINT_PRESET_SHEET_WIDTH f32 shell.print.preset-sheet-width
SWITCHER_ICON f32 shell.switcher.icon
SWITCHER_CELL_PADDING f32 shell.switcher.cell-padding
SWITCHER_PADDING f32 shell.switcher.padding
SWITCHER_MARGIN f32 shell.switcher.margin
SWITCHER_RADIUS f32 shell.switcher.radius
SWITCHER_SELECTION_RADIUS f32 shell.switcher.selection-radius
SWITCHER_NAME_HEIGHT f32 shell.switcher.name-height
SWITCHER_DELAY_MS u64 shell.switcher.delay-ms
INDICATOR_WIDTH f32 shell.indicator.width
INDICATOR_HEIGHT f32 shell.indicator.height
INDICATOR_RADIUS f32 shell.indicator.radius
INDICATOR_TOP f32 shell.indicator.top
INDICATOR_MARGIN f32 shell.indicator.margin
INDICATOR_PADDING_START f32 shell.indicator.padding-start
INDICATOR_PADDING_END f32 shell.indicator.padding-end
INDICATOR_GAP f32 shell.indicator.gap
INDICATOR_SYMBOL f32 shell.indicator.symbol
INDICATOR_SUN f32 shell.indicator.sun
INDICATOR_BAR f32 shell.indicator.bar
INDICATOR_SEGMENT_GAP f32 shell.indicator.segment-gap
INDICATOR_UNLIT f32 shell.indicator.unlit
INDICATOR_INK_DARK Rgba shell.indicator.ink-dark
INDICATOR_STAY_MS u64 shell.indicator.stay-ms
SCREENSHOT_BAR_HEIGHT f32 shell.screenshot.bar-height
SCREENSHOT_BAR_RADIUS f32 shell.screenshot.bar-radius
SCREENSHOT_BAR_LEADING f32 shell.screenshot.bar-leading
SCREENSHOT_BAR_TRAILING f32 shell.screenshot.bar-trailing
SCREENSHOT_BAR_BOTTOM f32 shell.screenshot.bar-bottom
SCREENSHOT_CLOSE f32 shell.screenshot.close
SCREENSHOT_CLOSE_GAP f32 shell.screenshot.close-gap
SCREENSHOT_TOOL_WIDTH f32 shell.screenshot.tool-width
SCREENSHOT_TOOL_HEIGHT f32 shell.screenshot.tool-height
SCREENSHOT_TOOL_RADIUS f32 shell.screenshot.tool-radius
SCREENSHOT_TOOL_GLYPH f32 shell.screenshot.tool-glyph
SCREENSHOT_GAP f32 shell.screenshot.gap
SCREENSHOT_RULE_GAP f32 shell.screenshot.rule-gap
SCREENSHOT_RULE_HEIGHT f32 shell.screenshot.rule-height
SCREENSHOT_RECORD_GAP f32 shell.screenshot.record-gap
SCREENSHOT_OPTIONS_GAP f32 shell.screenshot.options-gap
SCREENSHOT_CHEVRON f32 shell.screenshot.chevron
SCREENSHOT_MODE_MS u64 shell.screenshot.mode-ms
SCREENSHOT_HANDLE f32 shell.screenshot.handle
SCREENSHOT_HANDLE_REACH f32 shell.screenshot.handle-reach
SCREENSHOT_DASH f32 shell.screenshot.dash
SCREENSHOT_WINDOW_TINT f32 shell.screenshot.window-tint
SCREENSHOT_THUMBNAIL_WIDTH f32 shell.screenshot.thumbnail-width
SCREENSHOT_THUMBNAIL_BORDER f32 shell.screenshot.thumbnail-border
SCREENSHOT_THUMBNAIL_MARGIN f32 shell.screenshot.thumbnail-margin
SCREENSHOT_THUMBNAIL_BOTTOM f32 shell.screenshot.thumbnail-bottom
SCREENSHOT_THUMBNAIL_RADIUS f32 shell.screenshot.thumbnail-radius
SCREENSHOT_THUMBNAIL_SHADOW_BLUR f32 shell.screenshot.thumbnail-shadow-blur
SCREENSHOT_THUMBNAIL_SHADOW_Y f32 shell.screenshot.thumbnail-shadow-y
SCREENSHOT_THUMBNAIL_MS u64 shell.screenshot.thumbnail-ms
SCREENSHOT_THUMBNAIL_FADE_MS u64 shell.screenshot.thumbnail-fade-ms
SCREENSHOT_THUMBNAIL_LEAVE_MS u64 shell.screenshot.thumbnail-leave-ms
SCREENSHOT_THUMBNAIL_DRAG_SCALE f32 shell.screenshot.thumbnail-drag-scale
GREETINGS_WIDTH f32 shell.greetings.width
GREETINGS_HEIGHT f32 shell.greetings.height
GREETINGS_RADIUS f32 shell.greetings.radius
GREETINGS_SYMBOL f32 shell.greetings.symbol
GREETINGS_SYMBOL_TOP f32 shell.greetings.symbol-top
GREETINGS_TITLE_GAP f32 shell.greetings.title-gap
GREETINGS_CONTENT_GAP f32 shell.greetings.content-gap
GREETINGS_LIST_WIDTH f32 shell.greetings.list-width
GREETINGS_LIST_HEIGHT f32 shell.greetings.list-height
GREETINGS_NEXT_INSET f32 shell.greetings.next-inset
GREETINGS_BUTTON_HEIGHT f32 shell.greetings.button-height
GREETINGS_BUTTON_WIDTH f32 shell.greetings.button-width
GREETINGS_BUTTON_GAP f32 shell.greetings.button-gap
GREETINGS_COLUMN_TITLE_TOP f32 shell.greetings.column-title-top
GREETINGS_TERMS_HEIGHT f32 shell.greetings.terms-height
GREETINGS_TERMS_INDENT f32 shell.greetings.terms-indent
GREETINGS_START_BOTTOM f32 shell.greetings.start-bottom
GREETINGS_START_HEIGHT f32 shell.greetings.start-height
GREETINGS_START_PADDING_X f32 shell.greetings.start-padding-x
GREETINGS_TUBE_BLUR f32 shell.greetings.tube-blur
GREETINGS_TUBE_GLOW f32 shell.greetings.tube-glow
GREETINGS_TUBE_SHADE f32 shell.greetings.tube-shade
GREETINGS_TUBE_REACH f32 shell.greetings.tube-reach
GREETINGS_TUBE_LINE f32 shell.greetings.tube-line
GREETINGS_TUBE_LIGHT [f32;2] shell.greetings.tube-light
GREETINGS_TUBE_BEND f32 shell.greetings.tube-bend
GREETINGS_TUBE_GAIN f32 shell.greetings.tube-gain
GREETINGS_TUBE_LIFT f32 shell.greetings.tube-lift
GREETINGS_START_WEIGHT u16 shell.greetings.start-weight
GREETINGS_START_INK Rgba shell.greetings.start-ink
GREETINGS_SYMBOL_INK Rgba shell.greetings.symbol-ink
GREETINGS_THUMBNAIL_WIDTH f32 shell.greetings.thumbnail-width
GREETINGS_THUMBNAIL_HEIGHT f32 shell.greetings.thumbnail-height
GREETINGS_THUMBNAIL_WINDOW [f32;2] shell.greetings.thumbnail-window
GREETINGS_THUMBNAIL_WINDOW_TOP f32 shell.greetings.thumbnail-window-top
GREETINGS_THUMBNAIL_DOCK [f32;2] shell.greetings.thumbnail-dock
GREETINGS_THUMBNAIL_DOCK_GAP f32 shell.greetings.thumbnail-dock-gap
GREETINGS_THUMBNAIL_HALF_INSET f32 shell.greetings.thumbnail-half-inset
GREETINGS_ACCESS_TILE f32 shell.greetings.access-tile
GREETINGS_ACCESS_TILE_GAP f32 shell.greetings.access-tile-gap
GREETINGS_ACCESS_TILE_RADIUS f32 shell.greetings.access-tile-radius
GREETINGS_ACCESS_TILE_SHADOW Rgba shell.greetings.access-tile-shadow
GREETINGS_ACCESS_TILE_SHADOW_BLUR f32 shell.greetings.access-tile-shadow-blur
GREETINGS_ACCESS_TILE_SYMBOL f32 shell.greetings.access-tile-symbol
GREETINGS_ACCESS_TILE_SYMBOL_TOP f32 shell.greetings.access-tile-symbol-top
GREETINGS_ACCESS_TILE_LABEL_GAP f32 shell.greetings.access-tile-label-gap
GREETINGS_ACCESS_TILE_FONT Font shell.greetings.access-tile-font
GREETINGS_THUMBNAIL_GAP f32 shell.greetings.thumbnail-gap
GREETINGS_THUMBNAIL_TOP f32 shell.greetings.thumbnail-top
GREETINGS_THUMBNAIL_CAPTION_GAP f32 shell.greetings.thumbnail-caption-gap
GREETINGS_THUMBNAIL_SIDEBAR f32 shell.greetings.thumbnail-sidebar
GREETINGS_THUMBNAIL_WINDOW_RADIUS f32 shell.greetings.thumbnail-window-radius
GREETINGS_THUMBNAIL_LIGHT f32 shell.greetings.thumbnail-light
GREETINGS_THUMBNAIL_LIGHT_PITCH f32 shell.greetings.thumbnail-light-pitch
GREETINGS_THUMBNAIL_LIGHT_INSET [f32;2] shell.greetings.thumbnail-light-inset
GREETINGS_THUMBNAIL_ROW [f32;2] shell.greetings.thumbnail-row
GREETINGS_THUMBNAIL_ROW_INSET [f32;2] shell.greetings.thumbnail-row-inset
GREETINGS_THUMBNAIL_DOCK_RADIUS f32 shell.greetings.thumbnail-dock-radius
GREETINGS_THUMBNAIL_DOCK_INSET f32 shell.greetings.thumbnail-dock-inset
GREETINGS_THUMBNAIL_ICON f32 shell.greetings.thumbnail-icon
GREETINGS_THUMBNAIL_ICON_PITCH f32 shell.greetings.thumbnail-icon-pitch
GREETINGS_THUMBNAIL_SEPARATOR_PITCH f32 shell.greetings.thumbnail-separator-pitch
GREETINGS_THUMBNAIL_ICON_RADIUS f32 shell.greetings.thumbnail-icon-radius
GREETINGS_THUMBNAIL_CLOSE Rgba shell.greetings.thumbnail-close
GREETINGS_THUMBNAIL_MINIMIZE Rgba shell.greetings.thumbnail-minimize
GREETINGS_THUMBNAIL_ZOOM Rgba shell.greetings.thumbnail-zoom
GREETINGS_THUMBNAIL_LIGHT_CONTENT Rgba shell.greetings.thumbnail-light-content
GREETINGS_THUMBNAIL_LIGHT_SIDEBAR Rgba shell.greetings.thumbnail-light-sidebar
GREETINGS_THUMBNAIL_LIGHT_ROW Rgba shell.greetings.thumbnail-light-row
GREETINGS_THUMBNAIL_LIGHT_DOCK Rgba shell.greetings.thumbnail-light-dock
GREETINGS_THUMBNAIL_LIGHT_ICON Rgba shell.greetings.thumbnail-light-icon
GREETINGS_THUMBNAIL_DARK_CONTENT Rgba shell.greetings.thumbnail-dark-content
GREETINGS_THUMBNAIL_DARK_SIDEBAR Rgba shell.greetings.thumbnail-dark-sidebar
GREETINGS_THUMBNAIL_DARK_ROW Rgba shell.greetings.thumbnail-dark-row
GREETINGS_THUMBNAIL_DARK_DOCK Rgba shell.greetings.thumbnail-dark-dock
GREETINGS_THUMBNAIL_DARK_ICON Rgba shell.greetings.thumbnail-dark-icon
GREETINGS_TIME_ZONE_LIST_HEIGHT f32 shell.greetings.time-zone-list-height
GREETINGS_TIME_ZONE_WIDTH f32 shell.greetings.time-zone-width
GREETINGS_GLASS_PREVIEW_HEIGHT f32 shell.greetings.glass-preview-height
GREETINGS_GLASS_RADIUS f32 shell.greetings.glass-radius
GREETINGS_GLASS_GROUPS [f32;3] shell.greetings.glass-groups
GREETINGS_GLASS_INSET f32 shell.greetings.glass-inset
GREETINGS_GLASS_SLIDER_GAP f32 shell.greetings.glass-slider-gap
GREETINGS_GLASS_SLIDER_WIDTH f32 shell.greetings.glass-slider-width
GREETINGS_GLASS_TRACK f32 shell.greetings.glass-track
GREETINGS_GLASS_TRACK_OPACITY f32 shell.greetings.glass-track-opacity
GREETINGS_GLASS_PHOTO_SCALE f32 shell.greetings.glass-photo-scale
GREETINGS_GLASS_PHOTO_HEIGHT f32 shell.greetings.glass-photo-height
GREETINGS_GLASS_FOOTER Rgba shell.greetings.glass-footer
GREETINGS_GLASS_FOOTER_TOP f32 shell.greetings.glass-footer-top
GREETINGS_GLASS_FOOTER_INSET f32 shell.greetings.glass-footer-inset
GREETINGS_GLASS_BAR f32 shell.greetings.glass-bar
GREETINGS_GLASS_ICON f32 shell.greetings.glass-icon
GREETINGS_BACK_CHEVRON f32 shell.greetings.back-chevron
GREETINGS_COLUMN_WIDTH f32 shell.greetings.column-width
GREETINGS_COLUMN_SYMBOL f32 shell.greetings.column-symbol
GREETINGS_COLUMN_SYMBOL_TOP f32 shell.greetings.column-symbol-top
GREETINGS_COLUMN_TITLE_GAP f32 shell.greetings.column-title-gap
GREETINGS_ADDRESS_SPACING f32 shell.greetings.address-spacing
GREETINGS_AGE_SYMBOL f32 shell.greetings.age-symbol
GREETINGS_AGE_ROW_HEIGHT f32 shell.greetings.age-row-height
GREETINGS_AGE_ROW_GAP f32 shell.greetings.age-row-gap
GREETINGS_AGE_ROW_RADIUS f32 shell.greetings.age-row-radius
GREETINGS_AGE_ROW_LEAD f32 shell.greetings.age-row-lead
GREETINGS_AGE_ROW_SYMBOL f32 shell.greetings.age-row-symbol
GREETINGS_AGE_ROW_CHEVRON f32 shell.greetings.age-row-chevron
GREETINGS_AGE_ROW_CHEVRON_INSET f32 shell.greetings.age-row-chevron-inset
GREETINGS_ACCOUNT_FACES_TOP f32 shell.greetings.account-faces-top
GREETINGS_ACCOUNT_FIELDS_TOP f32 shell.greetings.account-fields-top
GREETINGS_ACCOUNT_FIELD_WIDTH f32 shell.greetings.account-field-width
GREETINGS_ACCOUNT_FIELD_HEIGHT f32 shell.greetings.account-field-height
GREETINGS_ACCOUNT_FIELD_GAP f32 shell.greetings.account-field-gap
GREETINGS_ACCOUNT_FIELD_NOTE_GAP f32 shell.greetings.account-field-note-gap
GREETINGS_ACCOUNT_PASSWORDS_TOP f32 shell.greetings.account-passwords-top
GREETINGS_ACCOUNT_PASSWORDS_GAP f32 shell.greetings.account-passwords-gap
GREETINGS_WIFI_LIST_HEIGHT f32 shell.greetings.wifi-list-height
GREETINGS_WIFI_ROW_HEIGHT f32 shell.greetings.wifi-row-height
GREETINGS_WIFI_SYMBOL f32 shell.greetings.wifi-symbol
GREETINGS_WIFI_SHEET_GAP f32 shell.greetings.wifi-sheet-gap
GREETINGS_WIFI_LABEL_WIDTH f32 shell.greetings.wifi-label-width
GREETINGS_WIFI_FIELD_WIDTH f32 shell.greetings.wifi-field-width
GREETINGS_ARROW f32 shell.greetings.arrow
GREETINGS_ARROW_INSET f32 shell.greetings.arrow-inset
GREETINGS_ARROW_BOTTOM f32 shell.greetings.arrow-bottom
GREETINGS_HELLO_X_HEIGHT f32 shell.greetings.hello-x-height
GREETINGS_HELLO_LINE_WIDTH f32 shell.greetings.hello-line-width
GREETINGS_HELLO_LOWER f32 shell.greetings.hello-lower
GREETINGS_WELCOME_LOWER f32 shell.greetings.welcome-lower
GREETINGS_HELLO_WORD_MS u64 shell.greetings.hello-word-ms
GREETINGS_HELLO_WRITE_MS u64 shell.greetings.hello-write-ms
GREETINGS_HELLO_CHANGE_MS u64 shell.greetings.hello-change-ms
GREETINGS_HELLO_FADE_MS u64 shell.greetings.hello-fade-ms
GREETINGS_HELLO_LABEL_LEAD_MS u64 shell.greetings.hello-label-lead-ms
GREETINGS_HELLO_ZOOM f32 shell.greetings.hello-zoom
GREETINGS_HELLO_ZOOM_MS u64 shell.greetings.hello-zoom-ms
GREETINGS_WELCOME_X_HEIGHT f32 shell.greetings.welcome-x-height
GREETINGS_WELCOME_LINE_WIDTH f32 shell.greetings.welcome-line-width
GREETINGS_WELCOME_LINE_GAP f32 shell.greetings.welcome-line-gap
SHELL_BG_LIGHT Rgba shell.background.light
SHELL_BG_DARK Rgba shell.background.dark
FLUID_INK_LAGOON [f32;9] fluid-ink.lagoon
FLUID_INK_EMBER [f32;9] fluid-ink.ember
FLUID_INK_ORCHARD [f32;9] fluid-ink.orchard
FLUID_INK_DUSK [f32;9] fluid-ink.dusk
FLUID_INK_SEVEN_TO_THREE [f32;18] fluid-ink.seven-to-three
FLUID_INK_SEVEN_TO_THREE_PAPER [f32;18] fluid-ink.seven-to-three-paper
FLUID_INK_SEVEN_TO_THREE_NIGHT [f32;3] fluid-ink.seven-to-three-night
FLUID_INK_NANAMI [f32;18] fluid-ink.nanami
FLUID_INK_NANAMI_PAPER [f32;18] fluid-ink.nanami-paper
FLUID_INK_NANAMI_NIGHT [f32;3] fluid-ink.nanami-night
FLUID_INK_BLACK_FLASH [f32;18] fluid-ink.black-flash
FLUID_INK_BLACK_FLASH_PAPER [f32;18] fluid-ink.black-flash-paper
FLUID_INK_BLACK_FLASH_NIGHT [f32;3] fluid-ink.black-flash-night
FLUID_INK_WARM_PAPER [f32;3] fluid-ink.warm-paper
FLUID_INK_PAPER [f32;3] fluid-ink.paper
FLUID_INK_NIGHT [f32;3] fluid-ink.night
FLUID_INK_NIGHT_EDGE [f32;3] fluid-ink.night-edge
SOLAR_SYSTEM_ORBITS [f32;27] solar-system.orbits
SOLAR_SYSTEM_BONE [f32;6] solar-system.bone
SOLAR_SYSTEM_EMBER [f32;6] solar-system.ember
SOLAR_SYSTEM_HARBOR [f32;6] solar-system.harbor
SOLAR_SYSTEM_PHOSPHOR [f32;6] solar-system.phosphor
SOLAR_SYSTEM_NAME_FONT Font solar-system.name-font
SOLAR_SYSTEM_COUNTER_FONT Font solar-system.counter-font
SOLAR_SYSTEM_NAME_INK Rgba solar-system.name-ink
SOLAR_SYSTEM_MARK_INK Rgba solar-system.mark-ink
SHADER_THUMBNAIL [f32;3] shader-thumbnail
SNOW_WHITE [f32;3] snow.white
SNOW_SHADE [f32;3] snow.shade
";

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let source = manifest.join("tokens.json");
    println!("cargo:rerun-if-changed={}", source.display());
    let text = fs::read_to_string(&source).expect("design: cannot read tokens.json");
    let root: Value = serde_json::from_str(&text).expect("design: tokens.json is not JSON");
    let mut out = String::from("// @generated by build.rs from tokens.json. Do not edit.\n\n");
    for line in CONSTANTS.lines().filter(|line| !line.is_empty()) {
        let [name, ty, path] = line.split(' ').collect::<Vec<_>>()[..] else {
            panic!("design: bad table line `{line}`");
        };
        let value = path
            .split('.')
            .try_fold(&root, |value, part| value.get(part))
            .unwrap_or_else(|| panic!("design: missing `{path}` in tokens.json"));
        out.push_str(&format!(
            "pub const {name}: {ty} = {};\n\n",
            literal(ty, value)
        ));
    }
    for (name, key) in SHELL_PALETTES {
        let palette = root
            .pointer(&format!("/shell/palette/{key}"))
            .unwrap_or_else(|| panic!("design: missing `shell.palette.{key}` in tokens.json"));
        let fields: Vec<String> = SHELL_FIELDS
            .iter()
            .map(|field| {
                let color = palette
                    .get(*field)
                    .and_then(Value::as_str)
                    .unwrap_or_else(|| panic!("design: missing `{field}` of `{key}`"));
                format!("{field}: {}", rgba(color))
            })
            .collect();
        out.push_str(&format!(
            "pub const {name}: ShellPalette = ShellPalette {{ {} }};\n\n",
            fields.join(", ")
        ));
    }
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out_dir.join("tokens.rs"), out).expect("write tokens.rs");
}

fn literal(ty: &str, value: &Value) -> String {
    let number = |key: &str| {
        value[key]
            .as_f64()
            .unwrap_or_else(|| panic!("design: `{key}` of {value}"))
    };
    match ty {
        "f32" | "f64" => float(value.as_f64().expect("design: a number")),
        "u16" | "u32" | "u64" | "i32" | "usize" => {
            (value.as_f64().expect("design: a number") as i64).to_string()
        }
        "Rgba" => rgba(value.as_str().expect("design: colors are strings")),
        "Font" => format!(
            "Font {{ family: {:?}, size: {}, line_height: {}, line_pitch: {}, glyph_lift: {}, weight: {} }}",
            value["family"].as_str().expect("design: font family"),
            number("size") as i64,
            number("line-height") as i64,
            number("line-pitch") as i64,
            number("glyph-lift") as i64,
            number("weight") as i64,
        ),
        "BoxShadow" => format!(
            "BoxShadow {{ sigma: {}, y_offset: {}, opacity: {} }}",
            float(number("sigma")),
            float(number("y-offset")),
            float(number("opacity")),
        ),
        _ if ty.starts_with('[') => {
            let (item_type, _) = ty[1..].rsplit_once(';').expect("design: a length");
            let items: Vec<String> = value
                .as_array()
                .expect("design: a list")
                .iter()
                .map(|item| literal(item_type, item))
                .collect();
            format!("[{}]", items.join(", "))
        }
        _ => panic!("design: no literal for type `{ty}`"),
    }
}

fn float(value: f64) -> String {
    let text = value.to_string();
    if text.contains(['.', 'e', 'E']) {
        text
    } else {
        format!("{text}.0")
    }
}

fn rgba(text: &str) -> String {
    let channel = |index: usize| {
        text.get(index + 1..index + 3)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
            .unwrap_or_else(|| panic!("design: invalid color `{text}`"))
    };
    let (r, g, b) = (channel(0), channel(2), channel(4));
    match text.len() {
        7 => format!("Rgba::rgb8(0x{r:02x}, 0x{g:02x}, 0x{b:02x})"),
        9 => format!(
            "Rgba::rgba8(0x{r:02x}, 0x{g:02x}, 0x{b:02x}, {:.6})",
            f64::from(channel(6)) / 255.0
        ),
        _ => panic!("design: invalid color `{text}`"),
    }
}
