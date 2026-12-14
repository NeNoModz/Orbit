//! Offline candidates for the existing paired-lane rewrite. This module
//! never selects a runtime shader or writes replacement/cache entries.

use super::{HostShader, by_hash, lane_pairs, lower};
use crate::{
    Container, HwStage, ShaderError, ir,
    native::{NativeProgram, StageIo},
};

pub struct Candidate {
    pub shader: HostShader,
    /// A named fallback rule already asks for this rewrite. It can still
    /// be bypassed if an earlier exact translation succeeds.
    pub named_fallback: bool,
    pub threads: u32,
}

fn eligible(stage: HwStage, wave64: bool, io: &StageIo) -> Result<u32, &'static str> {
    if stage != HwStage::Cs || !wave64 {
        return Err("not a wave64 compute program");
    }
    let StageIo::Cs(cs) = io else {
        return Err("missing compute dispatch metadata");
    };
    let group = cs.threads.iter().try_fold(1u32, |n, &v| n.checked_mul(v));
    let Some(group) = group.filter(|&n| n > 0 && n <= 1024 && n % 64 == 0) else {
        return Err("thread group must contain 64..1024 threads in whole console waves");
    };
    if cs.lds_bytes() != 0 {
        return Err("program declares thread-group shared memory");
    }
    Ok(group)
}

/// Attempt the same proof-checked rewrite as the seven named fallbacks,
/// independently of whether the normal translator would select it. A
/// returned candidate still needs validation, output parity and GPU timing.
pub fn candidate(
    c: &Container,
    native: &NativeProgram,
    p: &ir::Program,
) -> Result<Candidate, ShaderError> {
    let threads = eligible(native.stage, native.wave64, &native.io)
        .map_err(|what| ShaderError::Unsupported { offset: 0, what })?;
    let _lowering = by_hash::enter_lowering(by_hash::lowering(c));
    lower::take_needs();
    lower::take_live_quads();
    let result = ir::with_gone(by_hash::stripped_gone(c), || {
        lower::with_forced_wave32(|| lane_pairs(c, native, p))
    });
    // A failed probe must not leave rendezvous requests for normal emission.
    lower::take_needs();
    lower::take_live_quads();
    let (shader, wave) = result?;
    if wave != Some(32) {
        return Err(ShaderError::Unsupported {
            offset: 0,
            what: "candidate did not declare paired 32-lane waves",
        });
    }
    Ok(Candidate {
        shader,
        threads,
        named_fallback: by_hash::rule(c) == Some(by_hash::Rule::LanePairs),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::ComputeIo;

    #[test]
    fn aurora_pair_audit_rejects_partial_waves_shared_memory_and_invalid_sizes() {
        let check = |threads, rsrc2, wave64| {
            eligible(
                HwStage::Cs,
                wave64,
                &StageIo::Cs(ComputeIo { threads, rsrc2 }),
            )
        };
        assert_eq!(check([64, 1, 1], 0, true), Ok(64));
        assert_eq!(check([16, 4, 1], 0, true), Ok(64));
        assert_eq!(check([1024, 1, 1], 0, true), Ok(1024));
        for t in [
            [0, 1, 1],
            [32, 1, 1],
            [96, 1, 1],
            [2048, 1, 1],
            [u32::MAX, u32::MAX, 64],
        ] {
            assert!(check(t, 0, true).is_err(), "{t:?}");
        }
        assert!(check([64, 1, 1], 1 << 15, true).is_err());
        assert!(check([64, 1, 1], 0, false).is_err());
        assert!(eligible(HwStage::Ps, true, &StageIo::None).is_err());
    }
}
