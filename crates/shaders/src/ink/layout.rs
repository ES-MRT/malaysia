use config::{FluidInk, InkFlow};

use crate::solar::SolarDisplay;

const WIDEST_GAP: f32 = 0.3;

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub size: [f32; 2],
    pub zones: Vec<[f32; 4]>,
    pub members: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub plan: usize,
    pub place: [f32; 4],
    pub whole: [f32; 4],
    pub crop: [f32; 4],
}

fn main_display(displays: &[SolarDisplay]) -> usize {
    let main = displays.iter().position(|display| display.main);
    main.unwrap_or_default()
}

pub fn arranged(displays: &[SolarDisplay], ink: &FluidInk) -> (Vec<Plan>, Vec<Slice>) {
    let alone: Vec<[f32; 4]> = displays
        .iter()
        .map(|display| {
            [
                0.0,
                0.0,
                (display.size[0] / display.size[1].max(1.0)) as f32,
                1.0,
            ]
        })
        .collect();
    let main = main_display(displays);
    match ink.flow {
        _ if displays.is_empty() => (Vec::new(), Vec::new()),
        InkFlow::Continuous => {
            let gap = if ink.behind_gap { ink.gap } else { 0.0 };
            let places = places(displays, displays[main].size[1].max(1.0), gap * WIDEST_GAP);
            let far = |axis: usize| {
                let ends = places.iter().map(|place| place[axis] + place[axis + 2]);
                ends.fold(0.0, f32::max)
            };
            let size @ [width, height] = [far(0), far(1)];
            let slices = places
                .iter()
                .map(|&place @ [x, y, across, down]| Slice {
                    plan: 0,
                    place,
                    whole: [0.0, 0.0, width, height],
                    crop: [x / width, y / height, across / width, down / height],
                })
                .collect();
            let plan = Plan {
                size,
                zones: places,
                members: (0..displays.len()).collect(),
            };
            (vec![plan], slices)
        }
        InkFlow::Separate => (0..)
            .zip(alone)
            .map(|(index, place)| (plan(place, vec![index]), slice(index, place, place)))
            .unzip(),
        InkFlow::Same => {
            let shared = alone[main];
            let slices = alone.iter().map(|place| slice(0, *place, shared)).collect();
            let members = std::iter::once(main)
                .chain((0..displays.len()).filter(|index| *index != main))
                .collect();
            (vec![plan(shared, members)], slices)
        }
    }
}

fn plan(place @ [_, _, width, height]: [f32; 4], members: Vec<usize>) -> Plan {
    Plan {
        size: [width, height],
        zones: vec![place],
        members,
    }
}

fn slice(plan: usize, place: [f32; 4], shared: [f32; 4]) -> Slice {
    let shape = place[2] / shared[2];
    let (width, height) = (shape.min(1.0), (1.0 / shape).min(1.0));
    Slice {
        plan,
        place,
        whole: place,
        crop: [(1.0 - width) / 2.0, (1.0 - height) / 2.0, width, height],
    }
}

fn places(displays: &[SolarDisplay], unit: f64, gap: f32) -> Vec<[f32; 4]> {
    let [across, down] = [0, 1].map(|axis| {
        let first = displays.iter().map(|display| display.at[axis]);
        let first = first.fold(f64::INFINITY, f64::min);
        let ranks = ranks(displays, axis);
        let along = displays.iter().zip(ranks).map(|(display, rank)| {
            let at = ((display.at[axis] - first) / unit) as f32 + rank as f32 * gap;
            (at, (display.size[axis] / unit) as f32)
        });
        along.collect::<Vec<_>>()
    });
    across
        .into_iter()
        .zip(down)
        .map(|((x, width), (y, height))| [x, y, width, height])
        .collect()
}

fn ranks(displays: &[SolarDisplay], axis: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..displays.len()).collect();
    order.sort_by(|a, b| displays[*a].at[axis].total_cmp(&displays[*b].at[axis]));
    let mut ranks = vec![0; displays.len()];
    for &index in &order {
        let start = displays[index].at[axis];
        let before = displays
            .iter()
            .zip(&ranks)
            .filter(|(other, _)| other.at[axis] + other.size[axis] <= start);
        let rank = before.map(|(_, rank)| rank + 1).max();
        ranks[index] = rank.unwrap_or_default();
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk() -> Vec<SolarDisplay> {
        let display = |id, main, at, size| SolarDisplay {
            id,
            identity: id.to_string(),
            main,
            at,
            size,
        };
        vec![
            display(1, false, [-1000.0, 500.0], [1000.0, 500.0]),
            display(2, true, [0.0, 0.0], [2000.0, 1000.0]),
        ]
    }

    #[test]
    fn one_ink_goes_on_from_a_display_to_the_next_one_in_heights_of_the_main_one() {
        let (plans, slices) = arranged(&desk(), &FluidInk::default());
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].size, [3.0, 1.0]);
        assert_eq!(slices[0].place, [0.0, 0.5, 1.0, 0.5]);
        assert_eq!(slices[1].place, [1.0, 0.0, 2.0, 1.0]);
        assert_eq!(slices[0].crop[0] + slices[0].crop[2], slices[1].crop[0]);
    }

    #[test]
    fn an_ink_behind_the_gap_only_moves_the_displays_apart() {
        let ink = FluidInk {
            behind_gap: true,
            gap: 1.0,
            ..FluidInk::default()
        };
        let (plans, slices) = arranged(&desk(), &ink);
        assert_eq!(plans[0].size, [3.0 + WIDEST_GAP, 1.0]);
        assert_eq!(slices[1].place, [1.0 + WIDEST_GAP, 0.0, 2.0, 1.0]);
    }

    #[test]
    fn separate_inks_have_the_shape_of_their_display_and_the_same_one_is_cropped() {
        let shown = |flow| {
            let ink = FluidInk {
                flow,
                ..FluidInk::default()
            };
            arranged(&desk(), &ink)
        };
        let (plans, slices) = shown(InkFlow::Separate);
        assert_eq!(plans.len(), 2);
        assert!(
            slices
                .iter()
                .all(|slice| slice.crop == [0.0, 0.0, 1.0, 1.0])
        );
        let mut desk = desk();
        desk[0].size = [1000.0, 1000.0];
        let ink = FluidInk {
            flow: InkFlow::Same,
            ..FluidInk::default()
        };
        let (plans, slices) = arranged(&desk, &ink);
        assert_eq!(plans[0].size, [2.0, 1.0]);
        assert_eq!(slices[0].crop, [0.25, 0.0, 0.5, 1.0]);
        assert_eq!(slices[1].crop, [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn no_display_has_no_ink() {
        assert_eq!(
            arranged(&[], &FluidInk::default()),
            (Vec::new(), Vec::new())
        );
    }
}
