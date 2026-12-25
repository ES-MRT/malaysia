use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use ctdesign::SETTINGS;
use cursetools::bluez::{self, Bluetooth, Device};
use cursetools::bus::{Feed, Live, detach, report, run};
use zbus::zvariant::OwnedObjectPath;

use crate::controls::{
    BLUE, LiveSwitch, busy_header, embedded, pane_form, put_back, spinner, symbol, unavailable,
};
use crate::localize::tr;

pub fn pane(bluetooth: Live<Bluetooth>) -> Pane {
    Pane::new(
        "bluetooth",
        tr!("bluetooth"),
        Symbol::Bluetooth,
        BLUE,
        pane_form(Devices { bluetooth }),
    )
    .topic(tr!("my-devices"))
    .topic(tr!("nearby-devices"))
}

const ICONS: [(&str, Symbol); 5] = [
    ("input-keyboard", Symbol::Keyboard),
    ("audio", Symbol::SpeakerWave),
    ("phone", Symbol::Phone),
    ("computer", Symbol::DesktopComputer),
    ("input-gaming", Symbol::Keyboard),
];

fn device_symbol(icon: &str) -> Symbol {
    ICONS
        .iter()
        .find(|(prefix, _)| icon.starts_with(prefix))
        .map_or(Symbol::Bluetooth, |(_, glyph)| *glyph)
}

#[derive(PartialEq)]
struct Devices {
    bluetooth: Live<Bluetooth>,
}

impl Component for Devices {
    fn render(&self) -> impl IntoElement {
        let live = self.bluetooth;
        use_hook(move || live.start(bluez::watch));
        let mut discovering_on = use_state(|| None::<String>);
        use_drop(move || {
            if let Some(adapter) = discovering_on.peek().clone() {
                detach(move |bus| bluez::discover(bus, &adapter, false));
            }
        });
        let mut busy = use_state(Vec::<OwnedObjectPath>::new);
        let mut shown = use_state(|| None::<Device>);
        let mut showing = use_state(|| false);
        let mut confirming = use_state(|| false);
        let feed = live.feed.read().clone();
        let bluetooth = match feed {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("bluetooth-unavailable")).into_element(),
            Feed::Ready(bluetooth) => bluetooth,
        };
        let Some(adapter) = bluetooth.adapter.clone().map(|path| path.to_string()) else {
            return unavailable(tr!("bluetooth-no-hardware")).into_element();
        };
        if bluetooth.powered && discovering_on.peek().is_none() {
            discovering_on.set(Some(adapter.clone()));
            let adapter = adapter.clone();
            run(
                move |bus| bluez::discover(bus, &adapter, true),
                report("Bluetooth discovery"),
            );
        }
        let power_adapter = adapter.clone();
        let mut form = embedded(Form::new()).section(
            Section::new()
                .row(
                    Row::new(tr!("bluetooth"))
                        .symbol(Symbol::Bluetooth, BLUE)
                        .detail(tr!("bluetooth-description"))
                        .control(LiveSwitch {
                            size: ControlSize::Small,
                            label: tr!("bluetooth").into(),
                            on: bluetooth.powered,
                            toggle: Callback::new(move |(on, shown): (bool, State<bool>)| {
                                let adapter = power_adapter.clone();
                                run(
                                    move |bus| bluez::power(bus, &adapter, on),
                                    put_back(shown, on, "Bluetooth power"),
                                );
                            }),
                        }),
                )
                .row(Row::new(tr!(
                    "discoverable-as",
                    name = bluetooth.alias.clone()
                ))),
        );
        if bluetooth.powered {
            let (paired, nearby): (Vec<&Device>, Vec<&Device>) =
                bluetooth.devices.iter().partition(|device| device.paired);
            if !paired.is_empty() {
                form = form.section(paired.into_iter().fold(
                    Section::titled(tr!("my-devices")),
                    |section, device| {
                        let status = match (device.connected, device.battery) {
                            (true, Some(level)) => {
                                tr!("connected-battery", level = level).to_owned()
                            }
                            (true, None) => tr!("connected").to_owned(),
                            (false, _) => tr!("not-connected").to_owned(),
                        };
                        let picked = device.clone();
                        section.row(
                            Row::new(device.name.clone())
                                .icon(symbol(device_symbol(&device.icon)))
                                .detail(status)
                                .control(
                                    IconButton::new(Symbol::InfoCircle, tr!("device-details"))
                                        .style(|style| IconButtonStyle {
                                            size: (SETTINGS.form_more, SETTINGS.form_more),
                                            icon_size: SETTINGS.form_more,
                                            ..style
                                        })
                                        .on_press(move |_| {
                                            shown.set(Some(picked.clone()));
                                            showing.set(true);
                                        }),
                                ),
                        )
                    },
                ));
            }
            form = form.section(nearby.into_iter().fold(
                Section::new().header(busy_header(
                    tr!("nearby-devices"),
                    bluetooth.discovering,
                    tr!("searching"),
                )),
                |section, device| {
                    let path = device.path.clone();
                    let pairing = busy.read().contains(&path);
                    let row =
                        Row::new(device.name.clone()).icon(symbol(device_symbol(&device.icon)));
                    section.row(if pairing {
                        row.control(
                            HStack::new()
                                .spacing(SPACE_2)
                                .cross_align(Alignment::Center)
                                .child(spinner(tr!("connecting")))
                                .child(Button::new(tr!("cancel")).on_press(move |_| {
                                    let device = path.clone();
                                    run(
                                        move |bus| bluez::cancel_pairing(bus, device.as_str()),
                                        report("Bluetooth cancel pairing"),
                                    );
                                })),
                        )
                    } else {
                        row.hover_control(Button::new(tr!("connect")).on_press(move |_| {
                            let device = path.clone();
                            busy.write().push(device.clone());
                            let finished = device.clone();
                            run(
                                move |bus| bluez::pair(bus, device.as_str()),
                                move |result| {
                                    if let Some(mut busy) = busy.try_write() {
                                        busy.retain(|path| *path != finished);
                                    }
                                    report("Bluetooth pairing")(result);
                                },
                            );
                        }))
                    })
                },
            ));
        }
        let forget_adapter = adapter.clone();
        rect()
            .width(Size::fill())
            .child(form)
            .sheet(showing, move || {
                let Some(device) = shown.peek().clone() else {
                    return rect().into_element();
                };
                let path = device.path.clone();
                let connected = device.connected;
                VStack::new()
                    .spacing(SPACE_3)
                    .child(
                        HStack::new()
                            .spacing(SPACE_2)
                            .cross_align(Alignment::Center)
                            .child(symbol(device_symbol(&device.icon)))
                            .child(Text::new(device.name.clone()).font(HEADLINE)),
                    )
                    .child(SheetButtons::new(
                        tr!("forget-device"),
                        move |_| {
                            showing.set(false);
                            confirming.set(true);
                        },
                        if connected {
                            tr!("disconnect")
                        } else {
                            tr!("connect")
                        },
                        move |_| {
                            showing.set(false);
                            let device = path.clone();
                            run(
                                move |bus| bluez::connect(bus, device.as_str(), !connected),
                                report("Bluetooth connect"),
                            );
                        },
                    ))
                    .into_element()
            })
            .alert(confirming, move || {
                let device = shown.peek().clone();
                let name = device
                    .as_ref()
                    .map(|device| device.name.clone())
                    .unwrap_or_default();
                let adapter = forget_adapter.clone();
                Alert::new(
                    tr!("forget-device-question", name = name),
                    tr!("forget-device-detail"),
                )
                .confirm(tr!("forget-device-confirm"), move |_| {
                    if let Some(device) = device.clone() {
                        let adapter = adapter.clone();
                        run(
                            move |bus| bluez::forget(bus, &adapter, &device.path),
                            report("Bluetooth forget"),
                        );
                    }
                })
                .destructive()
            })
            .into_element()
    }
}
