pub fn appearance_indexes(xmp: &[u8]) -> Option<(usize, usize)> {
    [
        &b"apple_desktop:apr"[..],
        b"apple_desktop:h24",
        b"apple_desktop:solar",
    ]
    .into_iter()
    .find_map(|name| light_and_dark(&base64(attribute(xmp, name)?)?))
}

fn attribute<'a>(xmp: &'a [u8], name: &[u8]) -> Option<&'a [u8]> {
    let start = xmp.windows(name.len()).position(|window| window == name)? + name.len();
    let rest = &xmp[start..];
    let value = rest.strip_prefix(b"=\"").or(rest.strip_prefix(b">"))?;
    value.split(|&byte| byte == b'"' || byte == b'<').next()
}

fn base64(text: &[u8]) -> Option<Vec<u8>> {
    let sextets = text
        .iter()
        .filter(|byte| !byte.is_ascii_whitespace())
        .take_while(|&&byte| byte != b'=')
        .map(|&byte| match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        })
        .collect::<Option<Vec<u8>>>()?;
    Some(
        sextets
            .chunks(4)
            .flat_map(|chunk| {
                let bits = chunk
                    .iter()
                    .fold(0u32, |bits, &sextet| bits << 6 | u32::from(sextet))
                    << (6 * (4 - chunk.len()));
                bits.to_be_bytes()[1..chunk.len().max(1)].to_vec()
            })
            .collect(),
    )
}

fn big_endian(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0, |number, &byte| number << 8 | usize::from(byte))
}

fn light_and_dark(plist: &[u8]) -> Option<(usize, usize)> {
    if !plist.starts_with(b"bplist00") {
        return None;
    }
    let trailer = plist.get(plist.len().checked_sub(32)?..)?;
    let (offset_size, reference_size) = (usize::from(trailer[6]), usize::from(trailer[7]));
    let (top, table) = (big_endian(&trailer[16..24]), big_endian(&trailer[24..32]));
    let object = |reference: usize| {
        let at = reference.checked_mul(offset_size)?.checked_add(table)?;
        plist.get(big_endian(plist.get(at..)?.get(..offset_size)?)..)
    };
    let entries = |dictionary: &[u8]| {
        let count = match dictionary.first()? {
            &marker if marker >> 4 == 0xD && marker & 0xF != 0xF => usize::from(marker & 0xF),
            _ => return None,
        };
        let references = dictionary.get(1..1 + 2 * count * reference_size)?;
        let reference = |index: usize| {
            big_endian(&references[index * reference_size..(index + 1) * reference_size])
        };
        (0..count)
            .map(|index| {
                let key = object(reference(index))?;
                let name = match key.first()? {
                    &marker if marker >> 4 == 0x5 => key.get(1..1 + usize::from(marker & 0xF)),
                    _ => Some(&[][..]),
                }?;
                Some((name, object(reference(count + index))?))
            })
            .collect::<Option<Vec<_>>>()
    };
    let mut found = entries(object(top)?)?;
    if let Some(&(_, appearance)) = found.iter().find(|(name, _)| *name == b"ap") {
        found = entries(appearance)?;
    }
    let (mut light, mut dark) = (None, None);
    for (name, value) in found {
        let number = match value.first()? {
            &marker if marker >> 4 == 0x1 && marker & 0xF < 4 => {
                big_endian(value.get(1..1 + (1 << (marker & 0xF)))?)
            }
            _ => continue,
        };
        match name {
            b"l" => light = Some(number),
            b"d" => dark = Some(number),
            _ => {}
        }
    }
    Some((light?, dark?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN_GATE_XMP: &[u8] = br#"<rdf:Description rdf:about="" xmlns:apple_desktop="http://ns.apple.com/namespace/1.0/" apple_desktop:h24="YnBsaXN0MDDSAQIDD1J0aVJhcKMECQzSBQYHCFF0UWkjP9AAAAAAAAAQANIFBgoLIwAAAAAAAAAAEAHSBQYNDiM/6VVVVVVVVRAC0hARDghRZFFsCA0QExccHiApKzA5O0BJS1BSAAAAAAAAAQEAAAAAAAAAEgAAAAAAAAAAAAAAAAAAAFQ="/>"#;

    const SONOMA_XMP: &[u8] = br#"<rdf:Description rdf:about="" xmlns:apple_desktop="http://ns.apple.com/namespace/1.0/" apple_desktop:apr="YnBsaXN0MDDSAQIDBFFsUWQQABABCA0PERMAAAAAAAABAQAAAAAAAAAFAAAAAAAAAAAAAAAAAAAAFQ=="/>"#;

    #[test]
    fn sonoma_shows_its_first_image_in_light_and_its_second_in_dark() {
        assert_eq!(appearance_indexes(SONOMA_XMP), Some((0, 1)));
    }

    #[test]
    fn a_time_of_day_picture_takes_its_light_and_dark_images_from_its_appearance_entry() {
        assert_eq!(appearance_indexes(GOLDEN_GATE_XMP), Some((0, 2)));
    }

    #[test]
    fn a_picture_with_no_appearance_or_a_broken_plist_has_no_indexes() {
        assert_eq!(appearance_indexes(b"<rdf:Description/>"), None);
        assert_eq!(
            appearance_indexes(br#"apple_desktop:apr="YnBsaXN0MDA=""#),
            None
        );
        assert_eq!(appearance_indexes(br#"apple_desktop:apr="!!""#), None);
    }
}
