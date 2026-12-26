use smithay::backend::allocator::Modifier;
use smithay::backend::allocator::format::FormatSet;

const INTEL: u64 = 1 << 56;
const INTEL_COMPRESSED: [u64; 8] = [4, 5, 6, 7, 8, 10, 11, 12];

pub fn swapchain_formats(rendered: &FormatSet) -> FormatSet {
    rendered
        .iter()
        .copied()
        .filter(|format| !compressed_by_intel(format.modifier))
        .collect()
}

fn compressed_by_intel(modifier: Modifier) -> bool {
    INTEL_COMPRESSED
        .iter()
        .any(|code| u64::from(modifier) == INTEL | code)
}

#[cfg(test)]
mod tests {
    use smithay::backend::allocator::{Format, Fourcc};

    use super::*;

    #[test]
    fn intel_compression_is_dropped_and_every_other_layout_is_kept() {
        let amd_compressed = 0x0200000440517901;
        let kept = [0, INTEL | 1, INTEL | 2, INTEL | 9, amd_compressed].map(Modifier::from);
        let dropped = INTEL_COMPRESSED.map(|code| Modifier::from(INTEL | code));
        let format = |modifier| Format {
            code: Fourcc::Argb8888,
            modifier,
        };
        let rendered = dropped.into_iter().chain(kept).map(format).collect();
        assert!(
            swapchain_formats(&rendered)
                .into_iter()
                .eq(kept.map(format))
        );
    }
}
