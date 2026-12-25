use std::io;

use bk::prelude::*;
use bk::views::feedback::{Alert, SheetButtons};
use ctdesign::LIST_GROUP;
use cursetools::accounts::User;
use cursetools::bus::run_while_shown;
use cursetools::groups::{self, Group};
use malaysia_design::ACCOUNT_PICTURE;

use crate::controls::{GRAY, WHITE, embedded};
use crate::localize::tr;
use crate::notifications::Toggle;
use crate::password::sheet_footer;
use crate::users::login_is_valid;

const SHOWN_ROWS: f32 = 7.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Groups {
    all: State<Vec<Group>>,
    chosen: State<Option<Group>>,
    showing: State<bool>,
    adding: State<bool>,
    deleting: State<bool>,
    deleted: State<Option<String>>,
    failing: State<bool>,
    failure: State<&'static str>,
}

pub fn use_groups() -> Groups {
    let mut groups = Groups {
        all: use_state(groups::read),
        chosen: use_state(|| None),
        showing: use_state(|| false),
        adding: use_state(|| false),
        deleting: use_state(|| false),
        deleted: use_state(|| None),
        failing: use_state(|| false),
        failure: use_state(|| ""),
    };
    use_side_effect(move || {
        let Some(name) = groups.deleted.read().clone() else {
            return;
        };
        groups.change(
            move || groups::delete(&name),
            move |failure| {
                groups.failure.set(failure);
                groups.failing.set(true);
            },
        );
    });
    groups
}

fn told(error: &io::Error) -> &'static str {
    match groups::refused(error) {
        true => tr!("users-change-refused"),
        false => tr!("users-change-failed"),
    }
}

fn emblem() -> Rect {
    rect()
        .width(Size::px(ACCOUNT_PICTURE))
        .height(Size::px(ACCOUNT_PICTURE))
        .corner_radius(ACCOUNT_PICTURE / 2.0)
        .background(color(GRAY))
        .center()
        .child(
            Image::system(Symbol::Person2Fill)
                .size(ACCOUNT_PICTURE / 2.0)
                .color(WHITE),
        )
}

impl Groups {
    pub fn add_button(mut self) -> Button {
        Button::new(tr!("groups-add")).on_press(move |_| self.adding.set(true))
    }

    pub fn section(mut self, users: &[User]) -> Option<Section> {
        let logins: Vec<&str> = users.iter().map(|user| user.login.as_str()).collect();
        let all = self.all.read();
        let shared: Vec<&Group> = all
            .iter()
            .filter(|group| group.is_shared(&logins))
            .collect();
        (!shared.is_empty()).then(|| {
            shared
                .into_iter()
                .fold(Section::titled(tr!("groups")), |section, group| {
                    let info = tr!("users-info", name = group.name.clone());
                    let group = group.clone();
                    section.row(Row::new(group.name.clone()).icon(emblem()).control(
                        IconButton::new(Symbol::InfoCircle, info).on_press(move |_| {
                            self.chosen.set(Some(group.clone()));
                            self.showing.set(true);
                        }),
                    ))
                })
        })
    }

    pub fn sheets(mut self, pane: Rect, users: Vec<User>) -> Rect {
        let name = move || self.chosen.read().clone().unwrap_or_default().name;
        pane.sheet(self.adding, move || {
            AddGroup { groups: self }.into_element()
        })
        .sheet(self.showing, move || {
            GroupInfo {
                groups: self,
                group: self.chosen.read().clone().unwrap_or_default(),
                users: users.clone(),
            }
            .into_element()
        })
        .alert(self.deleting, move || {
            Alert::new(
                tr!("groups-delete-question", name = name()),
                tr!("groups-delete-message", name = name()),
            )
            .confirm(tr!("groups-delete-confirm"), move |_| {
                self.deleted.set(Some(name()));
            })
            .destructive()
        })
        .alert(self.failing, move || {
            Alert::new(*self.failure.read(), "").single_button()
        })
    }

    fn change(
        mut self,
        job: impl FnOnce() -> io::Result<()> + Send + 'static,
        refused: impl FnOnce(&'static str) + 'static,
    ) {
        run_while_shown(
            move || (job(), groups::read()),
            move |(changed, now)| {
                self.all.set(now);
                match changed {
                    Ok(()) => {
                        self.adding.set(false);
                        self.showing.set(false);
                    }
                    Err(error) => refused(told(&error)),
                }
            },
        );
    }
}

#[derive(PartialEq)]
struct AddGroup {
    groups: Groups,
}

impl Component for AddGroup {
    fn render(&self) -> impl IntoElement {
        let groups = self.groups;
        let mut adding = groups.adding;
        let name = use_state(String::new);
        let mut failed = use_state(|| None::<&'static str>);
        let mut busy = use_state(|| false);
        let working = *busy.read();
        let taken = groups
            .all
            .read()
            .iter()
            .any(|group| group.name == *name.read());
        let told = match taken {
            true => Some(tr!("groups-name-taken")),
            false => *failed.read(),
        };
        let create = move |_| {
            let name = name.peek().clone();
            failed.set(None);
            busy.set(true);
            groups.change(
                move || groups::create(&name),
                move |refused| {
                    busy.set(false);
                    failed.set(Some(refused));
                },
            );
        };
        let field = TextField::new(name, tr!("groups-name"))
            .autocorrection_disabled(true)
            .auto_focus(true);
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(tr!("groups-add-title")).font(HEADLINE))
            .child(
                embedded(Form::new())
                    .section(Section::new().row(Row::new(tr!("groups-name")).control(field))),
            )
            .maybe_child(sheet_footer(working, told))
            .child(
                SheetButtons::new(
                    tr!("cancel"),
                    move |_| adding.set(false),
                    tr!("groups-create"),
                    create,
                )
                .confirm_disabled(taken || !login_is_valid(&name.read()))
                .disabled(working),
            )
    }
}

#[derive(PartialEq)]
struct GroupInfo {
    groups: Groups,
    group: Group,
    users: Vec<User>,
}

impl Component for GroupInfo {
    fn render(&self) -> impl IntoElement {
        let groups = self.groups;
        let (mut showing, mut deleting) = (groups.showing, groups.deleting);
        let name = self.group.name.clone();
        let mut members = use_state(|| self.group.members.clone());
        let mut failed = use_state(|| None::<&'static str>);
        let mut busy = use_state(|| false);
        let working = *busy.read();
        let changed = *members.read() != self.group.members;
        let people =
            self.users
                .iter()
                .fold(Section::titled(tr!("groups-members")), |section, user| {
                    let login = user.login.clone();
                    section.row(Row::new(user.name.clone()).control(Toggle {
                        label: user.name.clone().into(),
                        on: members.read().contains(&login),
                        switch: Some(ControlSize::Mini),
                        on_change: Callback::new(move |on: bool| {
                            let mut members = members.write();
                            members.retain(|member| *member != login);
                            if on {
                                members.push(login.clone());
                            }
                            Ok(())
                        }),
                    }))
                });
        let named = Section::new().row(Row::value(tr!("groups-name"), name.clone()));
        let save = move |_| {
            if !changed {
                return showing.set(false);
            }
            let (name, members) = (name.clone(), members.peek().clone());
            failed.set(None);
            busy.set(true);
            groups.change(
                move || groups::set_members(&name, &members),
                move |refused| {
                    busy.set(false);
                    failed.set(Some(refused));
                },
            );
        };
        let form = embedded(Form::new()).section(named).section(people);
        VStack::new()
            .spacing(SPACE_3)
            .child(match self.users.len() as f32 > SHOWN_ROWS {
                true => ScrollView::new()
                    .width(Size::fill())
                    .height(Size::px(LIST_GROUP.row_min_height * SHOWN_ROWS))
                    .child(form)
                    .into_element(),
                false => form.into_element(),
            })
            .maybe_child(sheet_footer(working, *failed.read()))
            .child(
                SheetButtons::new(tr!("cancel"), move |_| showing.set(false), tr!("ok"), save)
                    .leading(
                        Button::new(tr!("groups-delete"))
                            .style(ButtonStyle::destructive)
                            .on_press(move |_| {
                                showing.set(false);
                                deleting.set(true);
                            }),
                    )
                    .disabled(working),
            )
    }
}
