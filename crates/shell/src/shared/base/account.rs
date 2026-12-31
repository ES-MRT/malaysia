use nix::unistd::{User, getuid};

const FIRST_USER_ID: u32 = 1000;
const LAST_USER_ID: u32 = 60000;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Account {
    pub(crate) login: String,
    pub(crate) name: String,
}

pub(crate) fn accounts(passwd: &str) -> Vec<Account> {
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
