#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arch {
    X86_64,
    I386,
    Arm64,
    Arm,
    Ppc,
    Ppc64,
}

const CPU_TYPES: [(u32, Arch, &str); 6] = [
    (0x0100_0007, Arch::X86_64, "x86_64"),
    (7, Arch::I386, "i386"),
    (0x0100_000c, Arch::Arm64, "arm64"),
    (12, Arch::Arm, "arm"),
    (18, Arch::Ppc, "ppc"),
    (0x0100_0012, Arch::Ppc64, "ppc64"),
];
const FIRST_JAVA_CLASS_VERSION: u32 = 45;
pub const HEADER_BYTES: u64 = 4096;

impl Arch {
    pub fn name(self) -> &'static str {
        CPU_TYPES
            .iter()
            .find(|(_, arch, _)| *arch == self)
            .map_or("", |(.., name)| name)
    }
}

pub fn architectures(start: &[u8]) -> Vec<Arch> {
    let word = |at: usize, big_endian: bool| {
        let bytes = start.get(at..at + 4)?.try_into().ok()?;
        Some(match big_endian {
            true => u32::from_be_bytes(bytes),
            false => u32::from_le_bytes(bytes),
        })
    };
    let arch = |cpu_type: Option<u32>| {
        CPU_TYPES
            .iter()
            .find(|(known, ..)| Some(*known) == cpu_type)
            .map(|(_, arch, _)| *arch)
    };
    match word(0, true) {
        Some(0xfeed_face | 0xfeed_facf) => arch(word(4, true)).into_iter().collect(),
        Some(0xcefa_edfe | 0xcffa_edfe) => arch(word(4, false)).into_iter().collect(),
        Some(magic @ (0xcafe_babe | 0xcafe_babf)) => {
            let slice_bytes = if magic == 0xcafe_babe { 20 } else { 32 };
            let slices = word(4, true)
                .filter(|count| *count < FIRST_JAVA_CLASS_VERSION)
                .unwrap_or(0) as usize;
            (0..slices)
                .filter_map(|nth| arch(word(8 + nth * slice_bytes, true)))
                .collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thin_program_names_its_one_processor_in_either_byte_order() {
        assert_eq!(
            architectures(&[0xcf, 0xfa, 0xed, 0xfe, 0x0c, 0, 0, 1]),
            [Arch::Arm64]
        );
        assert_eq!(
            architectures(&[0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1]),
            [Arch::X86_64]
        );
        assert_eq!(
            architectures(&[0xfe, 0xed, 0xfa, 0xce, 0, 0, 0, 18]),
            [Arch::Ppc]
        );
    }

    #[test]
    fn a_universal_program_names_every_slice_and_a_java_class_none() {
        let mut fat = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2];
        fat.extend_from_slice(&[1, 0, 0, 7]);
        fat.extend_from_slice(&[0; 16]);
        fat.extend_from_slice(&[1, 0, 0, 12]);
        fat.extend_from_slice(&[0; 16]);
        assert_eq!(architectures(&fat), [Arch::X86_64, Arch::Arm64]);
        assert!(architectures(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 52, 1, 0, 0, 7]).is_empty());
    }

    #[test]
    fn a_script_or_a_cut_file_is_no_mach_o_program() {
        assert!(architectures(b"#!/bin/sh\n").is_empty());
        assert!(architectures(&[0xcf, 0xfa, 0xed]).is_empty());
        assert!(architectures(&[0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 2]).is_empty());
    }
}
