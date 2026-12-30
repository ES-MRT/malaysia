use crate::codes::{ABS_RX, ABS_RY, ABS_RZ, ABS_THROTTLE, ABS_Y, ABS_Z};
use crate::evdev::Id;

pub const UNKNOWN_STYLE: u8 = 1;

const MODELS: &[(u16, &[u16], u8)] = &[
    (0x046d, &[0xc294, 0xc295, 0xc298], 1),
    (
        0x046d,
        &[
            0xc299, 0xc29a, 0xc29b, 0xc24f, 0xc260, 0xc262, 0xc266, 0xc267, 0xc26d, 0xc26e,
        ],
        2,
    ),
    (0x046d, &[0xc268, 0xc272], 6),
    (0x044f, &[0xb65d, 0xb677], 1),
    (
        0x044f,
        &[
            0xb65e, 0xb66d, 0xb66e, 0xb66f, 0xb669, 0xb689, 0xb692, 0xb696,
        ],
        2,
    ),
    (
        0x0eb7,
        &[
            0x0001, 0x0004, 0x0005, 0x0006, 0x0007, 0x0011, 0x0020, 0x0e03,
        ],
        6,
    ),
    (
        0x346e,
        &[
            0x0000, 0x0002, 0x0004, 0x0005, 0x0006, 0x0010, 0x0012, 0x0014, 0x0015, 0x0016,
        ],
        6,
    ),
    (0x0483, &[0x0522, 0xa355], 6),
    (0x3670, &[0x0500, 0x0501, 0x0502], 6),
    (0x3416, &[0x0301, 0x0302], 6),
    (0x2433, &[0xf300, 0xf301, 0xf303, 0xf306], 6),
    (0x11ff, &[0x3245], 2),
    (0x11ff, &[0x1212], 6),
];

const PEDALS: &[(u16, &[u16], [u16; 3])] = &[
    (
        0x046d,
        &[
            0xc20e, 0xc262, 0xc26e, 0xc293, 0xc294, 0xc295, 0xc298, 0xc29a, 0xc29c, 0xca03,
        ],
        [ABS_Y, ABS_Z, ABS_RZ],
    ),
    (0x046d, &[0xc268, 0xc272], [ABS_RX, ABS_RY, ABS_RZ]),
    (
        0x044f,
        &[0xb677, 0xb67f, 0xb696],
        [ABS_RZ, ABS_Y, ABS_THROTTLE],
    ),
    (0x044f, &[0xb66a], [ABS_Y, ABS_Z, ABS_RZ]),
];

pub fn throttle_brake_and_clutch(id: Id) -> Option<[u16; 3]> {
    PEDALS
        .iter()
        .find(|(vendor, products, _)| *vendor == id.vendor && products.contains(&id.product))
        .map(|(.., axes)| *axes)
}

pub fn style(id: Id) -> Option<u8> {
    MODELS
        .iter()
        .find(|(vendor, products, _)| *vendor == id.vendor && products.contains(&id.product))
        .map(|(.., style)| *style)
}
