//! Offline candidates for the existing paired-lane rewrite. This module
//! never selects a runtime shader or writes replacement/cache entries.

use super::{HostShader, by_hash, lane_pairs, lower};
use crate::{
    Container, HwStage, ShaderError, ir,
    native::{NativeProgram, StageIo},
};

/// Fix this worker's baseline target for an offline comparison, independently
/// of concurrent device capability probes. Does not alter runtime selection.
pub fn with_baseline_wave<R>(lanes: u32, f: impl FnOnce() -> R) -> R {
    lower::with_audit_max_wave(lanes, f)
}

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
    fn aurora_pair_audit_wave_target_is_nested_thread_local_and_unwind_safe() {
        let before = super::super::host_uses_wave32();
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for lanes in [32, 64] {
                let barrier = &barrier;
                scope.spawn(move || {
                    with_baseline_wave(lanes, || {
                        barrier.wait();
                        assert_eq!(super::super::host_uses_wave32(), lanes == 32);
                        assert_eq!(lower::host_runs_wave64(), lanes == 64);
                        with_baseline_wave(96 - lanes, || {
                            assert_eq!(super::super::host_uses_wave32(), lanes == 64);
                        });
                        let caught = std::panic::catch_unwind(|| {
                            with_baseline_wave(96 - lanes, || {
                                std::panic::resume_unwind(Box::new(()));
                            })
                        });
                        assert!(caught.is_err());
                        assert_eq!(super::super::host_uses_wave32(), lanes == 32);
                        assert_eq!(lower::host_runs_wave64(), lanes == 64);
                    })
                });
            }
        });
        assert_eq!(super::super::host_uses_wave32(), before);
    }

    #[test]
    fn aurora_pair_audit_accepts_synthetic_native_input_without_changing_baseline() {
        // Load a root-table UAV, form the 64-lane index with mbcnt,
        // and store it. Keeping the cross-lane operation live matters:
        // an unused read can disappear before wave-size admission.
        let words = [
            0xbe81_0380u32,
            (0x3d << 26) | (0x02 << 18) | (4 << 6),
            125 << 25,
            0xd765_0001,
            193 | (128 << 9),
            0xd766_0001,
            193 | (257 << 9),
            (0x38 << 26) | (0x1c << 18),
            0x8001_0100,
            0xbf81_0000,
        ];
        use crate::native::{ResourceType, RootParam, RootType, UsedResource};
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: true,
            vgprs: 2,
            layout: vec![RootParam {
                root: RootType::Table,
                table_offset_dwords: 0,
                sgprs: 1,
                base_register: 0,
                user_data: 0,
                slot: 0,
            }],
            used: vec![UsedResource {
                kind: ResourceType::Uav,
                root: RootType::Table,
                table_offset_dwords: 0,
                lower_bound: 0,
                stride: 1,
                dwords: 4,
                user_data: 0,
                slot: 0,
            }],
            io: StageIo::Cs(ComputeIo {
                rsrc2: 1 << 1,
                threads: [64, 1, 1],
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let bytes = super::super::container::build(&[]);
        let c = Container::parse(&bytes).unwrap();
        let p = crate::spill::build(&native).unwrap();
        for lanes in [32, 64] {
            with_baseline_wave(lanes, || {
                let baseline = || super::super::translate_built(&c, &native, &p).unwrap();
                let before = baseline();
                let paired = candidate(&c, &native, &p).unwrap();
                assert_eq!(paired.threads, 64);
                assert!(!paired.named_fallback);
                assert_eq!(paired.shader.stage, HwStage::Cs);
                assert_eq!(baseline(), before);
            });
        }
    }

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
