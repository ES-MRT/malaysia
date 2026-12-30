use std::io;

use bk::app::use_watched;
use bk::date::{CivilDate, CivilDateTime};
use bk::date_picker::DatePicker;
use bk::patterns::settings::PageLink;
use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use config::{Address, AgeRange, Person, domain_path};
use design::ACCOUNT_PICTURE_LARGE;
use people::portrait::portrait;
use people::{PicturePicker, sheet_footer, told};
use services::accounts::{self, User, own};
use services::bus::{Feed, Live, run_authorized, run_while_shown};
use services::contact_card::{self, Card, Gender};
use services::locale::{self, Region};
use zbus::zvariant::OwnedObjectPath;

use crate::account::Account;
use crate::controls::{StoredChoice, date_label, embedded, secondary, trailing, use_saving};
use crate::localize::tr;
use crate::picker::Picker;
use crate::users::kind;

const USERS: &str = "users";
const EDITABLE_VALUE_WIDTH: f32 = 230.0;

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Name,
    Email,
    Location,
    Phone,
    Birthday,
    Gender,
    Address,
}

#[derive(PartialEq)]
pub struct Personal {
    pub users: Live<Vec<User>>,
}

impl Component for Personal {
    fn render(&self) -> impl IntoElement {
        let mut field = use_state(|| Field::Name);
        let mut editing = use_state(|| false);
        let mut picturing = use_state(|| false);
        let mut choosing = use_state(|| false);
        let mut regions = use_state(Vec::<Region>::new);
        let mut language = use_state(|| None::<(OwnedObjectPath, String)>);
        let mut failure = use_state(|| None::<&'static str>);
        let card = use_state(|| contact_card::read().map_err(|error| error.kind()));
        use_hook(move || run_while_shown(locale::regions, move |read| regions.set(read)));
        let user = own(self.users);
        let person = *use_watched(|| vec![domain_path(Person::DOMAIN)], Person::load).read();
        use_side_effect(move || {
            let Some((path, wanted)) = language.read().clone() else {
                return;
            };
            failure.set(None);
            run_authorized(
                move |bus| accounts::set_language(bus, &path, &wanted),
                move |changed| {
                    language.set(None);
                    failure.set(changed.err().map(|error| told(&error)));
                },
            );
        });
        let row = move |title: &'static str, value: String, wanted: Field| {
            editable(title, value, move || {
                field.set(wanted);
                editing.set(true);
            })
        };
        let mut form = embedded(Form::new());
        form = match (&user, &*self.users.feed.read()) {
            (Some(user), _) => {
                let spoken = regions
                    .read()
                    .iter()
                    .find(|region| same_locale(&region.locale, &user.language))
                    .map_or_else(|| user.language.clone(), |region| region.name.clone());
                let picture = Row::new(tr!("personal-picture"))
                    .detail(tr!("personal-picture-detail"))
                    .icon(portrait(
                        user.picture.clone(),
                        &user.name,
                        ACCOUNT_PICTURE_LARGE,
                    ))
                    .control(Button::new(tr!("change")).on_press(move |_| picturing.set(true)));
                let spoken = match regions.read().is_empty() {
                    true if spoken.is_empty() => {
                        Row::value(tr!("personal-language"), tr!("personal-not-set"))
                    }
                    true => Row::value(tr!("personal-language"), spoken),
                    false => editable(tr!("personal-language"), spoken, move || choosing.set(true)),
                };
                form.section(Section::new().row(picture)).section(
                    Section::titled(tr!("personal-on-this-computer"))
                        .row(row(tr!("personal-name"), user.name.clone(), Field::Name))
                        .row(row(tr!("personal-email"), user.email.clone(), Field::Email))
                        .row(spoken)
                        .row(row(
                            tr!("personal-location"),
                            user.location.clone(),
                            Field::Location,
                        ))
                        .row(Row::value(tr!("users-login"), user.login.clone()))
                        .row(Row::value(
                            tr!("personal-account-type"),
                            kind(user.administrator),
                        ))
                        .row(Row::value(tr!("personal-home"), user.home.clone()))
                        .row(
                            Row::new(tr!("personal-term-of-address")).control(StoredChoice {
                                domain: Person::DOMAIN,
                                key: Person::ADDRESS,
                                label: tr!("personal-term-of-address"),
                                choices: Address::NAMES
                                    .into_iter()
                                    .zip([
                                        tr!("personal-address-feminine"),
                                        tr!("personal-address-masculine"),
                                        tr!("personal-address-neutral"),
                                    ])
                                    .collect(),
                                chosen: person.address as usize,
                            }),
                        )
                        .row(
                            Row::new(tr!("personal-age-range")).control(StoredChoice {
                                domain: Person::DOMAIN,
                                key: Person::AGE_RANGE,
                                label: tr!("personal-age-range"),
                                choices: AgeRange::NAMES
                                    .into_iter()
                                    .zip([
                                        tr!("personal-age-child"),
                                        tr!("personal-age-teen"),
                                        tr!("personal-age-adult"),
                                        tr!("personal-not-set"),
                                    ])
                                    .collect(),
                                chosen: person.age_range as usize,
                            }),
                        )
                        .footer(failure.read().unwrap_or(tr!("personal-language-footer"))),
                )
            }
            (None, Feed::Loading) => form,
            (None, _) => form.section(
                Section::new()
                    .row(Row::new(Account::read().name).detail(tr!("account-unavailable"))),
            ),
        };
        let mine = Section::titled(tr!("personal-card"));
        let mine = match &*card.read() {
            Ok(card) => mine
                .row(row(
                    tr!("personal-phone"),
                    card.phone().unwrap_or_default(),
                    Field::Phone,
                ))
                .row(row(
                    tr!("personal-birthday"),
                    birthday_label(card),
                    Field::Birthday,
                ))
                .row(row(
                    tr!("personal-gender"),
                    gender_label(card),
                    Field::Gender,
                ))
                .row(row(
                    tr!("personal-address"),
                    address_label(card),
                    Field::Address,
                ))
                .footer(tr!("personal-card-footer")),
            Err(_) => mine.row(Row::new(tr!("personal-card-unreadable"))),
        };
        let link = PageLink::current();
        let users = Button::new(tr!("personal-users")).on_press(move |_| {
            if let Some(link) = link {
                link.open(USERS);
            }
        });
        let form = form
            .section(mine)
            .section(Section::new().header(HStack::new().child(Spacer::new()).child(users)));
        let (owner, changed) = (user.clone(), user.clone());
        rect()
            .width(Size::fill())
            .child(form)
            .maybe_child(user.filter(|_| *picturing.read()).map(|user| {
                let picker = PicturePicker::of(user, picturing);
                rect().child(picker.sheet())
            }))
            .sheet(choosing, move || {
                let regions = regions.read().clone();
                let Some(user) = changed.clone() else {
                    return rect().into_element();
                };
                Picker {
                    title: tr!("personal-language"),
                    choices: regions.iter().map(|region| region.name.clone()).collect(),
                    chosen: regions
                        .iter()
                        .position(|region| same_locale(&region.locale, &user.language)),
                    open: choosing,
                    on_pick: Callback::new(move |index: usize| {
                        language.set(Some((user.path.clone(), regions[index].locale.clone())))
                    }),
                }
                .into_element()
            })
            .sheet(editing, move || {
                let sheet = CardSheet {
                    owner: owner
                        .as_ref()
                        .map_or_else(|| Account::read().name, |user| user.name.clone()),
                    card,
                    open: editing,
                };
                match (*field.read(), owner.clone()) {
                    (Field::Phone, _) => EditPhone(sheet).into_element(),
                    (Field::Birthday, _) => EditBirthday(sheet).into_element(),
                    (Field::Gender, _) => EditGender(sheet).into_element(),
                    (Field::Address, _) => EditAddress(sheet).into_element(),
                    (field, Some(user)) => EditAccount {
                        field,
                        user,
                        open: editing,
                    }
                    .into_element(),
                    (_, None) => rect().into_element(),
                }
            })
    }
}

fn same_locale(one: &str, other: &str) -> bool {
    let plain = |locale: &str| locale.to_ascii_lowercase().replace('-', "");
    !other.is_empty() && plain(one) == plain(other)
}

fn editable(title: &'static str, value: String, press: impl FnMut() + 'static) -> Row {
    let mut press = press;
    let (value, action) = match value.is_empty() {
        true => (tr!("personal-not-set").to_owned(), tr!("personal-add")),
        false => (value, tr!("change")),
    };
    Row::new(title).control(trailing(vec![
        secondary(value)
            .line_limit(1)
            .text_overflow(TextOverflow::Ellipsis)
            .max_width(Size::px(EDITABLE_VALUE_WIDTH))
            .into_element(),
        Button::new(action)
            .on_press(move |_| press())
            .into_element(),
    ]))
}

fn date_of((year, month, day): (i32, u32, u32)) -> CivilDate {
    CivilDate { year, month, day }
}

fn birthday_label(card: &Card) -> String {
    match card.birthday() {
        Some(date) => date_label(date_of(date)),
        None => card.written_birthday().unwrap_or_default(),
    }
}

fn gender_name(gender: Gender) -> &'static str {
    match gender {
        Gender::Female => tr!("personal-gender-female"),
        Gender::Male => tr!("personal-gender-male"),
        Gender::Other => tr!("personal-gender-other"),
    }
}

fn gender_label(card: &Card) -> String {
    card.written_gender()
        .or_else(|| Some(gender_name(card.gender()?).to_owned()))
        .unwrap_or_default()
}

fn address_label(card: &Card) -> String {
    let lines: Vec<String> = card
        .address()
        .iter()
        .flat_map(|part| part.lines())
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    lines.join(", ")
}

#[derive(PartialEq)]
struct EditAccount {
    field: Field,
    user: User,
    open: State<bool>,
}

impl Component for EditAccount {
    fn render(&self) -> impl IntoElement {
        let mut open = self.open;
        let field = self.field;
        let (title, before) = match field {
            Field::Name => (tr!("personal-name"), &self.user.name),
            Field::Email => (tr!("personal-email"), &self.user.email),
            _ => (tr!("personal-location"), &self.user.location),
        };
        let text = use_state(|| before.clone());
        let saving = use_saving(open);
        let ready = {
            let text = text.read();
            let text = text.trim();
            match field {
                Field::Name => !text.is_empty(),
                Field::Email => looks_like_an_email(text),
                _ => true,
            }
        };
        let path = self.user.path.clone();
        let save = move |_| {
            let (path, wanted) = (path.clone(), text.peek().trim().to_owned());
            saving.run(move |bus| match field {
                Field::Name => accounts::rename(bus, &path, &wanted),
                Field::Email => accounts::set_email(bus, &path, &wanted),
                _ => accounts::set_location(bus, &path, &wanted),
            });
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(title).font(HEADLINE))
            .child(TextField::new(text, title).auto_focus(true))
            .maybe_child(saving.footer())
            .child(
                SheetButtons::new(tr!("cancel"), move |_| open.set(false), tr!("ok"), save)
                    .confirm_disabled(!ready)
                    .disabled(saving.working()),
            )
    }
}

fn looks_like_an_email(text: &str) -> bool {
    text.is_empty()
        || !text.contains(char::is_whitespace)
            && text
                .split_once('@')
                .is_some_and(|(name, host)| !name.is_empty() && !host.is_empty())
}

#[derive(Clone, PartialEq)]
struct CardSheet {
    owner: String,
    card: State<Result<Card, io::ErrorKind>>,
    open: State<bool>,
}

impl CardSheet {
    fn stored(&self) -> Card {
        self.card.peek().clone().unwrap_or_default()
    }

    fn store(&self, change: impl FnOnce(&mut Card), mut failed: State<bool>) {
        let (mut open, mut card) = (self.open, self.card);
        match contact_card::change(&self.owner, change) {
            Ok(changed) => {
                card.set(Ok(changed));
                open.set(false);
            }
            Err(error) => {
                eprintln!("the contact card was not saved: {error}");
                failed.set(true);
            }
        }
    }

    fn view(
        &self,
        title: &'static str,
        fields: impl IntoElement + 'static,
        ready: bool,
        change: impl Fn(&mut Card) + 'static,
        remove: Option<fn(&mut Card)>,
    ) -> impl IntoElement {
        let failed = use_state(|| false);
        let mut open = self.open;
        let (saved, removed) = (self.clone(), self.clone());
        let told = failed.read().then(|| tr!("personal-card-not-saved"));
        let buttons = SheetButtons::new(
            tr!("cancel"),
            move |_| open.set(false),
            tr!("ok"),
            move |_| saved.store(&change, failed),
        )
        .confirm_disabled(!ready);
        let buttons = match remove {
            Some(remove) => buttons.leading(
                Button::new(tr!("remove")).on_press(move |_| removed.store(remove, failed)),
            ),
            None => buttons,
        };
        VStack::new()
            .spacing(SPACE_3)
            .child(Text::new(title).font(HEADLINE))
            .child(fields)
            .maybe_child(sheet_footer(false, told))
            .child(buttons)
    }
}

#[derive(PartialEq)]
struct EditPhone(CardSheet);

impl Component for EditPhone {
    fn render(&self) -> impl IntoElement {
        let phone = use_state(|| self.0.stored().phone().unwrap_or_default());
        self.0.view(
            tr!("personal-phone"),
            TextField::new(phone, tr!("personal-phone")).auto_focus(true),
            true,
            move |card| card.set_phone(&phone.peek()),
            None,
        )
    }
}

#[derive(PartialEq)]
struct EditBirthday(CardSheet);

impl Component for EditBirthday {
    fn render(&self) -> impl IntoElement {
        let today = CivilDate::today();
        let stored = use_hook(|| self.0.stored());
        let date = use_state(|| {
            let known = stored.birthday().map(date_of);
            CivilDateTime::new(known.unwrap_or(today), 0, 0)
        });
        let ordered = |date: CivilDate| (date.year, date.month, date.day);
        let remove: fn(&mut Card) = |card| card.set_birthday(None);
        self.0.view(
            tr!("personal-birthday"),
            DatePicker::new(tr!("personal-birthday"), date).stepper_field(),
            ordered(date.read().date) <= ordered(today),
            move |card| card.set_birthday(Some(ordered(date.peek().date))),
            stored.written_birthday().map(|_| remove),
        )
    }
}

#[derive(PartialEq)]
struct EditGender(CardSheet);

impl Component for EditGender {
    fn render(&self) -> impl IntoElement {
        let chosen = use_state(|| {
            let stored = self.0.stored().gender();
            Gender::ALL
                .iter()
                .position(|gender| Some(*gender) == stored)
                .map_or(0, |index| index + 1)
        });
        let choice = Gender::ALL.into_iter().fold(
            PopUpButton::new(tr!("personal-gender"), chosen).item(tr!("personal-not-set")),
            |popup, gender| popup.item(gender_name(gender)),
        );
        self.0.view(
            tr!("personal-gender"),
            embedded(Form::new())
                .section(Section::new().row(Row::new(tr!("personal-gender")).control(choice))),
            true,
            move |card| {
                let gender = chosen.peek().checked_sub(1).map(|index| Gender::ALL[index]);
                card.set_gender(gender);
            },
            None,
        )
    }
}

#[derive(PartialEq)]
struct EditAddress(CardSheet);

impl Component for EditAddress {
    fn render(&self) -> impl IntoElement {
        let stored = use_hook(|| self.0.stored().address());
        let parts: [State<String>; 5] =
            std::array::from_fn(|index| use_state(|| stored[index].clone()));
        let titles = [
            tr!("personal-street"),
            tr!("personal-city"),
            tr!("personal-region"),
            tr!("personal-postal-code"),
            tr!("personal-country"),
        ];
        let fields = titles.into_iter().zip(parts).enumerate().fold(
            Section::new(),
            |section, (index, (title, part))| {
                section.row(
                    Row::new(title).control(TextField::new(part, title).auto_focus(index == 0)),
                )
            },
        );
        self.0.view(
            tr!("personal-address"),
            embedded(Form::new()).section(fields),
            true,
            move |card| card.set_address(&parts.map(|part| part.peek().clone())),
            None,
        )
    }
}
