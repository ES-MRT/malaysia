use crate::backend::refresh::{EDID_DESCRIPTOR_LENGTH, EDID_DESCRIPTORS};

const EDID_NAME: u8 = 0xFC;
const EDID_SERIAL: u8 = 0xFF;
const EDID_TEXT: std::ops::Range<usize> = 5..18;
const PNP_LETTER_BITS: u16 = 5;
const PNP_LETTER_MASK: u16 = 0b11111;

pub struct Names {
    pub make: String,
    pub model: String,
    pub serial: String,
}

pub fn names(edid: &[u8]) -> Option<Names> {
    let vendor = u16::from_be_bytes([*edid.get(8)?, *edid.get(9)?]);
    let make = [2, 1, 0]
        .map(|letter| {
            let code = (vendor >> (letter * PNP_LETTER_BITS)) & PNP_LETTER_MASK;
            char::from(b'@' + code as u8)
        })
        .iter()
        .collect();
    let product = u16::from_le_bytes([*edid.get(10)?, *edid.get(11)?]);
    let number = u32::from_le_bytes([
        *edid.get(12)?,
        *edid.get(13)?,
        *edid.get(14)?,
        *edid.get(15)?,
    ]);
    Some(Names {
        make,
        model: text(edid, EDID_NAME).unwrap_or_else(|| format!("0x{product:04x}")),
        serial: text(edid, EDID_SERIAL)
            .or_else(|| (number != 0).then(|| format!("0x{number:08x}")))
            .unwrap_or_default(),
    })
}

fn text(edid: &[u8], tag: u8) -> Option<String> {
    edid.get(EDID_DESCRIPTORS)?
        .as_chunks::<EDID_DESCRIPTOR_LENGTH>()
        .0
        .iter()
        .find(|descriptor| descriptor[..3] == [0, 0, 0] && descriptor[3] == tag)
        .map(|descriptor| {
            String::from_utf8_lossy(&descriptor[EDID_TEXT])
                .split('\n')
                .next()
                .unwrap_or_default()
                .trim()
                .to_owned()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_is_named_by_its_pnp_vendor_its_name_and_its_serial_text_or_number() {
        let mut edid = vec![0; 128];
        edid[8..10].copy_from_slice(&[0x06, 0xB3]);
        edid[10..12].copy_from_slice(&[0x2B, 0x0A]);
        edid[12..16].copy_from_slice(&[0x78, 0x56, 0x34, 0x12]);
        let named = names(&edid).unwrap();
        assert_eq!(named.make, "AUS");
        assert_eq!(named.model, "0x0a2b");
        assert_eq!(named.serial, "0x12345678");
        edid[72..77].copy_from_slice(&[0, 0, 0, EDID_NAME, 0]);
        edid[77..90].copy_from_slice(b"VG27WQ3B\n    ");
        edid[90..95].copy_from_slice(&[0, 0, 0, EDID_SERIAL, 0]);
        edid[95..108].copy_from_slice(b"T6LMTF141794\n");
        let named = names(&edid).unwrap();
        assert_eq!(named.model, "VG27WQ3B");
        assert_eq!(named.serial, "T6LMTF141794");
    }
}
