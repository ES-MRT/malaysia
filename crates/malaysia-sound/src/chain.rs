use std::f32::consts::FRAC_1_SQRT_2;
use std::path::Path;

use malaysia_config::{Enhancements, FilterKind};

const BASS_HERTZ: f32 = 200.0;
const TREBLE_HERTZ: f32 = 4000.0;
const CHANNELS: [&str; 2] = ["L", "R"];
const EFFECTS: &str = "malaysia_effects";
const SURROUND_GAIN: f32 = 0.79;
const SPEAKERS: [(&str, &str, bool); 8] = [
    ("FL", "H0e030a.wav", true),
    ("FR", "H0e030a.wav", false),
    ("FC", "H0e000a.wav", false),
    ("LFE", "H0e000a.wav", false),
    ("RL", "H0e135a.wav", true),
    ("RR", "H0e135a.wav", false),
    ("SL", "H0e090a.wav", true),
    ("SR", "H0e090a.wav", false),
];

pub struct Node {
    name: String,
    pub label: &'static str,
    controls: Vec<(&'static str, f32)>,
}

impl Node {
    fn copies(&self) -> &'static [&'static str] {
        match self.label == EFFECTS {
            true => &[""],
            false => &CHANNELS,
        }
    }

    fn port(&self, channel: &str, side: &str) -> String {
        match self.label == EFFECTS {
            true => format!("{}:{side}{channel}", self.name),
            false => format!("{}{channel}:{side}", self.name),
        }
    }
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
        controls: vec![("Mult", 10f32.powf(settings.preamp_gain() / 20.0))],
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
    let effects = Node {
        name: "effects".to_owned(),
        label: EFFECTS,
        controls: vec![
            ("Boost", settings.boost / 100.0),
            ("Night", f32::from(settings.night)),
            ("Clarity", settings.clarity / 100.0),
            ("Ambience", settings.ambience / 100.0),
        ],
    };
    std::iter::once(preamp)
        .chain(tone)
        .chain(equalizer)
        .chain(std::iter::once(effects))
        .collect()
}

pub fn controls(nodes: &[Node]) -> String {
    nodes
        .iter()
        .flat_map(|node| {
            node.copies().iter().flat_map(move |copy| {
                node.controls.iter().map(move |(control, value)| {
                    format!("\"{}{copy}:{control}\" {value:?} ", node.name)
                })
            })
        })
        .collect()
}

fn surround(responses: &Path, first: &Node) -> [String; 4] {
    let mut graph = String::new();
    let mut links = String::new();
    for (ear, name) in CHANNELS.iter().enumerate() {
        graph += &format!("{{ type = builtin name = ear{name} label = mixer }}\n");
        links += &format!(
            "{{ output = \"ear{name}:Out\" input = \"{}\" }}\n",
            first.port(name, "In")
        );
        for (index, (speaker, response, on_the_left)) in SPEAKERS.iter().enumerate() {
            let file = responses.join(response);
            let channel = ear ^ usize::from(*on_the_left);
            graph += &format!(
                "{{ type = builtin name = {speaker}to{name} label = convolver config = {{ filename = {file:?} channel = {channel} gain = {SURROUND_GAIN} }} }}\n"
            );
            links += &format!(
                "{{ output = \"{speaker}:Out\" input = \"{speaker}to{name}:In\" }}\n{{ output = \"{speaker}to{name}:Out\" input = \"ear{name}:In {}\" }}\n",
                index + 1
            );
        }
    }
    let speakers =
        |written: fn(&str) -> String| SPEAKERS.map(|(speaker, ..)| written(speaker)).concat();
    graph += &speakers(|speaker| format!("{{ type = builtin name = {speaker} label = copy }}\n"));
    [
        graph,
        links,
        speakers(|speaker| format!("\"{speaker}:In\" ")),
        format!(
            "audio.channels = {}\naudio.position = [ {}]\n",
            SPEAKERS.len(),
            speakers(|speaker| format!("{speaker} "))
        ),
    ]
}

pub fn config(nodes: &[Node], plugin: &Path, responses: Option<&Path>) -> String {
    let graph: String = nodes
        .iter()
        .flat_map(|node| {
            let controls: String = node
                .controls
                .iter()
                .map(|(control, value)| format!("\"{control}\" = {value:?} "))
                .collect();
            let kind = match node.label == EFFECTS {
                true => format!("ladspa plugin = \"{}\"", plugin.display()),
                false => "builtin".to_owned(),
            };
            node.copies().iter().map(move |copy| {
                format!(
                    "{{ type = {kind} name = {}{copy} label = {} control = {{ {controls}}} }}\n",
                    node.name, node.label
                )
            })
        })
        .collect();
    let links: String = nodes
        .windows(2)
        .flat_map(|pair| {
            CHANNELS.map(|channel| {
                format!(
                    "{{ output = \"{}\" input = \"{}\" }}\n",
                    pair[0].port(channel, "Out"),
                    pair[1].port(channel, "In")
                )
            })
        })
        .collect();
    let ends = |node: &Node, side| {
        CHANNELS
            .map(|channel| format!("\"{}\" ", node.port(channel, side)))
            .concat()
    };
    let outputs = ends(&nodes[nodes.len() - 1], "Out");
    let [speakers, wires, inputs, layout] = match responses {
        Some(responses) => surround(responses, &nodes[0]),
        None => [
            String::new(),
            String::new(),
            ends(&nodes[0], "In"),
            String::new(),
        ],
    };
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
{speakers}{graph}]
links = [
{wires}{links}]
inputs = [ {inputs}]
outputs = [ {outputs}]
}}
audio.channels = 2
audio.position = [ FL FR ]
capture.props = {{
{layout}node.name = "{node}"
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
    fn each_channel_gets_the_preamp_as_a_linear_gain_and_bass_treble_and_each_band_in_decibels() {
        let settings = Enhancements {
            preamp: -6.0,
            bass: 6.0,
            treble: -3.0,
            ..Enhancements::default().with_band(0, 6.0)
        };
        let sent = controls(&nodes(&settings));
        assert!(sent.starts_with(
            "\"preampL:Mult\" 0.5011872 \"preampR:Mult\" 0.5011872 \"bassL:Freq\" 200.0 "
        ));
        assert!(sent.contains("\"bassL:Gain\" 6.0 \"bassR:Freq\" 200.0 "));
        assert!(sent.contains("\"bassR:Gain\" 6.0 \"trebleL:Freq\" 4000.0 "));
        assert!(sent.contains(
            "\"trebleR:Gain\" -3.0 \"eq0L:Freq\" 32.0 \"eq0L:Q\" 1.4142135 \"eq0L:Gain\" 6.0 "
        ));
        assert!(sent.contains("\"eq9R:Freq\" 16000.0 \"eq9R:Q\" 1.4142135 \"eq9R:Gain\" 0.0 "));
        let flat = controls(&nodes(&Enhancements::default()));
        assert!(flat.starts_with("\"preampL:Mult\" 1.0 \"preampR:Mult\" 1.0 "));
        assert_eq!(flat.matches("Gain\" 0.0").count(), 24);
    }

    #[test]
    fn boost_night_mode_clarity_and_ambience_reach_the_effects_plugin_once_as_fractions() {
        let settings = Enhancements {
            boost: 125.0,
            night: true,
            clarity: 45.0,
            ambience: 30.0,
            ..Enhancements::default()
        };
        assert!(controls(&nodes(&settings)).ends_with(
            "\"effects:Boost\" 1.25 \"effects:Night\" 1.0 \"effects:Clarity\" 0.45 \"effects:Ambience\" 0.3 "
        ));
        assert!(controls(&nodes(&Enhancements::default())).ends_with(
            "\"effects:Boost\" 1.0 \"effects:Night\" 0.0 \"effects:Clarity\" 0.0 \"effects:Ambience\" 0.0 "
        ));
    }

    #[test]
    fn each_filter_is_a_builtin_filter_per_channel_linked_in_order_and_the_plugin_ends_both() {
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
                "bq_highshelf",
                "malaysia_effects"
            ]
        );
        let written = config(&graph, Path::new("/lib/libmalaysia_effects.so"), None);
        assert!(written.contains(
            "{ type = builtin name = eq1L label = bq_peaking control = { \"Freq\" = 8800.0 \"Q\" = 0.7 \"Gain\" = 2.0 } }\n{ type = builtin name = eq1R label = bq_peaking "
        ));
        assert!(written.contains(
            "{ type = ladspa plugin = \"/lib/libmalaysia_effects.so\" name = effects label = malaysia_effects control = { \"Boost\" = 1.0 \"Night\" = 0.0 \"Clarity\" = 0.0 \"Ambience\" = 0.0 } }\n]"
        ));
        assert!(written.contains(
            "links = [\n{ output = \"preampL:Out\" input = \"bassL:In\" }\n{ output = \"preampR:Out\" input = \"bassR:In\" }\n{ output = \"bassL:Out\" input = \"trebleL:In\" }\n"
        ));
        assert!(written.contains(
            "{ output = \"eq2L:Out\" input = \"effects:InL\" }\n{ output = \"eq2R:Out\" input = \"effects:InR\" }\n]\ninputs = [ \"preampL:In\" \"preampR:In\" ]\noutputs = [ \"effects:OutL\" \"effects:OutR\" ]\n"
        ));
        assert!(written.contains("node.name = \"malaysia.sound-enhancements\"\nmedia.class = Audio/Sink\nfilter.smart = true"));
        assert!(
            config(&nodes(&custom(Vec::new())), Path::new("/plugin.so"), None)
                .contains("{ output = \"trebleR:Out\" input = \"effects:InR\" }\n]")
        );
    }

    #[test]
    fn surround_takes_eight_speakers_and_each_reaches_both_ears_with_its_two_responses_swapped_on_the_left()
     {
        let graph = nodes(&Enhancements::default());
        let written = config(
            &graph,
            Path::new("/plugin.so"),
            Some(Path::new("/surround")),
        );
        assert!(written.contains(
            "inputs = [ \"FL:In\" \"FR:In\" \"FC:In\" \"LFE:In\" \"RL:In\" \"RR:In\" \"SL:In\" \"SR:In\" ]\n"
        ));
        assert!(written.contains(
            "capture.props = {\naudio.channels = 8\naudio.position = [ FL FR FC LFE RL RR SL SR ]\nnode.name"
        ));
        assert_eq!(written.matches("label = convolver").count(), 16);
        assert!(written.contains(
            "name = FLtoL label = convolver config = { filename = \"/surround/H0e030a.wav\" channel = 1 gain = 0.79 }"
        ));
        assert!(written.contains(
            "name = FLtoR label = convolver config = { filename = \"/surround/H0e030a.wav\" channel = 0 gain = 0.79 }"
        ));
        assert!(written.contains(
            "name = SRtoR label = convolver config = { filename = \"/surround/H0e090a.wav\" channel = 1 gain = 0.79 }"
        ));
        assert!(written.contains(
            "{ output = \"SR:Out\" input = \"SRtoR:In\" }\n{ output = \"SRtoR:Out\" input = \"earR:In 8\" }\n"
        ));
        assert!(written.contains("{ output = \"earL:Out\" input = \"preampL:In\" }\n"));
        let plain = config(&graph, Path::new("/plugin.so"), None);
        assert!(!plain.contains("convolver") && !plain.contains("audio.channels = 8"));
    }
}
