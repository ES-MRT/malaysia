use std::f32::consts::FRAC_1_SQRT_2;

use malaysia_config::{Enhancements, FilterKind};

const BASS_HERTZ: f32 = 200.0;
const TREBLE_HERTZ: f32 = 4000.0;

pub struct Node {
    name: String,
    pub label: &'static str,
    controls: Vec<(&'static str, f32)>,
}

fn biquad(name: String, label: &'static str, frequency: f32, q: f32, gain: f32) -> Node {
    Node {
        name,
        label,
        controls: vec![("Freq", frequency), ("Q", q), ("Gain", gain)],
    }
}

fn label(kind: FilterKind) -> &'static str {
    match kind {
        FilterKind::Peaking => "bq_peaking",
        FilterKind::LowShelf => "bq_lowshelf",
        FilterKind::HighShelf => "bq_highshelf",
    }
}

pub fn nodes(settings: &Enhancements) -> Vec<Node> {
    let preamp = Node {
        name: "preamp".to_owned(),
        label: "linear",
        controls: vec![("Mult", 10f32.powf(settings.preamp / 20.0))],
    };
    let tone = [
        biquad(
            "bass".to_owned(),
            "bq_lowshelf",
            BASS_HERTZ,
            FRAC_1_SQRT_2,
            settings.bass,
        ),
        biquad(
            "treble".to_owned(),
            "bq_highshelf",
            TREBLE_HERTZ,
            FRAC_1_SQRT_2,
            settings.treble,
        ),
    ];
    let equalizer = settings
        .filters()
        .into_iter()
        .enumerate()
        .map(|(index, filter)| {
            biquad(
                format!("eq{index}"),
                label(filter.kind),
                filter.frequency,
                filter.q,
                filter.gain,
            )
        });
    std::iter::once(preamp)
        .chain(tone)
        .chain(equalizer)
        .collect()
}

pub fn controls(nodes: &[Node]) -> String {
    nodes
        .iter()
        .flat_map(|node| {
            node.controls
                .iter()
                .map(|(control, value)| format!("\"{}:{control}\" {value:?} ", node.name))
        })
        .collect()
}

pub fn config(nodes: &[Node]) -> String {
    let graph: String = nodes
        .iter()
        .map(|node| {
            let controls: String = node
                .controls
                .iter()
                .map(|(control, value)| format!("\"{control}\" = {value:?} "))
                .collect();
            format!(
                "{{ type = builtin name = {} label = {} control = {{ {controls}}} }}\n",
                node.name, node.label
            )
        })
        .collect();
    let links: String = nodes
        .windows(2)
        .map(|pair| {
            format!(
                "{{ output = \"{}:Out\" input = \"{}:In\" }}\n",
                pair[0].name, pair[1].name
            )
        })
        .collect();
    format!(
        r#"context.spa-libs = {{
audio.convert.* = audioconvert/libspa-audioconvert
support.* = support/libspa-support
}}
context.modules = [
{{ name = libpipewire-module-rt flags = [ ifexists nofail ] }}
{{ name = libpipewire-module-protocol-native }}
{{ name = libpipewire-module-client-node }}
{{ name = libpipewire-module-adapter }}
{{ name = libpipewire-module-filter-chain
args = {{
node.description = "Malaysia Sound Enhancements"
filter.graph = {{
nodes = [
{graph}]
links = [
{links}]
}}
audio.channels = 2
audio.position = [ FL FR ]
capture.props = {{
node.name = "{node}"
media.class = Audio/Sink
filter.smart = true
filter.smart.name = "{node}"
}}
playback.props = {{
node.name = "{node}.output"
node.passive = true
}}
}}
}}
]
"#,
        node = Enhancements::NODE
    )
}

#[cfg(test)]
mod tests {
    use malaysia_config::{EqualizerPreset, Filter};

    use super::*;

    fn custom(equalizer: Vec<Filter>) -> Enhancements {
        Enhancements {
            preset: EqualizerPreset::Custom,
            equalizer,
            ..Enhancements::default()
        }
    }

    #[test]
    fn the_preamp_is_a_linear_gain_and_bass_treble_and_each_band_keep_their_decibels() {
        let settings = Enhancements {
            preamp: -6.0,
            bass: 6.0,
            treble: -3.0,
            preset: EqualizerPreset::Bass,
            ..Enhancements::default()
        };
        let sent = controls(&nodes(&settings));
        assert!(sent.starts_with("\"preamp:Mult\" 0.5011872 \"bass:Freq\" 200.0 "));
        assert!(sent.contains("\"bass:Gain\" 6.0 \"treble:Freq\" 4000.0 "));
        assert!(sent.contains(
            "\"treble:Gain\" -3.0 \"eq0:Freq\" 32.0 \"eq0:Q\" 1.4142135 \"eq0:Gain\" 6.0 "
        ));
        assert!(sent.ends_with("\"eq9:Freq\" 16000.0 \"eq9:Q\" 1.4142135 \"eq9:Gain\" 0.0 "));
        let flat = controls(&nodes(&Enhancements::default()));
        assert!(flat.starts_with("\"preamp:Mult\" 1.0 "));
        assert_eq!(flat.matches("Gain\" 0.0").count(), 12);
    }

    #[test]
    fn each_filter_becomes_the_builtin_filter_of_its_type_linked_in_order_after_the_tone() {
        let shelf = |kind, frequency| Filter {
            kind,
            frequency,
            gain: 2.0,
            q: 0.7,
        };
        let graph = nodes(&custom(vec![
            shelf(FilterKind::LowShelf, 105.0),
            shelf(FilterKind::Peaking, 8800.0),
            shelf(FilterKind::HighShelf, 12000.0),
        ]));
        let labels: Vec<_> = graph.iter().map(|node| node.label).collect();
        assert_eq!(
            labels,
            [
                "linear",
                "bq_lowshelf",
                "bq_highshelf",
                "bq_lowshelf",
                "bq_peaking",
                "bq_highshelf"
            ]
        );
        let written = config(&graph);
        assert!(written.contains(
            "{ type = builtin name = eq1 label = bq_peaking control = { \"Freq\" = 8800.0 \"Q\" = 0.7 \"Gain\" = 2.0 } }\n"
        ));
        assert!(written.contains(
            "links = [\n{ output = \"preamp:Out\" input = \"bass:In\" }\n{ output = \"bass:Out\" input = \"treble:In\" }\n{ output = \"treble:Out\" input = \"eq0:In\" }\n{ output = \"eq0:Out\" input = \"eq1:In\" }\n{ output = \"eq1:Out\" input = \"eq2:In\" }\n]"
        ));
        assert!(written.contains("node.name = \"malaysia.sound-enhancements\"\nmedia.class = Audio/Sink\nfilter.smart = true"));
        assert!(
            config(&nodes(&custom(Vec::new())))
                .contains("{ output = \"bass:Out\" input = \"treble:In\" }\n]")
        );
    }
}
