#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FanMode {
    Automatic,
    Quiet,
    Cool,
}

impl FanMode {
    pub const ALL: [FanMode; 3] = [FanMode::Automatic, FanMode::Quiet, FanMode::Cool];
}

pub use source::{read, set};

#[cfg(not(feature = "simulated-fan"))]
mod source {
    use std::io;

    use super::FanMode;

    pub fn read() -> Option<FanMode> {
        None
    }

    pub fn set(_: FanMode) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(feature = "simulated-fan")]
mod source {
    use std::io;
    use std::path::PathBuf;

    use super::FanMode;

    const REFUSES: &str = "refuses";

    fn file() -> Option<PathBuf> {
        config::runtime_path("simulated-fan")
    }

    fn name(mode: FanMode) -> &'static str {
        match mode {
            FanMode::Automatic => "automatic",
            FanMode::Quiet => "quiet",
            FanMode::Cool => "cool",
        }
    }

    pub fn read() -> Option<FanMode> {
        let told = super::super::text(&file()?)?;
        match told == REFUSES {
            true => Some(FanMode::Automatic),
            false => FanMode::ALL.into_iter().find(|mode| name(*mode) == told),
        }
    }

    pub fn set(mode: FanMode) -> io::Result<()> {
        let file = file().ok_or(io::ErrorKind::NotFound)?;
        match super::super::text(&file).as_deref() {
            Some(REFUSES) => Err(io::Error::other("the simulated fan refuses")),
            _ => std::fs::write(file, name(mode)),
        }
    }
}
