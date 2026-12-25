use cursetools::accounts;
use cursetools::bus::{Feed, live};
use freya_core::prelude::Bytes;
use malaysia_config::UserShown;
use nix::unistd::{User, getuid};

use super::status::Glyph;
use super::status_menu::Row;
use crate::localize::tr;
use crate::power::{Power, run_in_background};

const USER: &[u8] = include_bytes!("symbols/bar-user.svg");
const FIRST_USER_ID: u32 = 1000;
const LAST_USER_ID: u32 = 60000;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Account {
    pub(crate) login: String,
    pub(crate) name: String,
}

pub(super) fn accounts(passwd: &str) -> Vec<Account> {
    passwd
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            let id: u32 = fields.get(2)?.parse().ok()?;
            let shell = fields.get(6)?;
            let signs_in = (FIRST_USER_ID..=LAST_USER_ID).contains(&id)
                && !shell.ends_with("nologin")
                && !shell.ends_with("false");
            let login = (*fields.first()?).to_owned();
            let name = match fields.get(4)?.split(',').next()?.trim() {
                "" => login.clone(),
                full => full.to_owned(),
            };
            signs_in.then_some(Account { login, name })
        })
        .collect()
}

pub(crate) fn login() -> String {
    User::from_uid(getuid())
        .ok()
        .flatten()
        .map(|user| user.name)
        .unwrap_or_else(|| std::env::var("USER").unwrap_or_default())
}

pub(crate) fn own() -> Account {
    let login = login();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    accounts(&passwd)
        .into_iter()
        .find(|account| account.login == login)
        .unwrap_or(Account {
            name: login.clone(),
            login,
        })
}

pub(super) fn shown(shows: UserShown) -> (Option<String>, Option<Glyph>) {
    match shows {
        UserShown::FullName => (Some(own().name), None),
        UserShown::AccountName => (Some(own().login), None),
        UserShown::Icon => (None, Some(Glyph::Bar(Bytes::from_static(USER)))),
    }
}

pub(super) fn rows() -> Vec<Row> {
    let login = login();
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let mut listed = accounts(&passwd);
    if !listed.iter().any(|account| account.login == login) {
        listed.insert(0, own());
    }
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
            current: account.login == login,
            name: account.name,
        })
        .collect();
    rows.push(Row::Separator);
    rows.push(Row::action(tr!("login-window"), || {
        run_in_background(Power::Lock)
    }));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_accounts_that_can_sign_in_are_people_with_a_shell_and_their_full_names() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\n\
            ana:x:1000:1000:Ana Ruiz,,,:/home/ana:/bin/bash\n\
            luis:x:1001:1001::/home/luis:/usr/bin/fish\n\
            nobody:x:65534:65534:Nobody:/:/usr/sbin/nologin\n\
            svc:x:1002:1002:Service:/:/bin/false\n";
        assert_eq!(
            accounts(passwd),
            [
                Account {
                    login: "ana".into(),
                    name: "Ana Ruiz".into()
                },
                Account {
                    login: "luis".into(),
                    name: "luis".into()
                },
            ]
        );
    }
}
