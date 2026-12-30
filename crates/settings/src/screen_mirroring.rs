use bk::patterns::settings::Pane;
use bk::prelude::*;
use people::spinner;
use services::bus::{Feed, Live, report, run_on, session};
use services::ferricast::{self, Mirroring, PROTOCOLS, Sender};

use crate::controls::{
    BLUE, LiveSwitch, busy_header, embedded, pane_form, put_back, symbol, unavailable, use_synced,
};
use crate::localize::tr;

const ACTION: &str = "Screen Mirroring";

pub fn pane(mirroring: Live<Mirroring>) -> Pane {
    Pane::new(
        "screen-mirroring",
        tr!("screen-mirroring"),
        Symbol::RectangleOnRectangle,
        BLUE,
        pane_form(Options { mirroring }),
    )
    .topic(tr!("mirroring-send"))
    .topic(tr!("mirroring-what"))
    .topic(tr!("mirroring-sound"))
    .topic(tr!("mirroring-receive"))
    .topic(tr!("mirroring-ask"))
    .topic("AirPlay")
    .topic("Google Cast")
    .topic("Miracast")
}

#[derive(PartialEq)]
struct Options {
    mirroring: Live<Mirroring>,
}

impl Component for Options {
    fn render(&self) -> impl IntoElement {
        let live = self.mirroring;
        use_hook(move || live.start(ferricast::watch));
        let connecting = use_state(Vec::<String>::new);
        let feed = live.feed.read().clone();
        let mirroring = match feed {
            Feed::Loading => return rect().into_element(),
            Feed::Missing => return unavailable(tr!("mirroring-unavailable")).into_element(),
            Feed::Ready(mirroring) => mirroring,
        };
        let mut form = embedded(Form::new())
            .section(devices(&mirroring, connecting))
            .section(sending(&mirroring));
        let senders = mirroring.waiting.len() + mirroring.sessions.len();
        if senders > 0 {
            form = form.section(received(&mirroring));
        }
        form.section(receiving(&mirroring)).into_element()
    }
}

fn devices(mirroring: &Mirroring, mut connecting: State<Vec<String>>) -> Section {
    let section = Section::new().header(busy_header(tr!("mirroring-send"), true, tr!("searching")));
    if mirroring.devices.is_empty() {
        return section.row(Row::new(tr!("mirroring-no-devices")).detail(tr!("mirroring-nearby")));
    }
    mirroring.devices.iter().fold(section, |section, device| {
        let id = device.id.clone();
        let row = Row::new(device.name.clone())
            .icon(symbol(Symbol::Tv))
            .detail(device.protocol.clone());
        let stop = |label| {
            let id = id.clone();
            Button::new(label).on_press(move |_| {
                let id = id.clone();
                run_on(
                    session,
                    move |bus| ferricast::stop(bus, &id),
                    report(ACTION),
                );
            })
        };
        section.row(if connecting.read().contains(&id) {
            row.control(
                HStack::new()
                    .spacing(SPACE_2)
                    .cross_align(Alignment::Center)
                    .child(spinner(tr!("connecting")))
                    .child(stop(tr!("cancel"))),
            )
        } else if device.sending {
            row.control(stop(tr!("mirroring-stop")))
        } else {
            let mirroring = mirroring.clone();
            row.hover_control(Button::new(tr!("connect")).on_press(move |_| {
                connecting.write().push(id.clone());
                let (device, finished, mirroring) = (id.clone(), id.clone(), mirroring.clone());
                run_on(
                    session,
                    move |bus| ferricast::send(bus, &device, &mirroring),
                    move |sent| {
                        if let Some(mut connecting) = connecting.try_write() {
                            connecting.retain(|id| *id != finished);
                        }
                        report(ACTION)(sent);
                    },
                );
            }))
        })
    })
}

fn sending(mirroring: &Mirroring) -> Section {
    let kind = match mirroring.sends_window {
        true => "window",
        false => "screen",
    };
    let mut section = Section::new().row(Row::new(tr!("mirroring-what")).control(Choice {
        label: tr!("mirroring-what"),
        property: "CaptureSource",
        choices: vec![
            ("screen".to_owned(), tr!("mirroring-screen").to_owned()),
            ("window".to_owned(), tr!("mirroring-window").to_owned()),
        ],
        chosen: kind.to_owned(),
    }));
    if mirroring.monitors.len() > 1 && !mirroring.sends_window {
        let main = (String::new(), tr!("mirroring-main-display").to_owned());
        let monitors = mirroring
            .monitors
            .iter()
            .map(|monitor| (monitor.id.clone(), monitor.name.clone()));
        section = section.row(Row::new(tr!("mirroring-display")).control(Choice {
            label: tr!("mirroring-display"),
            property: "CaptureMonitor",
            choices: std::iter::once(main).chain(monitors).collect(),
            chosen: mirroring.monitor.clone(),
        }));
    }
    section.row(switch(
        tr!("mirroring-sound"),
        "CaptureAudio",
        mirroring.sends_sound,
    ))
}

fn received(mirroring: &Mirroring) -> Section {
    let row = |sender: &Sender| {
        Row::new(sender.name.clone())
            .icon(symbol(Symbol::RectangleOnRectangle))
            .detail(sender.protocol.clone())
    };
    let section = mirroring.waiting.iter().fold(
        Section::titled(tr!("mirroring-senders")),
        |section, sender| {
            let answer = |label, accepted| {
                let id = sender.id.clone();
                Button::new(label).on_press(move |_| {
                    let id = id.clone();
                    run_on(
                        session,
                        move |bus| ferricast::answer(bus, &id, accepted),
                        report(ACTION),
                    );
                })
            };
            section.row(
                row(sender).control(
                    HStack::new()
                        .spacing(SPACE_2)
                        .child(answer(tr!("mirroring-decline"), false))
                        .child(answer(tr!("mirroring-allow"), true)),
                ),
            )
        },
    );
    mirroring.sessions.iter().fold(section, |section, sender| {
        let id = sender.id.clone();
        section.row(
            row(sender).control(Button::new(tr!("mirroring-stop")).on_press(move |_| {
                let id = id.clone();
                run_on(session, move |bus| ferricast::end(bus, &id), report(ACTION));
            })),
        )
    })
}

fn receiving(mirroring: &Mirroring) -> Section {
    let section = Section::titled(tr!("mirroring-receive")).row(
        switch(
            tr!("mirroring-receive-here"),
            "Advertising",
            mirroring.receives,
        )
        .detail(tr!("mirroring-receive-detail")),
    );
    if !mirroring.receives {
        return section;
    }
    let section = section
        .row(Row::new(tr!("mirroring-name")).control(ShownName {
            name: mirroring.name.clone(),
            automatic: mirroring.shown_name.clone(),
        }))
        .row(
            switch(
                tr!("mirroring-ask"),
                "ConfirmIncoming",
                mirroring.asks_first,
            )
            .detail(tr!("mirroring-ask-detail")),
        );
    let section = PROTOCOLS
        .iter()
        .filter(|protocol| mirroring.offers.contains(&protocol.id))
        .fold(section, |section, protocol| {
            let on = mirroring.accepts.contains(&protocol.id);
            let detail = match protocol.id {
                "airplay" => tr!("mirroring-airplay-detail"),
                "chromecast" => tr!("mirroring-cast-detail"),
                _ => tr!("mirroring-miracast-detail"),
            };
            let section = section.row(switch(protocol.name, protocol.property, on).detail(detail));
            match protocol.id == "airplay" && on {
                true => section.row(switch(
                    tr!("mirroring-code"),
                    "AirPlayPin",
                    mirroring.needs_code,
                )),
                false => section,
            }
        });
    section.footer(tr!("mirroring-firewall"))
}

fn switch(label: &'static str, property: &'static str, on: bool) -> Row {
    Row::new(label).control(LiveSwitch {
        label: label.into(),
        size: ControlSize::Mini,
        on,
        toggle: Callback::new(move |(on, shown): (bool, State<bool>)| {
            run_on(
                session,
                move |bus| ferricast::set(bus, property, on),
                put_back(shown, on, ACTION),
            );
        }),
    })
}

fn store(property: &'static str, value: String) {
    run_on(
        session,
        move |bus| ferricast::set(bus, property, value),
        report(ACTION),
    );
}

#[derive(PartialEq)]
struct Choice {
    label: &'static str,
    property: &'static str,
    choices: Vec<(String, String)>,
    chosen: String,
}

impl Component for Choice {
    fn render(&self) -> impl IntoElement {
        let (property, choices) = (self.property, self.choices.clone());
        let chosen = choices
            .iter()
            .position(|(value, _)| *value == self.chosen)
            .unwrap_or_default();
        let selection = use_synced(chosen, move |index: usize| {
            store(property, choices[index].0.clone());
            Ok(())
        });
        self.choices.iter().fold(
            PopUpButton::new(self.label, selection),
            |popup, (_, label)| popup.item(label.clone()),
        )
    }
}

#[derive(PartialEq)]
struct ShownName {
    name: String,
    automatic: String,
}

impl Component for ShownName {
    fn render(&self) -> impl IntoElement {
        let name = use_state(|| self.name.clone());
        TextField::new(name, tr!("mirroring-name"))
            .prompt(self.automatic.clone())
            .on_submit(|name: String| store("DisplayName", name))
    }
}
