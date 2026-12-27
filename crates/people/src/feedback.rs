use std::borrow::Cow;

use bk::prelude::*;
use bk::progress::Spinner;
use ctdesign::PROGRESS;
use services::accounts::{self, Refusal};

use crate::localize::tr;

pub fn spinner(label: &'static str) -> Spinner {
    Spinner::new(label).style(|style| SpinnerStyle {
        size: PROGRESS.spinner_sizes[ControlSize::Small as usize],
        ..style
    })
}

pub fn sheet_footer(busy: bool, told: Option<impl Into<Cow<'static, str>>>) -> Option<Element> {
    match busy {
        true => Some(spinner(tr!("working")).into_element()),
        false => told.map(|told| {
            Text::new(told)
                .foreground_style(ShapeStyle::System(SystemColor::Red))
                .into_element()
        }),
    }
}

pub fn told(error: &zbus::Error) -> &'static str {
    match accounts::refusal(error) {
        Refusal::NotAllowed => tr!("change-refused"),
        Refusal::LoginTaken => tr!("login-taken"),
        Refusal::Other => {
            eprintln!("AccountsService refused the change: {error}");
            tr!("change-failed")
        }
    }
}
