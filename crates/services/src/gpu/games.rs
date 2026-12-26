use super::{Brand, Card, Kind};

pub fn for_games<'cards>(cards: &'cards [Card], chosen: &str) -> Option<&'cards Card> {
    let of = |kind: Kind| cards.iter().find(|card| card.kind == kind);
    let powerful = |card: &&Card| matches!(card.kind, Kind::Discrete | Kind::External);
    let desktop = cards.first();
    cards
        .iter()
        .find(|card| card.id == chosen)
        .or(desktop.filter(powerful))
        .or_else(|| of(Kind::Discrete))
        .or_else(|| of(Kind::External))
        .or(desktop)
}

pub fn environment(cards: &[Card], chosen: &str) -> Vec<String> {
    let Some(card) = for_games(cards, chosen) else {
        return Vec::new();
    };
    if cards.len() < 2 || !card.is_pci() || (card.draws_desktop && card.id != chosen) {
        return Vec::new();
    }
    let address = card.id.replace([':', '.'], "_");
    if card.driver == "nvidia" {
        return vec![
            "__NV_PRIME_RENDER_OFFLOAD=1".to_owned(),
            "__GLX_VENDOR_LIBRARY_NAME=nvidia".to_owned(),
            "__VK_LAYER_NV_optimus=NVIDIA_only".to_owned(),
            "VK_LOADER_DRIVERS_SELECT=*nvidia*".to_owned(),
            format!("DRI_PRIME=pci-{address}!"),
        ];
    }
    let vulkan = match card.brand {
        Brand::Amd => Some("*radeon*"),
        Brand::Intel => Some("*intel*"),
        Brand::Nvidia | Brand::Other => None,
    };
    let other_library = cards.iter().any(|card| card.driver == "nvidia");
    [
        Some(format!("DRI_PRIME=pci-{address}")),
        vulkan.map(|drivers| format!("VK_LOADER_DRIVERS_SELECT={drivers}")),
        other_library.then(|| "__GLX_VENDOR_LIBRARY_NAME=mesa".to_owned()),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::super::detect;
    use super::super::fixtures::Tree;
    use super::*;

    fn four_cards() -> Vec<Card> {
        let tree = Tree::new();
        let nvidia = [("vendor", "0x10de"), ("device", "0x2684")];
        tree.card(
            0,
            "pci0000:00/0000:00:02.0",
            Some("i915"),
            &[("vendor", "0x8086"), ("device", "0x4680")],
        );
        tree.card(
            1,
            "pci0000:00/0000:00:01.0/0000:01:00.0",
            Some("nvidia"),
            &nvidia,
        );
        tree.card(
            2,
            "pci0000:00/0000:00:03.0/0000:02:00.0",
            Some("nvidia"),
            &nvidia,
        );
        tree.card(
            3,
            "pci0000:00/0000:00:07.0/0000:2c:00.0",
            Some("amdgpu"),
            &[
                ("vendor", "0x1002"),
                ("device", "0x7480"),
                ("removable", "removable"),
            ],
        );
        tree.write("sys/bus/pci/slots/2/address", "0000:02:00\n");
        let mut cards = detect(&tree.0);
        cards.sort_by_key(|card| card.id.clone());
        cards[0].draws_desktop = true;
        cards
    }

    #[test]
    fn equal_cards_are_numbered_in_order_and_a_discrete_one_tells_its_slot() {
        let shown: Vec<_> = four_cards()
            .into_iter()
            .map(|card| (card.id, card.number, card.slot))
            .collect();
        let slot = Some("2".to_owned());
        assert_eq!(
            shown,
            [
                ("0000:00:02.0".to_owned(), None, None),
                ("0000:01:00.0".to_owned(), Some(1), None),
                ("0000:02:00.0".to_owned(), Some(2), slot),
                ("0000:2c:00.0".to_owned(), None, None),
            ]
        );
    }

    #[test]
    fn automatic_and_a_card_that_left_take_a_discrete_one_unless_the_desktop_has_it() {
        let mut cards = four_cards();
        let id = |cards: &[Card], chosen| for_games(cards, chosen).unwrap().id.clone();
        assert_eq!(id(&cards, "automatic"), "0000:01:00.0");
        assert_eq!(id(&cards, "0000:99:00.0"), "0000:01:00.0");
        assert_eq!(id(&cards, "0000:2c:00.0"), "0000:2c:00.0");
        cards[0].draws_desktop = false;
        cards.swap(0, 3);
        cards[0].draws_desktop = true;
        assert_eq!(id(&cards, "automatic"), "0000:2c:00.0");
        assert!(environment(&cards, "automatic").is_empty());
        assert!(environment(&cards[..1], "0000:2c:00.0").is_empty());
    }

    #[test]
    fn a_game_gets_the_variables_of_the_library_that_runs_its_card() {
        let cards = four_cards();
        assert_eq!(
            environment(&cards, "0000:2c:00.0"),
            [
                "DRI_PRIME=pci-0000_2c_00_0",
                "VK_LOADER_DRIVERS_SELECT=*radeon*",
                "__GLX_VENDOR_LIBRARY_NAME=mesa",
            ]
        );
        let second = environment(&cards, "0000:02:00.0");
        assert!(second.contains(&"DRI_PRIME=pci-0000_02_00_0!".to_owned()));
        assert!(second.contains(&"__NV_PRIME_RENDER_OFFLOAD=1".to_owned()));
    }
}
