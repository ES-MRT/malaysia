use config::UserShown;
use freya_core::prelude::Bytes;
use services::accounts;
use services::bus::{Feed, live};

use crate::localize::tr;
use crate::shared::base::account::{accounts, own};
use crate::shared::base::power::{Power, run_in_background};
use crate::shared::look::glyph::Glyph;
use crate::shared::status::menu::Row;

const USER: &[u8] = include_bytes!("symbols/bar-user.svg");

pub(crate) fn shown(shows: UserShown) -> (Option<String>, Option<Glyph>) {
    match shows {
        UserShown::FullName => (Some(own().name), None),
        UserShown::AccountName => (Some(own().login), None),
        UserShown::Icon => (None, Some(Glyph::Bar(Bytes::from_static(USER)))),
    }
}

pub(crate) fn rows() -> Vec<Row> {
    let own = own();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let mut listed = accounts(&passwd);
    listed.retain(|account| account.login != own.login);
    listed.insert(0, own.clone());
    let users = live::<Vec<accounts::User>>();
    users.start(accounts::watch);
    let feed = users.feed.read();
    let picture = |login: &str| match &*feed {
        Feed::Ready(users) => {
            let user = users.iter().find(|user| user.login == login)?;
            user.picture.clone()
        }
        _ => None,
    };
    let mut rows: Vec<Row> = listed
        .into_iter()
        .map(|account| Row::Person {
            picture: picture(&account.login),
            current: account.login == own.login,
            name: account.name,
        })
        .collect();
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("login-window"), || {
        run_in_background(Power::Lock)
    }));
    rows
}
