use std::borrow::Cow;
use std::io;

use bk::app::use_watched;
use bk::indicator::CapacityIndicator;
use bk::patterns::settings::{PageLink, Pane};
use bk::prelude::*;
use bk::views::table::Table;
use ctdesign::{SETTINGS, TABLE};
use cursetools::bus::{Feed, Live};
use cursetools::sound::{self, DEFAULT_SOURCE, DeviceType, Devices, Output, SINK, SOURCE};
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use malaysia_config::{Sound, domain_path, unset};

use crate::controls::{
    RED, StoredSwitch, between_symbols, embedded, keep, pane_form, saved, symbol, trailing,
    unavailable, use_synced,
};
use crate::localize::tr;
use crate::sound_enhancements;

const DOMAIN: &str = "sound";
const EFFECTS_OUTPUT: &str = "effects-output";
const VOLUME_MARKS: usize = 7;
const BALANCE_REACH: f32 = 10.0;
const LEVEL_SEGMENTS: u32 = 15;

pub fn pane(devices: Live<Devices>) -> Pane {
    [
        tr!("sound-effects"),
        tr!("alert-sound"),
        tr!("alert-volume"),
        tr!("output-input"),
        tr!("output-volume"),
        tr!("input-volume"),
    ]
    .into_iter()
    .fold(
        Pane::new(
            DOMAIN,
            tr!("sound"),
            Symbol::SpeakerWave,
            RED,
            pane_form(SoundSettings { devices }),
        ),
        Pane::topic,
    )
    .page(sound_enhancements::page(devices))
}

fn alert_label(name: &str) -> Cow<'static, str> {
    match name {
        "bell" => tr!("alert-bell").into(),
        "complete" => tr!("alert-complete").into(),
        "dialog-error" => tr!("alert-dialog-error").into(),
        "dialog-information" => tr!("alert-dialog-information").into(),
        "dialog-warning" => tr!("alert-dialog-warning").into(),
        "message" => tr!("alert-message").into(),
        "message-new-instant" => tr!("alert-message-new-instant").into(),
        "window-attention" => tr!("alert-window-attention").into(),
        "window-question" => tr!("alert-window-question").into(),
        _ => name.to_owned().into(),
    }
}

pub fn type_label(device_type: DeviceType) -> &'static str {
    match device_type {
        DeviceType::BuiltIn => tr!("device-built-in"),
        DeviceType::Usb => tr!("device-usb"),
        DeviceType::Bluetooth => tr!("device-bluetooth"),
        DeviceType::Hdmi => tr!("device-hdmi"),
        DeviceType::Virtual => tr!("device-virtual"),
    }
}

pub fn off_the_ui_thread(change: impl FnOnce() + Send + 'static) -> io::Result<()> {
    std::thread::spawn(change);
    Ok(())
}

#[derive(PartialEq)]
struct SoundSettings {
    devices: Live<Devices>,
}

impl Component for SoundSettings {
    fn render(&self) -> impl IntoElement {
        let live = self.devices;
        use_hook(move || live.start(sound::watch_devices));
        let settings = use_watched(|| vec![domain_path(DOMAIN)], Sound::load);
        let alerts = use_hook(sound::alert_sounds);
        let side = use_state(|| 0usize);
        let Devices { outputs, inputs } = match live.feed.read().clone() {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("sound-unavailable")).into_element(),
            Feed::Ready(devices) => devices,
        };
        let settings = settings.read().clone();
        let switch = |key: &'static str, label: &'static str, on: bool| {
            Row::new(label).control(StoredSwitch {
                domain: DOMAIN,
                key,
                label,
                on,
            })
        };
        let effects = Section::titled(tr!("sound-effects"))
            .row(Row::new(tr!("alert-sound")).control(AlertSound {
                installed: alerts,
                chosen: settings.alert_sound,
            }))
            .row(Row::new(tr!("effects-output")).control(EffectsOutput {
                outputs: outputs.clone(),
                chosen: settings.effects_output,
            }))
            .row(Row::new(tr!("alert-volume")).control(AlertVolume {
                level: settings.alert_volume,
            }))
            .row(switch(
                "interface-sounds",
                tr!("interface-sounds"),
                settings.interface_sounds,
            ))
            .row(switch(
                "volume-feedback",
                tr!("volume-feedback"),
                settings.volume_feedback,
            ));
        let input = *side.read() == 1;
        let (kind, devices, none_found) = match input {
            false => (SINK, outputs, tr!("no-output-devices")),
            true => (SOURCE, inputs, tr!("no-input-devices")),
        };
        let current = devices.iter().find(|device| device.current).cloned();
        let sides = rect().width(Size::fill()).padding(SPACE_2).child(
            SegmentedControl::new(tr!("output-input"), side)
                .segment(tr!("output"))
                .segment(tr!("input"))
                .style(|style| SegmentedControlStyle {
                    equal_segments: true,
                    ..style
                })
                .width(Size::fill()),
        );
        let listed = Section::titled(tr!("output-input"));
        let listed = match devices.is_empty() {
            true => listed.illustration(sides).row(Row::new(none_found)),
            false => listed.illustration(
                VStack::new()
                    .width(Size::fill())
                    .child(sides)
                    .child(DeviceTable { kind, devices }),
            ),
        };
        let controls = match (current, input) {
            (Some(device), false) => {
                let section =
                    Section::new().row(Row::new(tr!("output-volume")).control(OutputVolume {
                        level: device.level,
                        muted: device.muted,
                    }));
                Some(match device.balance {
                    Some(balance) => {
                        section.row(Row::new(tr!("balance")).control(Balance { balance }))
                    }
                    None => section,
                })
            }
            (Some(device), true) => Some(
                Section::new()
                    .row(Row::new(tr!("input-volume")).control(InputVolume {
                        level: device.level,
                    }))
                    .row(Row::new(tr!("input-level")).control(InputLevel)),
            ),
            (None, _) => None,
        };
        let form = Form::new().section(effects).section(listed);
        let form = match controls {
            Some(controls) => form.section(controls),
            None => form,
        };
        let state = match settings.enhancements.enabled {
            true => tr!(
                "sound-enhancements-on",
                preset = sound_enhancements::preset_label(settings.enhancements.preset)
            ),
            false => tr!("off").to_owned(),
        };
        let link = PageLink::current();
        let open = Button::new(state.clone())
            .label(move || {
                trailing(vec![
                    Text::new(state.clone())
                        .foreground_style(ShapeStyle::Role(Role::SecondaryLabel))
                        .into_element(),
                    symbol(Symbol::ChevronRight).font(CAPTION).into_element(),
                ])
            })
            .style(ButtonStyle::plain)
            .on_press(move |_| {
                if let Some(link) = link {
                    link.open(sound_enhancements::ID);
                }
            });
        let enhancements = Row::new(tr!("sound-enhancements"))
            .symbol(Symbol::Waveform, RED)
            .detail(tr!("sound-enhancements-summary"))
            .control(open);
        embedded(form.section(Section::new().row(enhancements))).into_element()
    }
}

#[derive(PartialEq)]
struct AlertSound {
    installed: Vec<String>,
    chosen: String,
}

impl Component for AlertSound {
    fn render(&self) -> impl IntoElement {
        let mut names = self.installed.clone();
        if !names.contains(&self.chosen) {
            names.push(self.chosen.clone());
        }
        let labels: Vec<Cow<'static, str>> = names.iter().map(|name| alert_label(name)).collect();
        let chosen = names
            .iter()
            .position(|name| *name == self.chosen)
            .unwrap_or_default();
        let selection = use_synced(chosen, move |chosen: usize| {
            keep(DOMAIN, "alert-sound", names[chosen].clone())?;
            sound::play_alert();
            Ok(())
        });
        let popup = labels.into_iter().fold(
            PopUpButton::new(tr!("alert-sound"), selection),
            PopUpButton::item,
        );
        let play = IconButton::new(Symbol::PlayCircle, tr!("alert-sound-play"))
            .style(|style| IconButtonStyle {
                size: (SETTINGS.form_more, SETTINGS.form_more),
                icon_size: SETTINGS.form_more,
                ..style
            })
            .on_press(|_| sound::play_alert());
        trailing(vec![popup.into_element(), play.into_element()])
    }
}

#[derive(PartialEq)]
struct EffectsOutput {
    outputs: Vec<Output>,
    chosen: Option<String>,
}

impl Component for EffectsOutput {
    fn render(&self) -> impl IntoElement {
        let names: Vec<String> = self
            .outputs
            .iter()
            .map(|output| output.name.clone())
            .collect();
        let chosen = names
            .iter()
            .position(|name| Some(name) == self.chosen.as_ref())
            .map_or(0, |output| output + 1);
        let selection = use_synced(chosen, move |chosen: usize| match chosen.checked_sub(1) {
            Some(output) => keep(DOMAIN, EFFECTS_OUTPUT, names[output].clone()),
            None => saved(EFFECTS_OUTPUT, unset(DOMAIN, EFFECTS_OUTPUT)),
        });
        self.outputs.iter().fold(
            PopUpButton::new(tr!("effects-output"), selection).item(tr!("effects-output-selected")),
            |popup, output| popup.item(output.label.clone()),
        )
    }
}

fn volume_slider(label: &'static str, level: State<f32>) -> Slider {
    Slider::new(label, level).number_of_tick_marks(VOLUME_MARKS)
}

fn between_speakers(slider: Slider) -> impl IntoElement {
    between_symbols(Symbol::SpeakerWave1, slider, Symbol::SpeakerWave)
}

#[derive(PartialEq)]
struct AlertVolume {
    level: f32,
}

impl Component for AlertVolume {
    fn render(&self) -> impl IntoElement {
        let level = use_synced(self.level, |level: f32| {
            keep(DOMAIN, "alert-volume", f64::from(level))?;
            sound::play_alert();
            Ok(())
        });
        between_speakers(volume_slider(tr!("alert-volume"), level).continuous(false))
    }
}

#[derive(PartialEq)]
struct DeviceTable {
    kind: &'static str,
    devices: Vec<Output>,
}

impl Component for DeviceTable {
    fn render_key(&self) -> DiffKey {
        DiffKey::from(&self.kind)
    }

    fn render(&self) -> impl IntoElement {
        let kind = self.kind;
        let devices = self.devices.clone();
        let current: Vec<usize> = devices
            .iter()
            .position(|device| device.current)
            .into_iter()
            .collect();
        let selection = use_synced(current, move |chosen: Vec<usize>| match chosen[..] {
            [row] if row < devices.len() => {
                sound::set_default(kind, devices[row].name.clone());
                Ok(())
            }
            _ => Err(io::ErrorKind::InvalidInput.into()),
        });
        let rows: Vec<Vec<String>> = self
            .devices
            .iter()
            .map(|device| {
                vec![
                    device.label.clone(),
                    type_label(device.device_type).to_owned(),
                ]
            })
            .collect();
        let height = TABLE.header_height + rows.len() as f32 * TABLE.row_height;
        rect().width(Size::fill()).height(Size::px(height)).child(
            Table::new(
                tr!("output-input"),
                [tr!("device-name"), tr!("device-type")],
            )
            .rows(rows)
            .selection(selection)
            .scroll_bar(false)
            .style(|_| TableStyle {
                background: StateValue::new(ShapeStyle::Clear),
                ..TableStyle::full_width()
            }),
        )
    }
}

#[derive(PartialEq)]
struct OutputVolume {
    level: f32,
    muted: bool,
}

impl Component for OutputVolume {
    fn render(&self) -> impl IntoElement {
        let level = use_synced(self.level, |level: f32| {
            sound::set_level(level);
            Ok(())
        });
        let muted = use_synced(self.muted, |muted: bool| {
            off_the_ui_thread(move || sound::set_muted(muted))
        });
        VStack::new()
            .cross_align(Alignment::End)
            .spacing(SPACE_2)
            .child(between_speakers(volume_slider(tr!("output-volume"), level)))
            .child(Checkbox::new(tr!("mute"), muted))
    }
}

#[derive(PartialEq)]
struct Balance {
    balance: f32,
}

impl Component for Balance {
    fn render(&self) -> impl IntoElement {
        let step = use_synced((self.balance + 1.0) * BALANCE_REACH, |step: f32| {
            off_the_ui_thread(move || _ = sound::set_balance(step / BALANCE_REACH - 1.0))
        });
        Slider::stepped(tr!("balance"), 2 * BALANCE_REACH as usize + 1, step)
            .number_of_tick_marks(3)
            .labels(&[tr!("balance-left"), tr!("balance-right")])
            .continuous(false)
    }
}

#[derive(PartialEq)]
struct InputVolume {
    level: f32,
}

impl Component for InputVolume {
    fn render(&self) -> impl IntoElement {
        let level = use_synced(self.level, |level: f32| {
            off_the_ui_thread(move || _ = sound::set_volume(SOURCE, DEFAULT_SOURCE, level))
        });
        let slider = volume_slider(tr!("input-volume"), level).continuous(false);
        between_symbols(Symbol::Mic, slider, Symbol::Mic)
    }
}

#[derive(PartialEq)]
struct InputLevel;

impl Component for InputLevel {
    fn render(&self) -> impl IntoElement {
        let mut level = use_state(|| 0.0f32);
        let meter = use_hook(|| {
            let (sender, mut levels) = unbounded();
            spawn(async move {
                while let Some(next) = levels.next().await {
                    level.set_if_modified(next);
                }
            });
            let meter = sound::meter(tr!("system-settings"), sender)
                .inspect_err(|error| eprintln!("the input level is not shown: {error}"));
            std::rc::Rc::new(std::cell::RefCell::new(meter.ok()))
        });
        use_drop(move || drop(meter.take()));
        rect()
            .width(Size::px(SETTINGS.strength.width as f32))
            .child(
                CapacityIndicator::new(tr!("input-level"), *level.read()).discrete(LEVEL_SEGMENTS),
            )
    }
}
