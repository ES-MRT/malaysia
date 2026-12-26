use bk::prelude::*;
use bk::views::feedback::SheetButtons;
use malaysia_config::{PrintSettings, Printing};
use malaysia_design::PRINT_PRESET_SHEET_WIDTH;

use super::controls::Choice;
use crate::localize::tr;

#[derive(Clone, Debug, PartialEq)]
pub enum Preset {
    Default,
    LastUsed,
    Named(String),
}

pub fn row(
    mut preset: State<Preset>,
    mut settings: State<PrintSettings>,
    mut saving: State<bool>,
    mut editing: State<bool>,
) -> Row {
    let kept = Printing::load();
    let mut choices = vec![
        (Preset::Default, PrintSettings::default()),
        (Preset::LastUsed, kept.last_used),
    ];
    choices.extend(
        kept.presets
            .into_iter()
            .map(|(name, settings)| (Preset::Named(name), settings)),
    );
    let names = choices.iter().map(|(preset, _)| match preset {
        Preset::Default => tr!("print-default-settings").to_owned(),
        Preset::LastUsed => tr!("print-last-used").to_owned(),
        Preset::Named(name) => name.clone(),
    });
    let now = preset.read().clone();
    let chosen = choices.iter().position(|(preset, _)| *preset == now);
    let mut actions = vec![tr!("print-save-preset")];
    if choices
        .iter()
        .any(|(preset, _)| matches!(preset, Preset::Named(_)))
    {
        actions.push(tr!("print-edit-presets"));
    }
    Row::new(tr!("print-presets")).control(Choice {
        label: tr!("print-presets"),
        icon: None,
        names: names.collect(),
        actions,
        chosen: chosen.unwrap_or(0),
        choose: Callback::new(move |index: usize| match choices.get(index) {
            Some((chosen, kept)) => {
                settings.set(kept.clone());
                preset.set(chosen.clone());
            }
            None if index == choices.len() => saving.set(true),
            None => editing.set(true),
        }),
    })
}

#[derive(PartialEq)]
pub struct PresetSheets {
    pub preset: State<Preset>,
    pub settings: State<PrintSettings>,
    pub saving: State<bool>,
    pub editing: State<bool>,
}

impl Component for PresetSheets {
    fn render(&self) -> impl IntoElement {
        let (preset, settings) = (self.preset, self.settings);
        let (saving, editing) = (self.saving, self.editing);
        rect()
            .sheet(saving, move || {
                SavePreset {
                    preset,
                    settings,
                    open: saving,
                }
                .into_element()
            })
            .sheet(editing, move || {
                EditPresets {
                    preset,
                    open: editing,
                }
                .into_element()
            })
    }
}

#[derive(PartialEq)]
struct SavePreset {
    preset: State<Preset>,
    settings: State<PrintSettings>,
    open: State<bool>,
}

impl Component for SavePreset {
    fn render(&self) -> impl IntoElement {
        let name = use_state(String::new);
        let (mut preset, settings, mut open) = (self.preset, self.settings, self.open);
        let mut save = move || {
            let named = name.peek().trim().to_owned();
            if named.is_empty() {
                return;
            }
            match Printing::store_preset(&named, &settings.peek()) {
                Ok(()) => preset.set(Preset::Named(named)),
                Err(error) => eprintln!("the print preset was not saved: {error}"),
            }
            open.set(false);
        };
        VStack::new()
            .spacing(SPACE_3)
            .width(Size::px(PRINT_PRESET_SHEET_WIDTH))
            .child(Text::new(tr!("print-preset-name")).font(HEADLINE))
            .child(
                TextField::new(name, tr!("print-preset-name"))
                    .auto_focus(true)
                    .width(Size::fill())
                    .on_submit(move |_| save()),
            )
            .child(
                SheetButtons::new(
                    tr!("print-cancel"),
                    move |_| open.set(false),
                    tr!("print-preset-save"),
                    move |_| save(),
                )
                .confirm_disabled(name.read().trim().is_empty()),
            )
    }
}

#[derive(PartialEq)]
struct EditPresets {
    preset: State<Preset>,
    open: State<bool>,
}

impl Component for EditPresets {
    fn render(&self) -> impl IntoElement {
        let (mut preset, mut open) = (self.preset, self.open);
        let mut names = use_state(|| Printing::load().presets.into_keys().collect::<Vec<_>>());
        let rows = names.read().iter().fold(Section::new(), |section, name| {
            let removed = name.clone();
            section.row(Row::new(name.clone()).control(
                IconButton::new(Symbol::Trash, tr!("print-preset-delete")).on_press(move |_| {
                    if let Err(error) = Printing::delete_preset(&removed) {
                        return eprintln!("the print preset was not deleted: {error}");
                    }
                    names.write().retain(|name| *name != removed);
                    if *preset.peek() == Preset::Named(removed.clone()) {
                        preset.set(Preset::Default);
                    }
                }),
            ))
        });
        VStack::new()
            .spacing(SPACE_3)
            .width(Size::px(PRINT_PRESET_SHEET_WIDTH))
            .child(Form::new().section(rows))
            .child(
                HStack::new()
                    .width(Size::fill())
                    .main_align(Alignment::End)
                    .child(
                        Button::new(tr!("print-done"))
                            .style(|style| style.bordered_prominent())
                            .on_press(move |_| open.set(false)),
                    ),
            )
    }
}
