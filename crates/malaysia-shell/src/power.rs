use cursetools::bus::system;
use zbus::blocking::Connection;

const LOGIND: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const OWN_SESSION: &str = "auto";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Sleep,
    Restart,
    ShutDown,
    LogOut,
    Lock,
}

impl Power {
    pub const CONFIRMED: [Power; 3] = [Power::Restart, Power::ShutDown, Power::LogOut];
    pub const MACHINE: [Power; 3] = [Power::Sleep, Power::Restart, Power::ShutDown];
    const ALL: [Power; 5] = [
        Power::Sleep,
        Power::Restart,
        Power::ShutDown,
        Power::LogOut,
        Power::Lock,
    ];

    pub fn arg(self) -> &'static str {
        match self {
            Power::Sleep => "sleep",
            Power::Restart => "restart",
            Power::ShutDown => "shut-down",
            Power::LogOut => "log-out",
            Power::Lock => "lock",
        }
    }

    pub fn from_arg(arg: &str) -> Option<Power> {
        Power::ALL.into_iter().find(|power| power.arg() == arg)
    }

    fn method(self) -> &'static str {
        match self {
            Power::Sleep => "Suspend",
            Power::Restart => "Reboot",
            Power::ShutDown => "PowerOff",
            Power::LogOut => "TerminateSession",
            Power::Lock => "LockSession",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allowed {
    pub sleep: bool,
    pub restart: bool,
    pub shut_down: bool,
    pub session: bool,
}

pub fn allowed() -> Allowed {
    let Ok(bus) = system() else {
        return Allowed::default();
    };
    let [sleep, restart, shut_down] = Power::MACHINE.map(|power| answer(&bus, power));
    Allowed {
        session: [&sleep, &restart, &shut_down]
            .iter()
            .any(|answer| answer.is_ok()),
        sleep: grants(&sleep),
        restart: grants(&restart),
        shut_down: grants(&shut_down),
    }
}

pub fn allowed_without_asking() -> Vec<Power> {
    let Ok(bus) = system() else {
        return Vec::new();
    };
    Power::MACHINE
        .into_iter()
        .filter(|power| answer(&bus, *power).is_ok_and(|answer| answer == "yes"))
        .collect()
}

fn answer(bus: &Connection, power: Power) -> zbus::Result<String> {
    bus.call_method(
        Some(LOGIND),
        PATH,
        Some(MANAGER),
        format!("Can{}", power.method()),
        &(),
    )?
    .body()
    .deserialize()
}

fn grants(answer: &zbus::Result<String>) -> bool {
    answer
        .as_deref()
        .is_ok_and(|answer| matches!(answer, "yes" | "challenge" | "inhibited"))
}

pub fn run(power: Power) -> zbus::Result<()> {
    let bus = system()?;
    match power {
        Power::LogOut | Power::Lock => bus.call_method(
            Some(LOGIND),
            PATH,
            Some(MANAGER),
            power.method(),
            &(OWN_SESSION,),
        ),
        _ => bus.call_method(Some(LOGIND), PATH, Some(MANAGER), power.method(), &(true,)),
    }
    .map(drop)
}

pub fn run_in_background(power: Power) {
    std::thread::spawn(move || {
        if let Err(error) = run(power) {
            eprintln!("logind did not take {}: {error}", power.method());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_yes_challenge_and_inhibited_leave_an_item_enabled() {
        let answer = |text: &str| Ok(text.to_owned());
        for granted in ["yes", "challenge", "inhibited"] {
            assert!(grants(&answer(granted)));
        }
        for refused in [
            "no",
            "na",
            "inhibitor-blocked",
            "challenge-inhibitor-blocked",
        ] {
            assert!(!grants(&answer(refused)));
        }
        assert!(!grants(&Err(zbus::Error::InvalidReply)));
    }
}
