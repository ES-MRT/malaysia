const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

pub fn largest_png(icns: &[u8]) -> Option<&[u8]> {
    let mut rest = icns.strip_prefix(b"icns")?.get(4..)?;
    let mut largest: Option<(u32, &[u8])> = None;
    while let Some(header) = rest.get(..8) {
        let length = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let Some(picture) = rest.get(8..length) else {
            break;
        };
        rest = &rest[length..];
        let width = picture
            .strip_prefix(PNG_SIGNATURE)
            .and_then(|chunks| chunks.get(8..12))
            .map(|width| u32::from_be_bytes([width[0], width[1], width[2], width[3]]));
        if let Some(width) = width
            && largest.is_none_or(|(widest, _)| width > widest)
        {
            largest = Some((width, picture));
        }
    }
    largest.map(|(_, picture)| picture)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32) -> Vec<u8> {
        let mut png = PNG_SIGNATURE.to_vec();
        png.extend_from_slice(&[0, 0, 0, 13]);
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&width.to_be_bytes());
        png.extend_from_slice(&width.to_be_bytes());
        png
    }

    fn icns(pictures: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut file = b"icns\0\0\0\0".to_vec();
        for (kind, picture) in pictures {
            file.extend_from_slice(*kind);
            file.extend_from_slice(&(picture.len() as u32 + 8).to_be_bytes());
            file.extend_from_slice(picture);
        }
        file
    }

    #[test]
    fn the_widest_png_picture_is_taken_and_packed_bitmaps_are_passed_over() {
        let file = icns(&[
            (b"ic07", &png(128)),
            (b"il32", &[1, 2, 3]),
            (b"ic09", &png(512)),
            (b"ic08", &png(256)),
        ]);
        assert_eq!(largest_png(&file), Some(png(512).as_slice()));
    }

    #[test]
    fn a_file_without_png_pictures_or_with_a_cut_one_gives_what_was_whole() {
        assert_eq!(largest_png(&icns(&[(b"il32", &[1, 2, 3])])), None);
        assert_eq!(largest_png(b"not an icon"), None);
        let mut cut = icns(&[(b"ic07", &png(128)), (b"ic09", &png(512))]);
        cut.truncate(cut.len() - 4);
        assert_eq!(largest_png(&cut), Some(png(128).as_slice()));
        assert_eq!(largest_png(b"icns\0\0\0\0ic07\0\0\0\x02"), None);
    }
}
