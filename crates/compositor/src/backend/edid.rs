use crate::backend::refresh::{EDID_DESCRIPTOR_LENGTH, EDID_DESCRIPTORS};

const EDID_NAME: u8 = 0xFC;
const EDID_SERIAL: u8 = 0xFF;
const EDID_TEXT: std::ops::Range<usize> = 5..18;
const EDID_BLOCK: usize = 128;
const DISPLAY_ID: u8 = 0x70;
const DISPLAY_ID_2: u8 = 0x20;
const DISPLAY_ID_TELEVISION: u8 = 4;
const DISPLAY_ID_2_TELEVISION: u8 = 3;
const CTA: u8 = 0x02;
const CTA_BLOCKS: usize = 4;
const CTA_LENGTH: u8 = 0b11111;
const CTA_EXTENDED: u8 = 7;
const CTA_COLORIMETRY: u8 = 5;
const CTA_HDR: u8 = 6;
const BT2020_RGB: u8 = 1 << 7;
const PQ: u8 = 1 << 2;
const UNSAID_PEAK: u16 = 1_000;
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

pub fn name(edid: &[u8]) -> Option<String> {
    text(edid, EDID_NAME).filter(|name| !name.is_empty())
}

pub fn television(edid: &[u8]) -> bool {
    edid.as_chunks::<EDID_BLOCK>()
        .0
        .iter()
        .skip(1)
        .any(|block| {
            block[0] == DISPLAY_ID
                && match block[1] >= DISPLAY_ID_2 {
                    true => block[3] == DISPLAY_ID_2_TELEVISION,
                    false => block[3] == DISPLAY_ID_TELEVISION,
                }
        })
}

fn extended(block: &[u8; EDID_BLOCK], wanted: u8) -> Option<&[u8]> {
    let end = usize::from(block[2]).min(EDID_BLOCK - 1);
    let mut blocks = block.get(CTA_BLOCKS..end).filter(|_| block[0] == CTA)?;
    while let Some((header, rest)) = blocks.split_first() {
        let (data, others) = rest.split_at_checked(usize::from(header & CTA_LENGTH))?;
        match data.split_first() {
            Some((tag, data)) if header >> 5 == CTA_EXTENDED && *tag == wanted => {
                return Some(data);
            }
            _ => blocks = others,
        }
    }
    None
}

pub fn hdr_peak(edid: &[u8]) -> Option<u16> {
    let (blocks, _) = edid.as_chunks::<EDID_BLOCK>();
    let find = |tag| blocks.iter().skip(1).find_map(|block| extended(block, tag));
    let has = |data: &[u8], flag| data.first().is_some_and(|flags| flags & flag != 0);
    let range = find(CTA_HDR).filter(|range| has(range, PQ))?;
    find(CTA_COLORIMETRY).filter(|colors| has(colors, BT2020_RGB))?;
    let peak = range.get(2).filter(|code| **code != 0);
    Some(peak.map_or(UNSAID_PEAK, |code| {
        (50.0 * (f32::from(*code) / 32.0).exp2()).round() as u16
    }))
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
    fn a_television_is_only_what_its_display_id_block_says_is_one() {
        let mut edid = vec![0; 2 * EDID_BLOCK];
        assert!(!television(&edid));
        edid[EDID_BLOCK..EDID_BLOCK + 4].copy_from_slice(&[DISPLAY_ID, 0x20, 0, 3]);
        assert!(television(&edid));
        edid[EDID_BLOCK + 1] = 0x13;
        assert!(!television(&edid));
        edid[EDID_BLOCK + 3] = 4;
        assert!(television(&edid));
    }

    #[test]
    fn hdr_needs_pq_and_bt2020_and_its_peak_is_the_one_the_monitor_says() {
        let mut edid = vec![0; 2 * EDID_BLOCK];
        let blocks = [
            0x23, 0x09, 0x07, 0x07, 0xE3, 0x05, 0x80, 0x00, 0xE6, 0x06, 0x05, 0x01, 0x8B, 0x73,
            0x12,
        ];
        edid[EDID_BLOCK..EDID_BLOCK + 3].copy_from_slice(&[CTA, 3, 4 + blocks.len() as u8]);
        edid[EDID_BLOCK + 4..][..blocks.len()].copy_from_slice(&blocks);
        assert_eq!(hdr_peak(&edid), Some(1_015));
        edid[EDID_BLOCK + 4 + 12] = 0;
        assert_eq!(hdr_peak(&edid), Some(UNSAID_PEAK));
        edid[EDID_BLOCK + 4 + 6] = 0;
        assert_eq!(hdr_peak(&edid), None);
        edid[EDID_BLOCK + 4] = 0x3F;
        assert_eq!(hdr_peak(&edid), None);
    }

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
