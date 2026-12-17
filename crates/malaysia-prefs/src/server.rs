use std::collections::HashMap;
use std::error::Error;
use std::os::fd::AsFd;
use std::sync::{Arc, Mutex, MutexGuard};

use ctappearance::watch::{AppearanceEvent, AppearanceWatch};
use ctappearance::{load_appearance, load_dominant, resolve};
use ctdesign::Rgba;
use nix::errno::Errno;
use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use zbus::fdo;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::Value;

use crate::domains::{Domains, key_path, parse_value, valid_domain};
use crate::portal;

pub const NAME: &str = "org.malaysia.Preferences1";
pub const PATH: &str = "/org/malaysia/Preferences1";
const CLOCK_CHECK_MS: u16 = 60_000;
const APPEARANCE_DOMAIN: &str = "appearance";

#[derive(Clone, PartialEq)]
struct Appearance {
    scheme: &'static str,
    accent: String,
    automatic_accent: bool,
    dominant: String,
    reduce_transparency: bool,
    increase_contrast: bool,
    reduce_motion: bool,
    tint_neutral: bool,
}

fn hex(color: Rgba) -> String {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

impl Appearance {
    fn now() -> Self {
        let dominant = load_dominant();
        let resolved = resolve(&load_appearance(), dominant, false);
        Self {
            scheme: resolved.scheme.pick(["light", "dark", "dark_tint"]),
            accent: hex(resolved.accent_colors.control),
            automatic_accent: resolved.automatic_accent,
            dominant: dominant.map(hex).unwrap_or_default(),
            reduce_transparency: resolved.reduce_transparency,
            increase_contrast: resolved.contrast,
            reduce_motion: resolved.reduced_motion,
            tint_neutral: resolved.wallpaper_tinting.is_none() && resolved.window_tint.is_none(),
        }
    }

    fn values(&self) -> HashMap<&'static str, Value<'static>> {
        HashMap::from([
            ("scheme", self.scheme.into()),
            ("dark", (self.scheme != "light").into()),
            ("accent", self.accent.clone().into()),
            ("automatic_accent", self.automatic_accent.into()),
            ("dominant", self.dominant.clone().into()),
            ("reduce_transparency", self.reduce_transparency.into()),
            ("increase_contrast", self.increase_contrast.into()),
            ("reduce_motion", self.reduce_motion.into()),
            ("tint_neutral", self.tint_neutral.into()),
        ])
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Preferences {
    domains: Arc<Mutex<Domains>>,
    appearance: Appearance,
}

fn checked(domain: &str, key: &str) -> fdo::Result<Vec<String>> {
    if !valid_domain(domain) {
        return Err(fdo::Error::InvalidArgs(format!("domain {domain}")));
    }
    key_path(key).ok_or_else(|| fdo::Error::InvalidArgs(format!("key {key}")))
}

impl Preferences {
    async fn change(
        &self,
        emitter: &SignalEmitter<'_>,
        domain: &str,
        key: &str,
        value: Option<toml::Value>,
    ) -> fdo::Result<()> {
        let path = checked(domain, key)?;
        let keys = lock(&self.domains)
            .change(domain, &path, value)
            .map_err(|error| fdo::Error::IOError(error.to_string()))?;
        if !keys.is_empty() {
            Self::changed(emitter, domain, &keys).await?;
        }
        Ok(())
    }
}

#[zbus::interface(name = "org.malaysia.Preferences1")]
impl Preferences {
    fn read(&self, domain: &str) -> fdo::Result<String> {
        checked(domain, "read")?;
        Ok(lock(&self.domains).text(domain))
    }

    async fn write(
        &self,
        domain: &str,
        key: &str,
        value: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let value =
            parse_value(value).ok_or_else(|| fdo::Error::InvalidArgs(format!("value {value}")))?;
        self.change(&emitter, domain, key, Some(value)).await
    }

    async fn delete(
        &self,
        domain: &str,
        key: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.change(&emitter, domain, key, None).await
    }

    fn domains(&self) -> Vec<String> {
        lock(&self.domains).names()
    }

    #[zbus(property)]
    fn appearance(&self) -> HashMap<&'static str, Value<'static>> {
        self.appearance.values()
    }

    #[zbus(signal)]
    async fn changed(
        emitter: &SignalEmitter<'_>,
        domain: &str,
        keys: &[String],
    ) -> zbus::Result<()>;
}

fn changed_domains(
    domains: &Mutex<Domains>,
    events: &[AppearanceEvent],
) -> Vec<(String, Vec<String>)> {
    let mut domains = lock(domains);
    let mut changed = Vec::new();
    for event in events {
        match event {
            AppearanceEvent::Defaults(None) => return domains.reload_all(),
            AppearanceEvent::Defaults(Some(name)) => {
                if let Some(domain) = name.to_str().and_then(|name| name.strip_suffix(".domain")) {
                    changed.push((domain.to_owned(), domains.reload(domain)));
                }
            }
            AppearanceEvent::Appearance => {
                changed.push((
                    APPEARANCE_DOMAIN.to_owned(),
                    domains.reload(APPEARANCE_DOMAIN),
                ));
            }
            AppearanceEvent::Wallpaper => {}
        }
    }
    changed.retain(|(_, keys)| !keys.is_empty());
    changed
}

pub fn run() -> Result<(), Box<dyn Error>> {
    let mut watch = AppearanceWatch::new()?;
    let domains = Arc::new(Mutex::new(Domains::load()));
    let connection = zbus::blocking::connection::Builder::session()?
        .name(NAME)?
        .name(portal::NAME)?
        .serve_at(
            PATH,
            Preferences {
                domains: Arc::clone(&domains),
                appearance: Appearance::now(),
            },
        )?
        .serve_at(portal::PATH, portal::SettingsPortal)?
        .build()?;
    let preferences = connection
        .object_server()
        .interface::<_, Preferences>(PATH)?;
    let mut published = portal::settings();
    loop {
        let mut fds = [PollFd::new(watch.as_fd(), PollFlags::POLLIN)];
        match poll(&mut fds, PollTimeout::from(CLOCK_CHECK_MS)) {
            Err(Errno::EINTR) => continue,
            Err(error) => return Err(error.into()),
            Ok(_) => {}
        }
        for (domain, keys) in changed_domains(&domains, &watch.drain()?) {
            zbus::block_on(Preferences::changed(
                preferences.signal_emitter(),
                &domain,
                &keys,
            ))?;
        }
        let appearance = Appearance::now();
        if preferences.get().appearance != appearance {
            preferences.get_mut().appearance = appearance;
            zbus::block_on(
                preferences
                    .get()
                    .appearance_changed(preferences.signal_emitter()),
            )?;
        }
        published = portal::publish(&connection, &published);
    }
}
