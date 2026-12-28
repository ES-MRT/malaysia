use bk::prelude::*;
use config::{LockCustom, LockDisplay, LockScreen, SongPlace, WidgetKind};

use crate::controls::{saved, use_synced};
use crate::localize::tr;
use crate::lock_preview::edit_on_screen;
use crate::lock_scene::Look;

const ON_MAIN: [LockDisplay; 3] = [
    LockDisplay::LikeMain,
    LockDisplay::OverSong,
    LockDisplay::Player,
];
const ON_OTHERS: [LockDisplay; 6] = [
    LockDisplay::LikeMain,
    LockDisplay::OverSong,
    LockDisplay::Clock,
    LockDisplay::Wallpaper,
    LockDisplay::Player,
    LockDisplay::Continued,
];
const SONG_WIDGETS: [WidgetKind; 2] = [WidgetKind::Vinyl, WidgetKind::Cover];

pub fn section(mut section: Section, look: &Look, all: State<bool>) -> Section {
    let settings = &look.settings;
    let custom = &settings.custom;
    let identities: Vec<String> = look
        .displays
        .iter()
        .map(|shown| shown.identity.clone())
        .collect();
    let names: Vec<String> = look.displays.iter().map(|one| one.name.clone()).collect();
    let shown: Vec<LockDisplay> = (0..identities.len())
        .map(|index| custom.shown_at(index, &identities))
        .collect();
    for (index, name) in names.iter().enumerate() {
        let row = Row::new(name.clone()).control(DisplayChoice {
            index,
            names: names.clone(),
            identities: identities.clone(),
            chosen: match custom.displays.get(&identities[index]) {
                Some(_) => shown[index],
                None => LockDisplay::LikeMain,
            },
            continues: index > 0 && shown[index - 1].plays(),
            all,
        });
        section = section.row(match index {
            0 => row.detail(tr!("lock-main-display-detail")),
            _ => row,
        });
    }
    let has_player = shown.iter().any(|shown| shown.plays());
    let mut widgets = custom.row.iter().chain(&custom.loose);
    let has_song = custom.song != SongPlace::Hidden
        || widgets.any(|widget| SONG_WIDGETS.contains(&widget.kind));
    if has_player && has_song && !shown[0].plays() {
        let main = names[0].clone();
        let remove = Button::new(tr!("lock-remove-song", display = main.clone()))
            .on_press(|_| remove_song_from_main());
        section =
            section.row(Row::new(tr!("lock-main-also-shows-song", display = main)).control(remove));
    }
    if has_player {
        let arrange = Button::new(tr!("lock-arrange-player")).on_press(|_| edit_on_screen());
        section = section.row(
            Row::new(tr!("lock-shows-player"))
                .detail(tr!("lock-player-detail"))
                .control(arrange),
        );
    }
    section
}

fn remove_song_from_main() {
    let mut custom = LockScreen::load().custom;
    custom.song = SongPlace::Hidden;
    for widgets in [&mut custom.row, &mut custom.loose] {
        widgets.retain(|widget| !SONG_WIDGETS.contains(&widget.kind));
    }
    let _ = saved("custom.song", LockScreen::store_custom(&custom));
}

fn without_broken_continuations(custom: &mut LockCustom, displays: &[String]) {
    for (index, name) in displays.iter().enumerate() {
        let continued = Some(&LockDisplay::Continued);
        if custom.displays.get(name) == continued && !custom.shown_at(index, displays).plays() {
            custom.displays.insert(name.clone(), LockDisplay::Clock);
        }
    }
}

fn store(displays: &[String], index: usize, shown: LockDisplay) -> std::io::Result<()> {
    let mut custom = LockScreen::load().custom;
    let name = displays[index].clone();
    match shown {
        LockDisplay::LikeMain => custom.displays.remove(&name),
        _ => custom.displays.insert(name, shown),
    };
    without_broken_continuations(&mut custom, displays);
    saved("custom.displays", LockScreen::store_custom(&custom))
}

#[derive(PartialEq)]
struct DisplayChoice {
    index: usize,
    names: Vec<String>,
    identities: Vec<String>,
    chosen: LockDisplay,
    continues: bool,
    all: State<bool>,
}

impl DisplayChoice {
    fn label(&self, choice: LockDisplay) -> String {
        match choice {
            LockDisplay::LikeMain if self.index == 0 => tr!("lock-shows-clock-widgets").to_owned(),
            LockDisplay::LikeMain => tr!("lock-shows-like-main", display = self.names[0].clone()),
            LockDisplay::OverSong => tr!("lock-shows-over-song").to_owned(),
            LockDisplay::Clock => tr!("lock-shows-clock").to_owned(),
            LockDisplay::Wallpaper => tr!("lock-shows-wallpaper").to_owned(),
            LockDisplay::Player => tr!("lock-shows-player").to_owned(),
            LockDisplay::Continued => {
                let before = self.names[self.index - 1].clone();
                tr!("lock-shows-continued", display = before)
            }
        }
    }
}

impl Component for DisplayChoice {
    fn render(&self) -> impl IntoElement {
        let choices: &'static [LockDisplay] = match self.index {
            0 => &ON_MAIN,
            _ => &ON_OTHERS,
        };
        let chosen = choices.iter().position(|choice| *choice == self.chosen);
        let identities = self.identities.clone();
        let (index, all) = (self.index, self.all);
        let selection = use_synced(chosen.unwrap_or_default(), move |chosen: usize| {
            let mut all = all;
            all.set_if_modified(true);
            store(&identities, index, choices[chosen])
        });
        let popup = PopUpButton::new(self.names[self.index].clone(), selection);
        choices.iter().fold(popup, |popup, choice| {
            let label = self.label(*choice);
            match choice {
                LockDisplay::Continued if !self.continues => popup.disabled_item(label),
                _ => popup.item(label),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use config::LockDisplay::*;

    #[test]
    fn a_display_only_continues_one_that_still_shows_the_player() {
        let displays = ["one", "two", "three", "four"].map(str::to_owned);
        let settled = |kept: [LockDisplay; 4]| {
            let mut custom = LockCustom {
                displays: displays.iter().cloned().zip(kept).collect(),
                ..LockCustom::default()
            };
            without_broken_continuations(&mut custom, &displays);
            displays.each_ref().map(|name| custom.displays[name])
        };
        let whole = [LikeMain, Player, Continued, Continued];
        assert_eq!(settled(whole), whole);
        let like_main = [Player, LikeMain, Continued, Clock];
        assert_eq!(settled(like_main), like_main);
        assert_eq!(
            settled([LikeMain, Wallpaper, Continued, Continued]),
            [LikeMain, Wallpaper, Clock, Clock]
        );
    }
}
