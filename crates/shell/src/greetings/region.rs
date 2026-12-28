use bk::prelude::*;
use config::{INPUT_SOURCES, Keyboard, input_source_parts};
use design::{GREETINGS_COLUMN_WIDTH, GREETINGS_WIFI_LIST_HEIGHT, GREETINGS_WIFI_ROW_HEIGHT};
use services::bus::{Feed, Live, detach, run, system, use_live};
use services::computer::runs_nixos;
use services::keyboards::{Source, in_use, known, name_of};
use services::locale::{self, Region};
use services::nixos::declares_region;

use super::{list_style, store};
use crate::localize::tr;

const NIXOS_LOCALE: &str = "en_US.UTF-8";
const GLIBC_LOCALES: [(&str, &[&str]); 2] = [
    (
        "en",
        &[
            "AG", "AU", "BW", "CA", "DK", "GB", "HK", "IE", "IL", "IN", "NG", "NZ", "PH", "SC",
            "SG", "US", "ZA", "ZM", "ZW",
        ],
    ),
    (
        "es",
        &[
            "AR", "BO", "CL", "CO", "CR", "CU", "DO", "EC", "ES", "GT", "HN", "MX", "NI", "PA",
            "PE", "PR", "PY", "SV", "US", "UY", "VE",
        ],
    ),
];
const SIMULATED_REGIONS: [(&str, &str); 5] = [
    ("es_AR.UTF-8", "Argentina (español)"),
    ("es_CO.UTF-8", "Colombia (español)"),
    ("es_ES.UTF-8", "España (español)"),
    ("es_MX.UTF-8", "México (español)"),
    ("en_US.UTF-8", "United States (English)"),
];
const SIMULATED_SOURCES: [(&str, &str); 4] = [
    ("us", "English (US)"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("latam", "Spanish (Latin American)"),
];

#[derive(Clone, Default, PartialEq)]
struct Found {
    regions: Vec<Region>,
    region: Option<usize>,
    guessed: Option<usize>,
    declaration: Option<String>,
    sources: Vec<Source>,
    in_use: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Place {
    found: Live<Found>,
    pub nixos: bool,
    region: State<Vec<usize>>,
    source: State<Vec<usize>>,
    kept_region: State<Option<usize>>,
    kept_source: State<Option<String>>,
}

pub fn use_place(simulate: bool) -> Place {
    let found: Live<Found> = use_live();
    let place = Place {
        found,
        nixos: use_hook(move || simulate || runs_nixos()),
        region: use_state(Vec::new),
        source: use_state(Vec::new),
        kept_region: use_state(|| None),
        kept_source: use_state(|| None),
    };
    use_hook(move || {
        found.start(move |feed| {
            let found = match simulate {
                true => simulated(),
                false => look(tr!("greetings-language-code"), runs_nixos()),
            };
            let _ = feed.unbounded_send(Feed::Ready(found));
        })
    });
    use_side_effect(move || {
        let (mut region, mut source) = (place.region, place.source);
        if let Feed::Ready(found) = &*found.feed.read() {
            region.set(found.region.or(found.guessed).into_iter().collect());
            let used = found.in_use.first();
            let used = used.and_then(|used| found.sources.iter().position(|each| each.id == *used));
            source.set(used.into_iter().collect());
        }
    });
    place
}

fn look(language: &str, nixos: bool) -> Found {
    let mut regions = locale::regions();
    let bus = system().ok();
    let region = bus
        .as_ref()
        .and_then(|bus| locale::current_region(bus, &regions).ok().flatten());
    let country = bus.as_ref().and_then(locale::country_of_time_zone);
    let guessed = country
        .as_ref()
        .and_then(|country| locale::region_in(&regions, language, country));
    let detected = lead_with(&mut regions, region.or(guessed));
    let in_use = in_use(&Keyboard::load());
    let is_offered = |source: &Source| {
        input_source_parts(&source.id).1.is_empty() || in_use.contains(&source.id)
    };
    let mut sources: Vec<Source> = known().into_iter().filter(is_offered).collect();
    let used = in_use
        .first()
        .and_then(|used| sources.iter().position(|source| source.id == *used));
    lead_with(&mut sources, used);
    Found {
        region: region.and(detected),
        guessed: detected,
        declaration: (nixos && !declares_region())
            .then(|| missing_line(language, country.as_deref()))
            .flatten(),
        sources,
        regions,
        in_use,
    }
}

fn lead_with<T>(list: &mut [T], index: Option<usize>) -> Option<usize> {
    index.map(|index| {
        list[..=index].rotate_right(1);
        0
    })
}

fn is_new<T: PartialEq>(chosen: &T, kept: Option<&T>, found: Option<&T>) -> bool {
    kept.or(found) != Some(chosen)
}

fn missing_line(language: &str, country: Option<&str>) -> Option<String> {
    let known = GLIBC_LOCALES.iter().find(|(of, _)| *of == language);
    let exists = |country: &&str| known.is_none_or(|(_, countries)| countries.contains(country));
    let country = match (country.filter(exists), language) {
        (Some(country), _) => country.to_owned(),
        (None, "en") => "US".to_owned(),
        (None, language) => language.to_uppercase(),
    };
    let locale = format!("{language}_{country}.UTF-8");
    (locale != NIXOS_LOCALE).then(|| format!("i18n.defaultLocale = \"{locale}\";"))
}

fn simulated() -> Found {
    Found {
        regions: SIMULATED_REGIONS
            .map(|(locale, name)| Region {
                locale: locale.to_owned(),
                name: name.to_owned(),
            })
            .to_vec(),
        region: Some(3),
        sources: SIMULATED_SOURCES
            .map(|(id, name)| Source {
                id: id.to_owned(),
                name: name.to_owned(),
            })
            .to_vec(),
        in_use: vec!["latam".to_owned()],
        ..Found::default()
    }
}

impl Place {
    fn found(self) -> Found {
        match &*self.found.feed.read() {
            Feed::Ready(found) => found.clone(),
            _ => Found::default(),
        }
    }

    pub fn has_sources(self) -> bool {
        !self.found().sources.is_empty()
    }

    pub fn keep_region(self) {
        let found = self.found();
        let chosen = self.region.peek().first().copied();
        let kept = *self.kept_region.peek();
        let is_new = |index: &usize| is_new(index, kept.as_ref(), found.region.as_ref());
        if let Some(index) = chosen.filter(is_new) {
            let locale = found.regions[index].locale.clone();
            let mut kept_region = self.kept_region;
            run(
                move |bus| locale::set_region(bus, &locale),
                move |set| match set {
                    Ok(()) => kept_region.set(Some(index)),
                    Err(error) => eprintln!("{error}"),
                },
            );
        }
    }

    pub fn missing_line(self) -> Option<String> {
        self.found().declaration
    }

    pub fn keep_source(mut self, for_everyone: bool) {
        let found = self.found();
        let Some(index) = self.source.peek().first().copied() else {
            return;
        };
        let chosen = &found.sources[index].id;
        let kept = self.kept_source.peek().clone();
        if is_new(chosen, kept.as_ref(), found.in_use.first()) {
            self.kept_source.set(Some(chosen.clone()));
            if for_everyone {
                let chosen = chosen.clone();
                detach(move |bus| {
                    let (layout, variant) = input_source_parts(&chosen);
                    locale::set_keyboard(bus, layout, variant)
                });
            }
            let others = found.in_use.iter().filter(|each| *each != chosen);
            let sources: Vec<String> = std::iter::once(chosen).chain(others).cloned().collect();
            store(
                "keyboard",
                "input-sources",
                sources[..sources.len().min(INPUT_SOURCES)].to_vec(),
            );
        }
    }
}

fn choice(label: &'static str, names: Vec<String>, chosen: State<Vec<usize>>) -> impl IntoElement {
    List::new(label, names)
        .style(|_| TableStyle {
            row_height: GREETINGS_WIFI_ROW_HEIGHT,
            ..list_style()
        })
        .selection(chosen)
        .width(Size::px(GREETINGS_COLUMN_WIDTH))
        .height(Size::px(GREETINGS_WIFI_LIST_HEIGHT))
}

pub fn countries(place: Place) -> impl IntoElement {
    let names = place.found().regions.into_iter().map(|region| region.name);
    choice(tr!("greetings-country"), names.collect(), place.region)
}

pub fn keyboards(place: Place) -> impl IntoElement {
    let names = place.found().sources.into_iter().map(|source| source.name);
    choice(tr!("greetings-keyboard"), names.collect(), place.source)
}

pub fn languages(place: Place, language: &'static str) -> impl IntoElement {
    let found = place.found();
    let region = place.region.read().first().copied();
    let region = match found.declaration {
        Some(_) => None,
        None => region.and_then(|index| Some(found.regions.get(index)?.name.clone())),
    };
    let source = place.source.read().first().copied();
    let keyboard = match source.and_then(|index| found.sources.get(index)) {
        Some(source) => source.name.clone(),
        None => found
            .in_use
            .first()
            .map(|used| name_of(used, &found.sources))
            .unwrap_or_default(),
    };
    let section = Section::new()
        .row(Row::value(tr!("greetings-languages-preferred"), language))
        .row(Row::value(
            tr!("greetings-languages-country"),
            region.unwrap_or_else(|| tr!("greetings-account-not-set").to_owned()),
        ))
        .row(Row::value(tr!("greetings-languages-keyboard"), keyboard));
    let section = match (place.nixos, found.declaration) {
        (true, Some(line)) => {
            section.footer(format!("{}\n\n{line}", tr!("greetings-languages-declare")))
        }
        (true, None) => section.footer(tr!("greetings-languages-declared")),
        (false, _) => section,
    };
    Form::new()
        .style(|style| FormStyle {
            padding: [0.0; 4],
            ..style
        })
        .section(section)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nixos_is_told_the_line_it_misses_unless_its_own_default_is_right() {
        assert_eq!(
            missing_line("es", Some("MX")).as_deref(),
            Some("i18n.defaultLocale = \"es_MX.UTF-8\";")
        );
        assert_eq!(
            missing_line("es", None).as_deref(),
            Some("i18n.defaultLocale = \"es_ES.UTF-8\";")
        );
        assert_eq!(missing_line("en", Some("US")), None);
        assert_eq!(missing_line("en", None), None);
        assert_eq!(missing_line("en", Some("MX")), None);
        assert_eq!(
            missing_line("es", Some("FR")).as_deref(),
            Some("i18n.defaultLocale = \"es_ES.UTF-8\";")
        );
    }

    #[test]
    fn a_choice_is_kept_when_it_differs_from_the_last_one_kept_or_else_from_the_one_found() {
        assert!(is_new(&2, None, Some(&1)));
        assert!(!is_new(&1, None, Some(&1)));
        assert!(is_new(&1, Some(&2), Some(&1)));
        assert!(!is_new(&2, Some(&2), Some(&1)));
        assert!(is_new(&1, None, None));
    }

    #[test]
    fn what_was_found_leads_the_list_and_the_rest_keeps_its_order() {
        let mut names = ["Albanian", "Arabic", "Spanish", "Turkish"];
        assert_eq!(lead_with(&mut names, Some(2)), Some(0));
        assert_eq!(names, ["Spanish", "Albanian", "Arabic", "Turkish"]);
        assert_eq!(lead_with(&mut names, None), None);
    }
}
