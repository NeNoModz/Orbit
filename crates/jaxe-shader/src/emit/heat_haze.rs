//! Opt-in heat haze patch adapted from ByBogdy/victory-bogdy v2.4.0 c04aca8,
//! GPL-3.0; donor NOTICE attributes the postfx implementation to Darner /
//! VIda (TrustNo1, GPL-3.0 / GPL-3.0-or-later, release v2026.12.04.01).
//! Dark edges are not ported: the final composite has existing replacement
//! variants that read the gradient, and removing it from the exposure grid
//! alone would cause mismatched local-exposure values.
//! Only the heat-haze path is ported. Existing replacement shaders,
//! vignette and DOF behavior are not changed.

use crate::gfx10::{self, Fields, Operand};
use crate::native::{HwStage, NativeProgram};

fn contiguous(window: &[gfx10::Instruction]) -> bool {
    window.windows(2).all(|w| w[0].offset + 4 * w[0].words.len() == w[1].offset)
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> Option<T> {
    let only = matches.next()?;
    matches.next().is_none().then_some(only)
}

fn valid_target(insns: &[gfx10::Instruction], at: usize, rel: u32) -> bool {
    insns.binary_search_by_key(&(at + 4 + 4 * rel as usize), |i| i.offset).is_ok()
}

pub(super) fn requested() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var("JAXE_HEAT_HAZE").as_deref() == Ok("off"))
}

pub(super) fn named(container: &[u8], stage: HwStage) -> bool {
    let has = |name: &[u8]| container.windows(name.len()).any(|w| w == name);
    container.len() <= 16384 && match stage {
        HwStage::Ps => has(b"EarlyComposite_HeatHaze"),
        HwStage::Cs => has(b"ApplyDiffusionInScattering_HeatHaze"),
        _ => false,
    }
}

/// Only named, uniquely matched programs without overlapping console patches
/// or existing code rewrites are eligible. Do not change the original container.
pub(super) fn patch_for(container: &[u8], native: &NativeProgram, baseline_rules: [u8;32]) -> Option<(usize,u32)> {
    patch_for_requested(requested(), container, native, baseline_rules)
}

fn patch_for_requested(off: bool, container: &[u8], native: &NativeProgram, baseline_rules: [u8;32]) -> Option<(usize,u32)> {
    if !off || baseline_rules != super::by_hash::NO_RULES || !named(container, native.stage) {
        return None;
    }
    // Exclude even rules that only apply during the wave32 fallback.
    let fnv = super::by_hash::code_key(&native.code);
    if super::by_hash::CODE.iter().any(|r| r.len == native.code.len() && r.fnv == fnv) {
        return None;
    }
    let patch = heat_haze_patch(native)?;
    if let crate::native::StageIo::Ps { patches, .. } = &native.io {
        if patches.iter().any(|p| (p.offset as usize * 4..(p.offset as usize + p.code.len()) * 4).contains(&patch.0)) {
            return None;
        }
    }
    Some(patch)
}

pub(super) fn apply(native: &mut NativeProgram, patch: (usize,u32)) {
    native.code[patch.0..patch.0+4].copy_from_slice(&patch.1.to_le_bytes());
}

/// Heat haze (`JAXE_HEAT_HAZE=off`) in `PS_EarlyComposite_HeatHaze_*`: the
/// four early-composite variants (`Simple`, `Double`, and their `Downsample`
/// counterparts) test the heat-haze intensity constants at CB offset `0x118`,
/// preload the undistorted `(uv.x, uv.y)` into the export VGPRs, and guard
/// the entire 8-sample spherical-noise UV distortion block with
/// `s_cbranch_vccnz +rel16`. Turning that conditional branch into an
/// unconditional `s_branch +rel16` takes the shader's own built-in no-haze
/// fast path, exporting clean undistorted UVs while leaving the rest of the
/// early composite intact.
fn early_composite_heat_haze_branch(native: &NativeProgram) -> Option<(usize, u32)> {
    if native.stage != HwStage::Ps {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    unique(insns.windows(11).filter_map(|w| {
        if !contiguous(w) { return None; }
        let [load, wait, or, cmp, csel, mov_f, vcmp, mov_y, mov_x, andn2, branch] = w else {
            return None;
        };
        if load.name() != Some("s_buffer_load_dwordx2")
            || wait.name() != Some("s_waitcnt")
            || or.name() != Some("s_or_b32")
            || cmp.name() != Some("s_cmp_lg_u32")
            || csel.name() != Some("s_cselect_b32")
            || mov_f.name() != Some("v_mov_b32")
            || vcmp.name() != Some("v_cmp_eq_u32")
            || mov_y.name() != Some("v_mov_b32")
            || mov_x.name() != Some("v_mov_b32")
            || andn2.name() != Some("s_andn2_b64")
            || branch.name() != Some("s_cbranch_vccnz")
        {
            return None;
        }
        let Fields::Smem {
            data: Some(Operand::Scalar { dwords: 2, .. }),
            offset: 0x118,
            ..
        } = load.fields(native.wave64)
        else {
            return None;
        };
        let &[word] = branch.words.as_slice() else {
            return None;
        };
        let rel = word & 0xffff;
        if word >> 16 != 0xbf87 || rel == 0 || rel >= 0x8000 || !valid_target(&insns, branch.offset, rel) {
            return None;
        }
        Some((branch.offset, 0xbf82_0000 | rel))
    }))
}

/// Heat haze (`JAXE_HEAT_HAZE=off`) in `CS_ApplyDiffusionInScattering_HeatHaze`
/// and `CS_IndirectApplyDiffusionInScattering_HeatHaze`: both compute shaders
/// split lanes into a "no heat haze" `if` branch (`v_mov_b32 v<h>, 0;
/// s_waitcnt vmcnt(0)`) and a heat-haze `else` branch (`s_andn2_b64 exec,
/// s[save], exec; s_cbranch_execz +rel`) containing the 6-sample spherical
/// noise distortion guarded by the `1e-5` (`0x3727c5ac`) amplitude threshold,
/// followed by the atmospheric sky/in-scattering pass. Making every active
/// lane take the `if` branch (`s_and_saveexec_b64 s[d:d+1], vcc` ->
/// `s_mov_b64 s[d:d+1], exec`, or `v_cmpx_eq_u32 exec, 0, v<m>` -> `s_nop`)
/// zeros the haze factor, skips the entire heat-haze distortion & motion
/// perturbation block, preserves `vcc`, and leaves sky/atmosphere scattering
/// untouched.
fn scattering_heat_haze_guard(native: &NativeProgram) -> Option<(usize, u32)> {
    const THRESHOLD: u32 = 0x3727_c5ac; // 1e-5f heat-haze amplitude threshold
    const NOP: u32 = 0xbf80_0000;
    if native.stage != HwStage::Cs {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    unique(insns.windows(6).filter_map(|w| {
        if !contiguous(w) { return None; }
        let [guard, skip_if, zero, wait, flip, skip_else] = w else {
            return None;
        };
        if skip_if.name() != Some("s_cbranch_execz")
            || skip_if.words.first().copied() != Some(0xbf88_0002)
            || zero.name() != Some("v_mov_b32")
            || !matches!(zero.words.as_slice(), &[z] if z & 0xfe01_ffff == 0x7e00_0280)
            || wait.name() != Some("s_waitcnt")
            || flip.name() != Some("s_andn2_b64")
            || skip_else.name() != Some("s_cbranch_execz")
        {
            return None;
        }
        let &[else_w] = skip_else.words.as_slice() else {
            return None;
        };
        let rel = else_w & 0xffff;
        if else_w >> 16 != 0xbf88 || rel < 0x100 || rel >= 0x8000 || !valid_target(&insns, skip_else.offset, rel) {
            return None;
        }
        let target = skip_else.offset + 4 + 4 * rel as usize;
        if !insns.iter().any(|i| i.offset > skip_else.offset && i.offset < target &&
            i.name() == Some("v_cmpx_lt_f32") && matches!(i.words.as_slice(), [_, THRESHOLD])) { return None; }
        let &[gw] = guard.words.as_slice() else {
            return None;
        };
        if guard.name() == Some("s_and_saveexec_b64") && gw & 0xff80_ffff == 0xbe80_246a {
            let sdst = (gw >> 16) & 0x7f;
            if flip.words.as_slice() != [0x8afe_7e00 | sdst] { return None; }
            // s_mov_b64 s[sdst:sdst+1], exec (preserves vcc and keeps all active lanes in `if`)
            return Some((guard.offset, 0xbe80_047e | (sdst << 16)));
        }
        if guard.name() == Some("v_cmpx_eq_u32") && gw & 0xfffe_00ff == 0x7da4_0080 {
            let &[flip_word] = flip.words.as_slice() else { return None; };
            let saved = flip_word & 0x7f;
            if flip_word != 0x8afe_7e00 | saved { return None; }
            // Require the saved incoming EXEC mask immediately before the guard.
            let index = insns.binary_search_by_key(&guard.offset, |i| i.offset).ok()?;
            let prior = insns.get(index.checked_sub(1)?)?;
            if prior.offset + 4 != guard.offset || prior.words.as_slice() != [0xbe80_047e | (saved << 16)] {
                return None;
            }
            // exec already equals the saved mask (from the prior s_mov_b64 s[save], exec)
            return Some((guard.offset, NOP));
        }
        None
    }))
}

/// Heat haze patch for either early-composite pixel shaders or atmospheric
/// scattering compute shaders.
fn heat_haze_patch(native: &NativeProgram) -> Option<(usize, u32)> {
    early_composite_heat_haze_branch(native).or_else(|| scattering_heat_haze_guard(native))
}


#[cfg(test)]
mod tests {
    use super::*;
    const NOP: u32 = 0xbf80_0000;
    const WAIT: u32 = 0xbf8c_0000;
    const ENDPGM: u32 = 0xbf81_0000;
    fn program(stage: HwStage, words: &[u32]) -> NativeProgram {
        NativeProgram {
            stage,
            wave64: true,
            vgprs: 64,
            layout: Vec::new(),
            used: Vec::new(),
            io: Default::default(),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    }

    fn names(p: &NativeProgram, at: &[(usize, u32)]) -> Vec<&'static str> {
        let insns = gfx10::decode(&p.code).unwrap();
        at.iter()
            .map(|&(a, _)| {
                insns
                    .iter()
                    .find(|i| i.offset == a)
                    .unwrap()
                    .name()
                    .unwrap()
            })
            .collect()
    }

    #[test]
    fn heat_haze_guard_shapes_patch_one_word() {
        let padded = |stage: HwStage, head: &[u32], skip: usize| {
            let mut words = head.to_vec();
            words.resize(words.len() + skip, NOP);
            words.push(ENDPGM);
            program(stage, &words)
        };

        // EarlyComposite_HeatHaze guard: s_buffer_load_dwordx2 @ 0x118 -> s_cbranch_vccnz +0x12a.
        let mut ps = padded(
            HwStage::Ps,
            &[
                0xf424_0016,
                0xfa00_0118, // s_buffer_load_dwordx2 s[0:1], s[44:47], 0x118
                WAIT,
                0x8800_0100, // s_or_b32 s0, s0, s1
                0xbf07_8000, // s_cmp_lg_u32 s0, 0
                0x8500_80c1, // s_cselect_b32 s0, -1, 0
                0x7e0a_0200, // v_mov_b32 v5, s0
                0x7d84_0ac1, // v_cmp_eq_u32 vcc, -1, v5
                0x7e0a_0302, // v_mov_b32 v5, v2
                0x7e0e_0300, // v_mov_b32 v7, v0
                0x8aea_6a7e, // s_andn2_b64 vcc, exec, vcc
                0xbf87_012a, // s_cbranch_vccnz +0x12a
            ],
            0x12a,
        );
        assert!(!named(b"OtherHeatHaze", HwStage::Ps));
        assert!(named(b"PS_EarlyComposite_HeatHaze_Double", HwStage::Ps));
        let label = b"PS_EarlyComposite_HeatHaze_Double";
        let none = super::super::by_hash::NO_RULES;
        assert!(patch_for_requested(false, label, &ps, none).is_none());
        assert!(patch_for_requested(true, label, &ps, [1;32]).is_none());
        assert!(patch_for_requested(true, b"OtherHeatHaze", &ps, none).is_none());
        let found = patch_for_requested(true, label, &ps, none).unwrap();
        assert_eq!(found, (44, 0xbf82_012a));
        let original = ps.code.clone();
        apply(&mut ps, found);
        assert_eq!(ps.code.chunks_exact(4).zip(original.chunks_exact(4)).filter(|(a,b)| a != b).count(), 1);
        assert_eq!(names(&ps, &[found]), ["s_branch"]);

        // CS_ApplyDiffusionInScattering_HeatHaze guard: s_and_saveexec_b64 s[74:75], vcc -> s_mov_b64 s[74:75], exec.
        let mut cs_direct = padded(
            HwStage::Cs,
            &[
                0xbeca_246a, // s_and_saveexec_b64 s[74:75], vcc
                0xbf88_0002, // s_cbranch_execz +2
                0x7e12_0280, // v_mov_b32 v9, 0
                0xbf8c_3f70, // s_waitcnt vmcnt(0)
                0x8afe_7e4a, // s_andn2_b64 exec, s[74:75], exec
                0xbf88_015e, // s_cbranch_execz +0x15e
                0x7c22_24ff,
                0x3727_c5ac, // v_cmpx_lt_f32 exec, 1e-5, v18
            ],
            0x15e,
        );
        assert!(named(b"CS_ApplyDiffusionInScattering_HeatHaze", HwStage::Cs));
        let found = heat_haze_patch(&cs_direct).unwrap();
        assert_eq!(found, (0, 0xbeca_047e));
        apply(&mut cs_direct, found);
        assert_eq!(names(&cs_direct, &[found]), ["s_mov_b64"]);

        // CS_IndirectApplyDiffusionInScattering_HeatHaze guard: v_cmpx_eq_u32 exec, 0, v8 -> s_nop.
        let mut cs_indirect = padded(
            HwStage::Cs,
            &[
                0xbeca_047e, // s_mov_b64 s[74:75], exec
                0x7da4_1080, // v_cmpx_eq_u32 exec, 0, v8
                0xbf88_0002, // s_cbranch_execz +2
                0x7e14_0280, // v_mov_b32 v10, 0
                0xbf8c_3f70, // s_waitcnt vmcnt(0)
                0x8afe_7e4a, // s_andn2_b64 exec, s[74:75], exec
                0xbf88_015d, // s_cbranch_execz +0x15d
                0x7c22_26ff,
                0x3727_c5ac, // v_cmpx_lt_f32 exec, 1e-5, v19
            ],
            0x15d,
        );
        assert!(named(b"CS_IndirectApplyDiffusionInScattering_HeatHaze", HwStage::Cs));
        let found = heat_haze_patch(&cs_indirect).unwrap();
        assert_eq!(found, (4, NOP));
        apply(&mut cs_indirect, found);
        assert_eq!(names(&cs_indirect, &[found]), ["s_nop"]);
        // Bad saved EXEC provenance must not match the indirect variant.
        cs_indirect.code[0..4].copy_from_slice(&NOP.to_le_bytes());
        cs_indirect.code[4..8].copy_from_slice(&0x7da4_1080u32.to_le_bytes());
        assert_eq!(heat_haze_patch(&cs_indirect), None);
        // Unrelated shader stages and unknown names stay untouched.
        ps.stage = HwStage::Vs;
        assert_eq!(heat_haze_patch(&ps), None);
        assert!(!named(b"CS_ApplyDiffusionInScattering_HeatHaze", HwStage::Ps));
    }

}
