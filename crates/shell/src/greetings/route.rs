use services::accounts::{self, own_id};
use services::bus::system;

use super::setup;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Pairing,
    Hello,
    Language,
    Country,
    Transfer,
    Source,
    Whose,
    Bring,
    Languages,
    Keyboard,
    Address,
    Accessibility,
    Wifi,
    Privacy,
    Age,
    Account,
    NewAccount,
    AccountReady,
    Terms,
    Look,
    Colors,
    Location,
    TimeZone,
    FirstAccount,
    FirstReady,
    Opening,
    Assistant,
    Glass,
    Welcome,
}

impl Step {
    pub fn fills_the_screen(self) -> bool {
        matches!(self, Step::Hello | Step::Opening | Step::Welcome)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Route {
    Setup,
    Owner,
    Installer,
    Newcomer,
    Transfer,
}

impl Route {
    pub fn named(name: &str) -> Option<Route> {
        match name {
            "setup" => Some(Route::Setup),
            "owner" => Some(Route::Owner),
            "installer" => Some(Route::Installer),
            "newcomer" => Some(Route::Newcomer),
            _ => None,
        }
    }
}

const SETUP: [Step; 12] = [
    Step::Pairing,
    Step::Hello,
    Step::Language,
    Step::Country,
    Step::Languages,
    Step::Keyboard,
    Step::Accessibility,
    Step::Wifi,
    Step::TimeZone,
    Step::FirstAccount,
    Step::FirstReady,
    Step::Opening,
];

const OWNER: [Step; 16] = [
    Step::Transfer,
    Step::Source,
    Step::Whose,
    Step::Bring,
    Step::Address,
    Step::Privacy,
    Step::Age,
    Step::Account,
    Step::Terms,
    Step::Look,
    Step::Colors,
    Step::Location,
    Step::Assistant,
    Step::Accessibility,
    Step::Glass,
    Step::Welcome,
];

const TRANSFER: [Step; 4] = [Step::Transfer, Step::Source, Step::Whose, Step::Bring];

const EVERYTHING: [Step; 25] = [
    Step::Hello,
    Step::Language,
    Step::Country,
    Step::Transfer,
    Step::Source,
    Step::Whose,
    Step::Bring,
    Step::Languages,
    Step::Keyboard,
    Step::Address,
    Step::Accessibility,
    Step::Wifi,
    Step::Privacy,
    Step::Age,
    Step::Account,
    Step::NewAccount,
    Step::AccountReady,
    Step::Terms,
    Step::Look,
    Step::Colors,
    Step::Location,
    Step::TimeZone,
    Step::Assistant,
    Step::Glass,
    Step::Welcome,
];

#[derive(Clone, Copy, PartialEq)]
pub struct Facts {
    pub route: Route,
    pub nixos: bool,
    pub unpaired: bool,
    pub asks_country: bool,
    pub asks_time_zone: bool,
    pub wifi_needed: bool,
    pub account_known: bool,
    pub copier: bool,
    pub copies: bool,
    pub asks_whose: bool,
}

impl Facts {
    pub fn order(&self, current: Step) -> Vec<Step> {
        let steps: &[Step] = match self.route {
            Route::Setup => &SETUP,
            Route::Owner => &OWNER,
            Route::Installer | Route::Newcomer => &EVERYTHING,
            Route::Transfer => &TRANSFER,
        };
        steps
            .iter()
            .copied()
            .filter(|step| *step == current || self.asks(*step))
            .collect()
    }

    fn asks(&self, step: Step) -> bool {
        match step {
            Step::Keyboard | Step::NewAccount | Step::AccountReady | Step::Colors => false,
            Step::Accessibility => self.route != Route::Owner,
            Step::Pairing => self.unpaired,
            Step::Country => self.asks_country && self.route != Route::Newcomer,
            Step::TimeZone => self.asks_time_zone && self.route != Route::Newcomer,
            Step::Wifi => self.wifi_needed,
            Step::Account => self.account_known && (self.nixos || self.route != Route::Owner),
            Step::Transfer => self.copier,
            Step::Source | Step::Bring => self.copier && self.copies,
            Step::Whose => self.copier && self.copies && self.asks_whose,
            _ => true,
        }
    }

    pub fn first(&self, after_language: bool) -> Step {
        let current = match after_language {
            true => Step::Language,
            false => return self.order(Step::Glass)[0],
        };
        after(&self.order(current), current).unwrap_or(current)
    }
}

pub fn after(order: &[Step], current: Step) -> Option<Step> {
    let at = order.iter().position(|step| *step == current)?;
    order.get(at + 1).copied()
}

pub fn before(order: &[Step], current: Step) -> Option<Step> {
    let at = order.iter().position(|step| *step == current)?;
    let before = at.checked_sub(1).map(|before| order[before])?;
    let returns = !matches!(before, Step::Hello | Step::Pairing);
    let is_undoable = !matches!(current, Step::FirstReady | Step::Opening);
    (returns && is_undoable).then_some(before)
}

pub fn detect() -> Route {
    if config::sets_up_the_first_account() {
        return Route::Setup;
    }
    let users = system()
        .and_then(|bus| accounts::read_users(&bus))
        .unwrap_or_default();
    let Some(own) = own_id().map(u64::from) else {
        return Route::Installer;
    };
    let login = users.iter().find(|user| user.id == own);
    if login.is_some_and(|user| setup::first_login().as_ref() == Some(&user.login)) {
        return Route::Owner;
    }
    match users.iter().any(|user| user.id < own) {
        true => Route::Newcomer,
        false => Route::Installer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Facts = Facts {
        route: Route::Installer,
        nixos: true,
        unpaired: false,
        asks_country: true,
        asks_time_zone: true,
        wifi_needed: true,
        account_known: true,
        copier: true,
        copies: true,
        asks_whose: true,
    };

    #[test]
    fn the_first_account_is_made_after_all_that_belongs_to_the_computer() {
        let facts = Facts {
            route: Route::Setup,
            account_known: false,
            ..ALL
        };
        assert_eq!(
            facts.order(Step::Hello),
            [
                Step::Hello,
                Step::Language,
                Step::Country,
                Step::Languages,
                Step::Accessibility,
                Step::Wifi,
                Step::TimeZone,
                Step::FirstAccount,
                Step::FirstReady,
                Step::Opening,
            ]
        );
        let owner = Facts {
            route: Route::Owner,
            ..ALL
        };
        assert_eq!(owner.first(false), Step::Transfer);
        assert!(!owner.order(Step::Transfer).contains(&Step::Accessibility));
        let elsewhere = Facts {
            nixos: false,
            ..owner
        };
        assert!(!elsewhere.order(Step::Transfer).contains(&Step::Account));
    }

    #[test]
    fn a_new_person_is_not_asked_what_belongs_to_the_computer() {
        let everything = ALL.order(Step::Hello);
        let newcomer = Facts {
            route: Route::Newcomer,
            ..ALL
        }
        .order(Step::Hello);
        let left_out: Vec<Step> = everything
            .into_iter()
            .filter(|step| !newcomer.contains(step))
            .collect();
        assert_eq!(left_out, [Step::Country, Step::TimeZone]);
    }

    #[test]
    fn going_back_never_reaches_hello_nor_undoes_an_account() {
        let order = ALL.order(Step::Language);
        assert_eq!(before(&order, Step::Language), None);
        assert_eq!(before(&order, Step::Country), Some(Step::Language));
        let setup = Facts {
            route: Route::Setup,
            ..ALL
        }
        .order(Step::Hello);
        assert_eq!(before(&setup, Step::FirstReady), None);
        assert_eq!(before(&setup, Step::FirstAccount), Some(Step::TimeZone));
    }

    #[test]
    fn bringing_data_later_asks_only_where_from_whose_and_what() {
        let transfer = Facts {
            route: Route::Transfer,
            ..ALL
        };
        assert_eq!(transfer.first(false), Step::Transfer);
        assert_eq!(
            transfer.order(Step::Transfer),
            [Step::Transfer, Step::Source, Step::Whose, Step::Bring]
        );
    }

    #[test]
    fn a_computer_set_up_as_new_is_not_asked_where_to_copy_from() {
        let order = Facts {
            copies: false,
            ..ALL
        }
        .order(Step::Transfer);
        assert_eq!(after(&order, Step::Transfer), Some(Step::Languages));
        assert_eq!(ALL.first(true), Step::Country);
    }
}
