//! Shared native decode only. The exact legacy predicates determine each bit.
use super::{decoded_address, decoded_images, decoded_stores};
use jaxe_shader::NativeProgram;
use jaxe_shader::gfx10::{Instruction, decode};

pub(super) fn classify(programs: &[NativeProgram]) -> (bool, bool, bool) {
    classify_with(programs, |code| decode(code).ok())
}

fn classify_with(
    programs: &[NativeProgram],
    mut decode_one: impl FnMut(&[u8]) -> Option<Vec<Instruction>>,
) -> (bool, bool, bool) {
    let unknown = (true, true, true);
    if programs.is_empty() {
        return unknown;
    }
    let mut flags = (false, false, false);
    for program in programs {
        let Some(code) = decode_one(&program.code) else {
            return unknown;
        };
        flags.0 = flags.0 || decoded_stores(&code);
        flags.1 = flags.1 || decoded_address(&code);
        flags.2 = flags.2 || decoded_images(&code);
        if flags == unknown {
            break;
        }
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::super::legacy_writes;
    use super::*;
    use jaxe_shader::HwStage;

    const END: u32 = 0xbf81_0000;

    fn program(words: &[u32]) -> NativeProgram {
        NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 4,
            layout: vec![],
            used: vec![],
            io: Default::default(),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    }

    #[test]
    fn orbit_live_single_decode_and_early_exit() {
        let programs = [
            program(&[END]),
            program(&[0xf020_0000, 0, END]), // image store
            program(&[0xdc70_8000, 0, END]), // global store
            program(&[END]),
        ];
        let mut calls = 0;
        let flags = classify_with(&programs, |code| {
            calls += 1;
            decode(code).ok()
        });
        assert_eq!(flags, (true, true, true));
        assert_eq!(flags, legacy_writes(&programs));
        assert_eq!(calls, 3);
    }

    #[test]
    fn orbit_live_exact_native_classification() {
        let no_writes = (false, false, false);
        let buffer = (true, false, false);
        let address = (true, true, false);
        let image = (false, false, true);
        let unknown = (true, true, true);
        assert_eq!(classify(&[]), unknown);
        for (words, expected) in [
            (&[END][..], no_writes),
            (&[0xe070_0000, 0, END], buffer),
            (&[0xf040_0000, 0, END], image),
            (&[0xf044_0000, 0, END], image),
            (&[0xf440_0000, 0, END], address),
            (&[0xf454_0000, 0, END], no_writes),
            (&[0xdc70_4000, 0, END], no_writes),
            (&[0xdc70_8000, 0, END], address),
            (&[0xbe80_2000], address),
            (&[0xe070_0000], unknown),
            (&[], unknown),
        ] {
            let programs = [program(words)];
            assert_eq!(classify(&programs), legacy_writes(&programs));
            assert_eq!(classify(&programs), expected, "{words:x?}");
        }
    }

    #[test]
    fn orbit_live_all_memory_opcode_fields_match() {
        for prefix in [
            0xdc00_0000,
            0xdc00_8000,
            0xe000_0000,
            0xf000_0000,
            0xf400_0000,
        ] {
            for op in 0..128 {
                let programs = [program(&[prefix | (op << 18), 0, END]), program(&[END])];
                assert_eq!(classify(&programs), legacy_writes(&programs));
            }
        }
    }
}
