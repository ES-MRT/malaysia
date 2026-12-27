use bk::adornments::initials;
use services::accounts::{User, own_id};

#[derive(Clone, PartialEq)]
pub struct Account {
    pub name: String,
    pub initials: String,
}

impl Account {
    pub fn read() -> Self {
        let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
        let name = own_id()
            .and_then(|uid| full_name(&passwd, uid))
            .unwrap_or_else(|| std::env::var("USER").unwrap_or_default());
        Self::named(name)
    }

    pub fn of(user: &User) -> Self {
        Self::named(user.name.clone())
    }

    fn named(name: String) -> Self {
        Self {
            initials: initials(&name),
            name,
        }
    }
}

fn full_name(passwd: &str, uid: u32) -> Option<String> {
    passwd.lines().find_map(|line| {
        let fields: Vec<&str> = line.split(':').collect();
        let gecos = fields.get(4)?.split(',').next()?;
        let login = fields.first()?;
        (fields.get(2)?.parse() == Ok(uid)).then(|| match gecos.trim() {
            "" => (*login).to_owned(),
            gecos => gecos.to_owned(),
        })
    })
}
