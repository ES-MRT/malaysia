use ctappearance::preferences::{Setting, ValueKind};

use crate::Wallpaper;

impl Wallpaper {
    pub const SETTINGS: &[Setting] = &[
        Setting::new(
            "own-on-lock",
            ValueKind::Switch,
            "Whether the lock screen shows a wallpaper of its own, kept in lock and in lock.display by display id with the same keys as this domain, in place of the desktop's.",
        ),
        Setting::new(
            "picture",
            ValueKind::Text,
            "Path of the wallpaper (a picture, video or shader: .heic, .png, .jpg, .mp4, .mov, .frag…) on every Desktop without its own.",
        ),
        Setting::new(
            "color",
            ValueKind::List,
            "A plain color wallpaper as [red, green, blue] from 0 to 255, shown instead of picture when both are set.",
        ),
        Setting::new(
            "fluid-ink.shown",
            ValueKind::Switch,
            "The Fluid Ink wallpaper, ink that flows in water, shows instead of picture and color.",
        ),
        Setting::new(
            "fluid-ink.palette",
            ValueKind::Choice(&[
                "seven-to-three",
                "nanami",
                "black-flash",
                "lagoon",
                "ember",
                "orchard",
                "dusk",
                "custom",
            ]),
            "The colors of Fluid Ink: a palette, or custom for inks and background.",
        ),
        Setting::new(
            "fluid-ink.inks",
            ValueKind::List,
            "The inks of the custom palette, one to six, each as [red, green, blue].",
        ),
        Setting::new(
            "fluid-ink.background",
            ValueKind::List,
            "The background of the custom palette as [red, green, blue]: ink on paper over a light one, glowing ink over a dark one.",
        ),
        Setting::new(
            "fluid-ink.swirl",
            ValueKind::Number(0.0, 1.0),
            "How much Fluid Ink spins its small whirls up, from 0 (calm) to 1.",
        ),
        Setting::new(
            "fluid-ink.appearance",
            ValueKind::Choice(&["automatic", "light", "dark"]),
            "Fluid Ink on paper (light) or glowing (dark); automatic follows the system. A custom background decides on its own.",
        ),
        Setting::new(
            "fluid-ink.same-colors",
            ValueKind::Switch,
            "Every display shows the same ink colors; off, each one its own from fluid-ink.displays.",
        ),
        Setting::new(
            "fluid-ink.displays",
            ValueKind::Table,
            "The palette, inks and background of the displays with colors of their own, by display.",
        ),
        Setting::new(
            "fluid-ink.speed",
            ValueKind::Number(0.25, 2.0),
            "How fast the ink moves: 1 is its own pace.",
        ),
        Setting::new(
            "fluid-ink.amount",
            ValueKind::Number(0.0, 1.0),
            "How much ink the brushes leave.",
        ),
        Setting::new(
            "fluid-ink.lasting",
            ValueKind::Number(0.0, 1.0),
            "How long the ink takes to fade.",
        ),
        Setting::new(
            "fluid-ink.follows-pointer",
            ValueKind::Switch,
            "The pointer stirs the ink.",
        ),
        Setting::new(
            "fluid-ink.detail",
            ValueKind::Choice(&["automatic", "low", "medium", "high"]),
            "How fine the ink is; automatic chooses for the computer.",
        ),
        Setting::new(
            "fluid-ink.flow",
            ValueKind::Choice(&["continuous", "separate", "same"]),
            "With several displays: one ink that goes on from one to the next, one in each, or the same in all.",
        ),
        Setting::new(
            "fluid-ink.crossing",
            ValueKind::Choice(&["blend", "carry", "cut"]),
            "Where two displays with other colors meet: the colors blend, the ink carries its own, or they change at the edge.",
        ),
        Setting::new(
            "fluid-ink.blend-width",
            ValueKind::Number(0.0, 1.0),
            "How wide the blend between two displays is.",
        ),
        Setting::new(
            "fluid-ink.behind-gap",
            ValueKind::Switch,
            "The ink takes as long to reach the next display as if it passed behind the gap between them.",
        ),
        Setting::new(
            "fluid-ink.gap",
            ValueKind::Number(0.0, 1.0),
            "The size of that gap.",
        ),
        Setting::new(
            "fluid-ink.now",
            ValueKind::Choice(&["drop", "clear"]),
            "Something the ink does once; the wallpaper removes it.",
        ),
        Setting::new(
            "solar-system.shown",
            ValueKind::Switch,
            "The Solar System wallpaper, planets and their sky drawn in dots, shows instead of picture and color.",
        ),
        Setting::new(
            "solar-system.place",
            ValueKind::Choice(&[
                "whole-system",
                "sun",
                "mercury",
                "venus",
                "earth",
                "mars",
                "jupiter",
                "saturn",
                "uranus",
                "neptune",
                "moon",
                "from-the-moon",
                "asteroid-belt",
            ]),
            "Where the Solar System is seen from; the camera flies there.",
        ),
        Setting::new(
            "solar-system.displays",
            ValueKind::Table,
            "The displays with a view or colors of their own, by display; the others continue the space of the main one.",
        ),
        Setting::new(
            "solar-system.palette",
            ValueKind::Choice(&["space", "bone", "ember", "harbor", "phosphor", "custom"]),
            "The colors of space, or two inks: dark on light by day and light on dark by night.",
        ),
        Setting::new(
            "solar-system.sky",
            ValueKind::List,
            "The sky of the custom palette, as [red, green, blue].",
        ),
        Setting::new(
            "solar-system.dots",
            ValueKind::List,
            "The dots of the custom palette, as [red, green, blue].",
        ),
        Setting::new(
            "solar-system.camera",
            ValueKind::Choice(&["still", "drift", "orbit", "free"]),
            "Whether the camera stays, sways a little, goes around, or stays where it was flown to.",
        ),
        Setting::new(
            "solar-system.turn",
            ValueKind::Number(-3.2, 3.2),
            "How far the camera is turned around the place, in radians.",
        ),
        Setting::new(
            "solar-system.tilt",
            ValueKind::Number(-1.5, 1.5),
            "How far the camera is raised or lowered, in radians.",
        ),
        Setting::new(
            "solar-system.zoom",
            ValueKind::Number(-2.0, 3.0),
            "How close the camera is, each step twice as close.",
        ),
        Setting::new(
            "solar-system.flown",
            ValueKind::List,
            "How far the free camera is from its place, as [right, up, ahead].",
        ),
        Setting::new(
            "solar-system.orbits",
            ValueKind::Choice(&["multicolor", "white", "single", "custom", "hidden"]),
            "The lines of the orbits: one color for each planet, white, orbit-color for all, orbit-colors or none.",
        ),
        Setting::new(
            "solar-system.orbit-color",
            ValueKind::List,
            "The color of single orbits, as [red, green, blue].",
        ),
        Setting::new(
            "solar-system.orbit-colors",
            ValueKind::List,
            "The colors of custom orbits from Mercury to Neptune, each as [red, green, blue].",
        ),
        Setting::new(
            "solar-system.names",
            ValueKind::Choice(&["always", "hover", "hidden"]),
            "When the names of spacecraft and landing places show.",
        ),
        Setting::new(
            "solar-system.craft",
            ValueKind::Switch,
            "Real telescopes and probes go around their planets.",
        ),
        Setting::new(
            "solar-system.speed",
            ValueKind::Number(0.0, 20.0),
            "How many times faster than usual the planets turn, from 0 (stopped).",
        ),
        Setting::new(
            "solar-system.events",
            ValueKind::Switch,
            "Comets, eclipses, flares and rarer things happen at random.",
        ),
        Setting::new(
            "solar-system.natural",
            ValueKind::Switch,
            "Only what really happens in space, without the events of fantasy.",
        ),
        Setting::new(
            "solar-system.often",
            ValueKind::Choice(&["few", "normal", "many"]),
            "How often the events happen.",
        ),
        Setting::new(
            "solar-system.lasting",
            ValueKind::Choice(&["half", "normal", "double", "quadruple"]),
            "How long the events last.",
        ),
        Setting::new(
            "solar-system.event-options",
            ValueKind::Table,
            "What one event has of its own, by its name: on, often and lasting.",
        ),
        Setting::new(
            "solar-system.notices",
            ValueKind::Switch,
            "Made in Heaven and an Incursion send joke notifications.",
        ),
        Setting::new(
            "solar-system.scenes",
            ValueKind::Choice(&["everywhere", "from-each-place", "main-display"]),
            "With several displays, how Made in Heaven and an Incursion show: spread over all, seen from the place of each, or only on the main one.",
        ),
        Setting::new(
            "solar-system.explore",
            ValueKind::Switch,
            "Covers the desktop to move the camera with the pointer. The wallpaper removes it.",
        ),
        Setting::new(
            "solar-system.now",
            ValueKind::Choice(&[
                "comet",
                "wormhole",
                "eye",
                "cosmic-horror",
                "star-of-bethlehem",
                "magi",
                "lady-of-the-sun",
                "nova",
                "lightning",
                "flare",
                "manhole-cover",
                "mug",
                "probe",
                "kryptonian-ship",
                "saiyan-pod",
                "incursion",
                "constellation",
                "made-in-heaven",
                "solar-eclipse",
                "lunar-eclipse",
            ]),
            "Something that happens now; the wallpaper removes the key once it starts.",
        ),
        Setting::new(
            "custom-colors",
            ValueKind::List,
            "Plain colors added in Settings, each [red, green, blue] from 0 to 255.",
        ),
        Setting::new(
            "appearance",
            ValueKind::Choice(&["automatic", "light", "dark"]),
            "Which variant of a light and dark wallpaper shows.",
        ),
        Setting::new(
            "scale",
            ValueKind::Choice(&["fill", "fit", "stretch", "center", "custom"]),
            "How the picture fits the screen; custom shows crop.",
        ),
        Setting::new(
            "crop",
            ValueKind::List,
            "With scale custom, the part of the picture shown, as [x, y, width, height] from 0 to 1.",
        ),
        Setting::new(
            "paused",
            ValueKind::Switch,
            "A video or animated wallpaper is paused, and so is the shader over it. Unset, only Fluid Ink and the Solar System are, while no shader is over them.",
        ),
        Setting::new(
            "shader",
            ValueKind::Text,
            "The effect drawn over the wallpaper, whichever it is: none, snow, rain, black-hole, sun or the path of a .frag file of ~/.local/share/malaysia/shaders.",
        ),
        Setting::new(
            "snow.detail",
            ValueKind::Choice(&["automatic", "low", "medium", "high"]),
            "How many flakes and frames the snow may use: automatic starts high and goes down when the computer falls behind, on battery and in Low Power Mode.",
        ),
        Setting::new(
            "snow.weather",
            ValueKind::Choice(&["changing", "flurries", "snowfall", "storm"]),
            "How it snows: changing goes at random from clear spells to storms; the others stay.",
        ),
        Setting::new(
            "snow.changes",
            ValueKind::Choice(&["calm", "normal", "quick"]),
            "How often a changing weather goes to the next one.",
        ),
        Setting::new(
            "snow.least-amount",
            ValueKind::Number(0.0, 1.0),
            "How many flakes fall at the least, in a clear spell, from 0 (none) to amount.",
        ),
        Setting::new(
            "snow.amount",
            ValueKind::Number(0.0, 1.0),
            "How many flakes fall at the most, in the strongest storm, from 0 (none) to 1.",
        ),
        Setting::new(
            "snow.wind",
            ValueKind::Number(0.0, 1.0),
            "How strongly the wind and its gusts carry the snow, from 0 (still air) to 1.",
        ),
        Setting::new(
            "snow.kind",
            ValueKind::Choice(&["dry", "normal", "wet"]),
            "Dry snow has small flakes that fly in the wind and piles up little; wet snow has large ones that the wind hardly moves and piles up higher.",
        ),
        Setting::new(
            "snow.melting",
            ValueKind::Choice(&["fast", "slow", "never"]),
            "How the snow that settled melts.",
        ),
        Setting::new(
            "snow.settles",
            ValueKind::Switch,
            "Snow piles up on the windows and the Dock, not only at the bottom of the screen.",
        ),
        Setting::new(
            "snow.with-windows",
            ValueKind::Switch,
            "The snow on a window or the Dock is drawn with it, in front of the widgets, the desktop's icons and the windows behind; off, it is part of the wallpaper.",
        ),
        Setting::new(
            "snow.follows-pointer",
            ValueKind::Switch,
            "The pointer pushes the flakes away and sweeps the snow it touches.",
        ),
        Setting::new(
            "rain.detail",
            ValueKind::Choice(&["automatic", "low", "medium", "high"]),
            "How many drops and frames the rain may use: automatic starts high and goes down when the computer falls behind, on battery and in Low Power Mode.",
        ),
        Setting::new(
            "rain.weather",
            ValueKind::Choice(&["changing", "drizzle", "steady", "downpour"]),
            "How it rains: changing goes at random from dry spells to downpours; the others stay.",
        ),
        Setting::new(
            "rain.amount",
            ValueKind::Number(0.0, 1.0),
            "How much it rains, from 0 (not at all) to 1.",
        ),
        Setting::new(
            "rain.size",
            ValueKind::Number(0.0, 1.0),
            "How large the drops are, from 0 (half as wide) to 1 (twice as wide).",
        ),
        Setting::new(
            "rain.fog",
            ValueKind::Number(0.0, 1.0),
            "How much the glass mists up where no drop has passed, from 0 (clear) to 1.",
        ),
        Setting::new(
            "rain.fall",
            ValueKind::Number(0.0, 1.0),
            "How fast the heavy drops slide down.",
        ),
        Setting::new(
            "rain.wind",
            ValueKind::Number(0.0, 1.0),
            "How strongly the wind and its gusts push the rain, from 0 (still air) to 1.",
        ),
        Setting::new(
            "rain.drying",
            ValueKind::Number(0.0, 1.0),
            "How soon the drops dry and the glass mists up again behind them.",
        ),
        Setting::new(
            "rain.settles",
            ValueKind::Switch,
            "Water gathers on the windows and the Dock and runs off their sides, not only at the bottom of the screen.",
        ),
        Setting::new(
            "rain.runs-down-sides",
            ValueKind::Switch,
            "The water that runs off a window or the Dock clings to its sides on the way down; needs rain.settles.",
        ),
        Setting::new(
            "rain.over-windows",
            ValueKind::Switch,
            "Drops also hit the front of the windows and slide down it.",
        ),
        Setting::new(
            "rain.follows-pointer",
            ValueKind::Switch,
            "The pointer wipes the mist and the drops it touches.",
        ),
        Setting::new(
            "black-hole.behind",
            ValueKind::Choice(&["wallpaper", "stars", "full-sky", "vortex", "black"]),
            "What shows behind the black holes; all but wallpaper hide the chosen one.",
        ),
        Setting::new(
            "black-hole.light",
            ValueKind::List,
            "The color of the light of the disc and the ring as [red, green, blue] from 0 to 255; without it, the color of the wallpaper while it shows behind.",
        ),
        Setting::new(
            "black-hole.size",
            ValueKind::Number(0.0, 1.0),
            "How large a black hole is on the screen; with several, each one is drawn smaller so that they fit.",
        ),
        Setting::new(
            "black-hole.density",
            ValueKind::Number(0.0, 1.0),
            "How much mass it has for its size: a dense one bends more what is behind and its gas is thicker.",
        ),
        Setting::new(
            "black-hole.bend",
            ValueKind::Number(0.0, 1.0),
            "How much the wallpaper or the stars behind bend around it, from 0 (not at all) to 1 (as gravity does).",
        ),
        Setting::new(
            "black-hole.tilt",
            ValueKind::Number(0.0, 1.0),
            "From where the disc is seen: 0 from below, 0.5 edge-on, 1 from above.",
        ),
        Setting::new(
            "black-hole.disc-shown",
            ValueKind::Switch,
            "The disc of gas shows; off, only the hole and what it bends.",
        ),
        Setting::new(
            "black-hole.disc",
            ValueKind::Number(0.0, 1.0),
            "How far out the disc reaches.",
        ),
        Setting::new(
            "black-hole.brightness",
            ValueKind::Number(0.0, 1.0),
            "How bright its light is.",
        ),
        Setting::new(
            "black-hole.beamed",
            ValueKind::Switch,
            "The side of the disc that turns towards you shines more, as in reality.",
        ),
        Setting::new(
            "black-hole.living",
            ValueKind::Number(0.0, 1.0),
            "How much comets, rings, arms and sparks move at random in the disc, from 0 (a calm disc).",
        ),
        Setting::new(
            "black-hole.unstable",
            ValueKind::Number(0.0, 1.0),
            "How much its light fails, swells and bursts, from 0 (steady).",
        ),
        Setting::new(
            "black-hole.grain",
            ValueKind::Number(0.0, 1.0),
            "How broken in pieces the gas is, from 0 (smooth) to 1.",
        ),
        Setting::new(
            "black-hole.path",
            ValueKind::Choice(&["still", "wander", "stay-on-screen", "bounce"]),
            "Whether it stays, wanders and at times leaves by one side and comes back by another, wanders without leaving, or bounces off the edges and changes color.",
        ),
        Setting::new(
            "black-hole.speed",
            ValueKind::Number(0.0, 1.0),
            "How fast it moves along its path.",
        ),
        Setting::new(
            "black-hole.place",
            ValueKind::List,
            "Where the middle of the only hole is as [across, down], each from 0 to 1 of the screen, or of all the displays with spread together.",
        ),
        Setting::new(
            "black-hole.holes",
            ValueKind::List,
            "The black holes when there are several, at most 99, each {id, place, own}; own is a table with a look of its own, and without it the hole uses the general one.",
        ),
        Setting::new(
            "black-hole.spread",
            ValueKind::Choice(&["same", "together", "own"]),
            "With several displays: the same holes on every one, holes that share all of them as one space, or the holes of each one from black-hole.displays.",
        ),
        Setting::new(
            "black-hole.hidden-on",
            ValueKind::List,
            "The displays without black holes, by display.",
        ),
        Setting::new(
            "black-hole.displays",
            ValueKind::Table,
            "The holes and options of each display with spread own, by display.",
        ),
        Setting::new(
            "black-hole.weather",
            ValueKind::Choice(&["none", "snow", "rain"]),
            "The snow or the rain that falls in front of the black holes.",
        ),
        Setting::new(
            "black-hole.cinematic",
            ValueKind::Switch,
            "Whether a black hole appears from a star that grows and bursts, instead of just growing.",
        ),
        Setting::new(
            "black-hole.now",
            ValueKind::Choice(&["birth"]),
            "The holes go and are born again from a star; the wallpaper removes it.",
        ),
        Setting::new(
            "shader-options",
            ValueKind::Table,
            "What was chosen in Options… for the sun, under sun, and for each added shader, by its file name.",
        ),
        Setting::new(
            "photos",
            ValueKind::List,
            "Pictures added in Settings › Wallpaper, as paths.",
        ),
        Setting::new(
            "folders",
            ValueKind::List,
            "Folders whose pictures Settings › Wallpaper offers, as paths.",
        ),
        Setting::new(
            "shuffle",
            ValueKind::Text,
            "Shuffles the wallpaper among a pool: colors, photos, folder:<path> or collection:<name>; unset keeps one wallpaper.",
        ),
        Setting::new(
            "shuffle-every",
            ValueKind::Choice(&["login", "hourly", "daily"]),
            "How often a shuffled wallpaper changes.",
        ),
        Setting::new(
            "shuffled-at",
            ValueKind::Integer(0, i64::MAX),
            "Unix time of the last shuffle; the wallpaper keeps it.",
        )
        .read_only(),
        Setting::new(
            "collections",
            ValueKind::List,
            "Named collections for shuffle, each {name, folders, images}.",
        ),
    ];
}
