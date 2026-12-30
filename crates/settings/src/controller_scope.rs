use std::io;

use bk::prelude::*;
use config::{GameControllers, StoredValue};
use serde::Serialize;

use crate::controls::{choice_popup, use_synced};
use crate::game_controllers::{key_of, store};
use crate::localize::tr;

#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub controller: String,
    pub profile: String,
    pub app: String,
}

impl Scope {
    pub fn of(settings: &GameControllers, controller: &str, app: &str) -> Scope {
        Scope {
            controller: controller.to_owned(),
            profile: settings.profile_key(controller, app).to_owned(),
            app: app.to_owned(),
        }
    }

    pub fn store(&self, path: &[&str], value: impl Into<StoredValue>) -> io::Result<()> {
        let mut full: Vec<&str> = match self.app.is_empty() {
            true => vec!["profiles", &self.profile],
            false => vec!["apps", &self.app, "changes"],
        };
        full.extend_from_slice(path);
        store(&full, value)
    }

    pub fn choose_profile(&self, profile: &str) -> io::Result<()> {
        match self.app.is_empty() {
            true => store(&["controllers", &self.controller, "profile"], profile),
            false => store(&["apps", &self.app, "profile"], profile),
        }
    }
}

fn joined(path: &[String]) -> Vec<&str> {
    path.iter().map(String::as_str).collect()
}

pub fn path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

#[derive(PartialEq)]
pub struct ScopedSwitch {
    pub scope: Scope,
    pub path: Vec<String>,
    pub label: &'static str,
    pub on: bool,
}

impl Component for ScopedSwitch {
    fn render(&self) -> impl IntoElement {
        let (scope, path) = (self.scope.clone(), self.path.clone());
        let shown = use_synced(self.on, move |on| scope.store(&joined(&path), on));
        Switch::new(self.label, shown).size(ControlSize::Mini)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Unit {
    Percent,
    Degrees,
    Kilograms,
}

impl Unit {
    pub fn shown(self, value: f32) -> String {
        match self {
            Unit::Percent => tr!("percent", value = format!("{:.0}", value * 100.0)),
            Unit::Degrees => tr!("pad-degrees", value = format!("{value:.0}")),
            Unit::Kilograms => tr!("pad-kilograms", value = format!("{:.0}", value * 90.0)),
        }
    }
}

#[derive(PartialEq)]
pub struct ScopedSlider {
    pub scope: Scope,
    pub path: Vec<String>,
    pub label: &'static str,
    pub value: f32,
    pub range: (f32, f32),
    pub unit: Unit,
    pub ends: Option<(&'static str, &'static str)>,
}

impl Component for ScopedSlider {
    fn render(&self) -> impl IntoElement {
        let (scope, path, unit) = (self.scope.clone(), self.path.clone(), self.unit);
        let whole = unit == Unit::Degrees;
        let shown = use_synced(self.value, move |value: f32| match whole {
            true => scope.store(&joined(&path), i64::from(value.round() as i32)),
            false => scope.store(&joined(&path), f64::from((value * 100.0).round() / 100.0)),
        });
        let slider = Slider::new(self.label, shown).range(self.range.0..=self.range.1);
        let slider = match self.ends {
            Some((low, high)) => slider.labels(&[low, high]),
            None => slider,
        };
        HStack::new()
            .spacing(SPACE_2)
            .cross_align(Alignment::Center)
            .child(slider)
            .child(
                rect()
                    .width(Size::px(design::SETTINGS_EQUALIZER_VALUE + 24.0))
                    .cross_align(Alignment::End)
                    .child(Text::new(unit.shown(*shown.read()))),
            )
    }
}

#[derive(PartialEq)]
pub struct ScopedChoice<T: Copy + PartialEq + Serialize + 'static> {
    pub scope: Scope,
    pub path: Vec<String>,
    pub label: &'static str,
    pub choices: Vec<(T, &'static str)>,
    pub current: T,
}

impl<T: Copy + PartialEq + Serialize + 'static> Component for ScopedChoice<T> {
    fn render(&self) -> impl IntoElement {
        let (scope, path) = (self.scope.clone(), self.path.clone());
        choice_popup(
            self.label,
            self.choices.clone(),
            self.current,
            move |choice| scope.store(&joined(&path), key_of(choice)),
        )
    }
}
