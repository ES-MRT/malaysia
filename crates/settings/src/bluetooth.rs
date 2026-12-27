use bk::patterns::settings::Pane;
use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use ctdesign::SETTINGS;
use people::spinner;
use services::bluez::{self, Bluetooth, Device};
use services::bus::{Feed, Live, detach, report, run, run_authorized};
use zbus::zvariant::OwnedObjectPath;

use crate::controls::{
    BLUE, LiveSwitch, busy_header, embedded, pane_form, put_back, reason, symbol, unavailable,
    use_saving,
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
        let confirming = use_state(|| false);
        let mut failed = use_state(|| None::<(String, String)>);
        let mut failing = use_state(|| false);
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
                    let name = device.name.clone();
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
                            let name = name.clone();
                            run_authorized(
                                move |bus| bluez::pair(bus, device.as_str()),
                                move |result| {
                                    if let Some(mut busy) = busy.try_write() {
                                        busy.retain(|path| *path != finished);
                                    }
                                    if let Err(error) = result
                                        && !was_cancelled(&error)
                                    {
                                        failed.set(Some((name.clone(), reason(&error))));
                                        failing.set(true);
                                    }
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
            .sheet(showing, move || match shown.peek().clone() {
                Some(device) => DeviceSheet {
                    device,
                    open: showing,
                    confirming,
                }
                .into_element(),
                None => rect().into_element(),
            })
            .alert(failing, move || {
                let (name, detail) = failed.peek().clone().unwrap_or_default();
                Alert::new(tr!("pairing-failed", name = name), detail).single_button()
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

fn was_cancelled(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, _, _)
        if name.as_str() == "org.bluez.Error.AuthenticationCanceled")
}

#[derive(PartialEq)]
struct DeviceSheet {
    device: Device,
    open: State<bool>,
    confirming: State<bool>,
}

impl Component for DeviceSheet {
    fn render(&self) -> impl IntoElement {
        let (mut open, mut confirming) = (self.open, self.confirming);
        let device = self.device.clone();
        let saving = use_saving(open);
        let name = use_state(|| device.name.clone());
        let trusted = use_state(|| device.trusted);
        let mut section = Section::new()
            .row(Row::new(tr!("device-name")).control(TextField::new(name, tr!("field-required"))))
            .row(
                Row::toggle(tr!("connect-automatically"), trusted)
                    .detail(tr!("connect-automatically-detail")),
            )
            .row(Row::value(tr!("bluetooth-address"), device.address.clone()));
        if let Some(level) = device.battery {
            section = section.row(Row::value(tr!("battery"), format!("{level} %")));
        }
        let (path, connected) = (device.path.clone(), device.connected);
        let toggle = Button::new(match connected {
            true => tr!("disconnect"),
            false => tr!("connect"),
        })
        .on_press(move |_| {
            let path = path.clone();
            saving.run(move |bus| bluez::connect(bus, &path, !connected));
        });
        let save = move |_| {
            let (device, name) = (device.clone(), name.peek().trim().to_owned());
            let trusted = *trusted.peek();
            saving.run(move |bus| {
                if name != device.name {
                    bluez::rename(bus, &device.path, &name)?;
                }
                if trusted != device.trusted {
                    bluez::set_trusted(bus, &device.path, trusted)?;
                }
                Ok(())
            });
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(
                HStack::new()
                    .spacing(SPACE_2)
                    .cross_align(Alignment::Center)
                    .child(symbol(device_symbol(&self.device.icon)))
                    .child(Text::new(self.device.name.clone()).font(HEADLINE))
                    .child(Spacer::new())
                    .child(toggle),
            )
            .child(embedded(Form::new()).section(section))
            .maybe_child(saving.footer())
            .child(
                SheetButtons::new(tr!("cancel"), move |_| open.set(false), tr!("ok"), save)
                    .leading(Button::new(tr!("forget-device")).on_press(move |_| {
                        open.set(false);
                        confirming.set(true);
                    }))
                    .confirm_disabled(name.read().trim().is_empty())
                    .disabled(saving.working()),
            )
    }
}
