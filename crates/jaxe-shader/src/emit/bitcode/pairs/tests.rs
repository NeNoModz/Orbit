//! Independent integer SIMD oracle for the existing pairing rewrite. It
//! compares one 64-lane wave with the rewritten 32-lane wave's 64 outputs.
//! This is not a GPU timing model or proof for floating-point/CFG cases.

use super::super::{Cast, Const};
use super::*;
use std::collections::BTreeMap;

type Word = [u64; 4];

fn evaluate(m: &Module, lanes: usize) -> BTreeMap<u32, u32> {
    assert_eq!(m.blocks.len(), 1, "oracle models straight-line fixtures");
    let mut values: HashMap<u32, Vec<Word>> = HashMap::new();
    let mut stores = BTreeMap::new();
    for &i in &m.blocks[0].body {
        let inst = &m.insts[i as usize];
        let read = |v: V| -> Vec<Word> {
            match v {
                V::Inst(i) => values[&i].clone(),
                V::Const(i) => match m.consts[i as usize].1 {
                    Const::Int(k) => vec![[k as u32 as u64, 0, 0, 0]; lanes],
                    Const::Undef => vec![[0; 4]; lanes],
                    _ => panic!("unsupported oracle constant"),
                },
                _ => panic!("unsupported oracle value"),
            }
        };
        let scalar = |n| [n, 0, 0, 0];
        let result = match &inst.op {
            Op::Bin(op, a, b) => read(*a)
                .iter()
                .zip(read(*b))
                .map(|(a, b)| {
                    scalar(match op {
                        Bin::Add => a[0].wrapping_add(b[0]),
                        Bin::Sub => a[0].wrapping_sub(b[0]),
                        Bin::Mul => a[0].wrapping_mul(b[0]),
                        Bin::URem => a[0] % b[0],
                        Bin::And => a[0] & b[0],
                        Bin::Or => a[0] | b[0],
                        Bin::Xor => a[0] ^ b[0],
                        Bin::Shl => a[0] << b[0],
                        Bin::LShr => a[0] >> b[0],
                        _ => panic!("unsupported oracle binop"),
                    })
                })
                .collect(),
            Op::Cmp(p, a, b) => read(*a)
                .iter()
                .zip(read(*b))
                .map(|(a, b)| {
                    scalar(u64::from(match *p {
                        pred::EQ => a[0] == b[0],
                        pred::IULT => a[0] < b[0],
                        _ => panic!("unsupported oracle predicate"),
                    }))
                })
                .collect(),
            Op::Select(c, t, f) => read(*c)
                .iter()
                .zip(read(*t))
                .zip(read(*f))
                .map(|((c, t), f)| if c[0] != 0 { t } else { f })
                .collect(),
            Op::Cast(Cast::ZExt | Cast::Trunc | Cast::Bitcast, v) => read(*v),
            Op::Extract(v, k) => read(*v).iter().map(|v| scalar(v[*k as usize])).collect(),
            Op::Call(_, args) => {
                let code = m.dx_code(i).expect("DXIL fixture call");
                let x = args.get(1).map(|&v| read(v)).unwrap_or_default();
                match code {
                    WAVE_LANE_INDEX | FLAT_THREAD_ID => {
                        (0..lanes).map(|l| scalar(l as u64)).collect()
                    }
                    WAVE_ANY | WAVE_ALL => {
                        let yes = if code == WAVE_ANY {
                            x.iter().any(|v| v[0] != 0)
                        } else {
                            x.iter().all(|v| v[0] != 0)
                        };
                        vec![scalar(u64::from(yes)); lanes]
                    }
                    WAVE_BALLOT => {
                        let bits = x
                            .iter()
                            .enumerate()
                            .fold(0u64, |b, (l, v)| b | (u64::from(v[0] != 0) << l));
                        vec![[bits & 0xffff_ffff, bits >> 32, 0, 0]; lanes]
                    }
                    WAVE_READ_AT => {
                        let indices = read(args[2]);
                        indices.iter().map(|l| x[l[0] as usize]).collect()
                    }
                    WAVE_READ_FIRST => vec![x[0]; lanes],
                    WAVE_ACTIVE_OP | WAVE_ACTIVE_BIT => {
                        let op = m.int_value(args[2]).unwrap();
                        let unsigned = args.get(3).and_then(|&v| m.int_value(v)) == Some(1);
                        let mut total = x[0][0];
                        for v in &x[1..] {
                            total = match (code, op, unsigned) {
                                (WAVE_ACTIVE_OP, 0, _) => total.wrapping_add(v[0]) & 0xffff_ffff,
                                (WAVE_ACTIVE_OP, 2, true) => total.min(v[0]),
                                (WAVE_ACTIVE_OP, 3, true) => total.max(v[0]),
                                (WAVE_ACTIVE_OP, 2, false) => {
                                    (total as i32).min(v[0] as i32) as u32 as u64
                                }
                                (WAVE_ACTIVE_OP, 3, false) => {
                                    (total as i32).max(v[0] as i32) as u32 as u64
                                }
                                (WAVE_ACTIVE_BIT, 0, _) => total & v[0],
                                (WAVE_ACTIVE_BIT, 1, _) => total | v[0],
                                (WAVE_ACTIVE_BIT, 2, _) => total ^ v[0],
                                _ => panic!("unsupported oracle reduction"),
                            };
                        }
                        vec![scalar(total); lanes]
                    }
                    WAVE_PREFIX_OP => {
                        assert_eq!(m.int_value(args[2]), Some(0));
                        let mut total = 0u64;
                        x.iter()
                            .map(|v| {
                                let before = scalar(total);
                                total = total.wrapping_add(v[0]) & 0xffff_ffff;
                                before
                            })
                            .collect()
                    }
                    37..=40 => {
                        let y = read(args[2]);
                        x.iter()
                            .zip(y)
                            .map(|(a, b)| {
                                scalar(match code {
                                    37 => (a[0] as i32).max(b[0] as i32) as u32 as u64,
                                    38 => (a[0] as i32).min(b[0] as i32) as u32 as u64,
                                    39 => a[0].max(b[0]),
                                    40 => a[0].min(b[0]),
                                    _ => unreachable!(),
                                })
                            })
                            .collect()
                    }
                    140 => {
                        let data = read(args[2]);
                        for l in 0..lanes {
                            assert!(
                                stores.insert(x[l][0] as u32, data[l][0] as u32).is_none(),
                                "duplicate logical lane write"
                            );
                        }
                        vec![scalar(0); lanes]
                    }
                    _ => panic!("unsupported oracle call {code}"),
                }
            }
            _ => panic!("unsupported oracle instruction"),
        };
        let mask = match m.types[inst.ty.0 as usize] {
            TypeDef::Int(1) => 1,
            TypeDef::Int(8) => 255,
            TypeDef::Int(32) => 0xffff_ffff,
            _ => u64::MAX,
        };
        values.insert(
            i,
            result
                .into_iter()
                .map(|mut v| {
                    v[0] &= mask;
                    v
                })
                .collect(),
        );
    }
    stores
}

fn call(m: &mut Module, name: &str, code: u32, ret: Ty, args: &[V]) -> V {
    let f = m.dx_func(
        name,
        if code == 140 {
            Attr::NoUnwind
        } else {
            Attr::ReadOnly
        },
        ret,
        &args.iter().map(|&v| m.type_of(v)).collect::<Vec<_>>(),
    );
    let mut all = vec![m.i32(code)];
    all.extend_from_slice(args);
    m.call(0, V::Func(f), all)
}

fn fixture(seed: u32, kind: u32, uniform: bool) -> Module {
    let mut m = Module::default();
    let (i32t, void) = (m.int(32), m.void());
    let fty = m.func_ty(void, vec![]);
    m.ptr(fty);
    m.function("main", fty, None, true);
    m.new_block();
    let lane = call(&mut m, "flattenedThreadIdInGroup", 96, i32t, &[]);
    let k = m.i32(seed | 1);
    let value = m.bin(0, Bin::Mul, lane, k);
    let k = m.i32(seed.rotate_left(13));
    let value = m.bin(0, Bin::Add, value, k);
    let value = if uniform { m.i32(seed) } else { value };
    let op = m.i8(match kind {
        1 | 6 => 2,
        2 | 7 => 3,
        4 => 1,
        _ => 0,
    });
    let unsigned = m.i8(u8::from(kind != 6 && kind != 7));
    let result = match kind {
        0..=2 | 6 | 7 => call(
            &mut m,
            "waveActiveOp.i32",
            119,
            i32t,
            &[value, op, unsigned],
        ),
        3..=5 => {
            let op = m.i8(kind as u8 - 3);
            call(&mut m, "waveActiveBit.i32", 120, i32t, &[value, op])
        }
        8 => call(
            &mut m,
            "wavePrefixOp.i32",
            121,
            i32t,
            &[value, op, unsigned],
        ),
        9 => {
            let k = m.i32(7);
            let index = m.bin(0, Bin::Mul, lane, k);
            let k = m.i32(64);
            let index = m.bin(0, Bin::URem, index, k);
            call(&mut m, "waveReadLaneAt.i32", 117, i32t, &[value, index])
        }
        10 => call(&mut m, "waveReadLaneFirst.i32", 118, i32t, &[value]),
        11..=13 => {
            let k = m.i32(0x8000_0000);
            let predicate = m.cmp(0, pred::IULT, value, k);
            if kind < 13 {
                let i1 = m.int(1);
                let b = call(
                    &mut m,
                    if kind == 11 {
                        "waveAnyTrue"
                    } else {
                        "waveAllTrue"
                    },
                    if kind == 11 { 113 } else { 114 },
                    i1,
                    &[predicate],
                );
                m.cast(0, Cast::ZExt, b, i32t)
            } else {
                let four = m.named_struct("dx.types.fouri32", vec![i32t; 4]);
                let b = call(&mut m, "waveActiveBallot", 116, four, &[predicate]);
                let lo = m.extract(0, b, 0);
                let hi = m.extract(0, b, 1);
                let k = m.i32(32);
                let low = m.cmp(0, pred::IULT, lane, k);
                m.select(0, low, lo, hi)
            }
        }
        _ => unreachable!(),
    };
    call(&mut m, "rawBufferStore.i32", 140, void, &[lane, result]);
    m.terminate(0, Term::Ret);
    m
}

#[test]
fn aurora_integer_pairing_matches_64_lane_reference() {
    for seed in [
        0,
        1,
        31,
        32,
        63,
        64,
        0x8000_0000,
        u32::MAX,
        0x1234_5678,
        0xdead_beef,
    ] {
        for kind in 0..14 {
            for uniform in [false, true] {
                let mut m = fixture(seed, kind, uniform);
                let reference = evaluate(&m, 64);
                assert_eq!(reference.len(), 64);
                if kind == 9 {
                    for lane in 0..64u32 {
                        let expected = (lane * 7 % 64)
                            .wrapping_mul(seed | 1)
                            .wrapping_add(seed.rotate_left(13));
                        assert_eq!(reference[&lane], if uniform { seed } else { expected });
                    }
                }
                m.pair_lanes(None).unwrap();
                assert_eq!(evaluate(&m, 32), reference, "seed {seed:#x}, kind {kind}");
                m.well_formed().unwrap();
                let _ = m.write();
            }
        }
    }
}

#[test]
fn aurora_pairing_keeps_barriers_and_unknown_lane_operations_out() {
    for code in [80, 93, 95, 110, 112, 115, 122, 123, 135, 136] {
        let mut m = fixture(3, 0, false);
        let i32t = m.int(32);
        call(&mut m, "unsupported", code, i32t, &[]);
        assert!(
            m.pair_lanes(None).is_err(),
            "accepted unsupported code {code}"
        );
    }
    let mut m = fixture(3, 0, false);
    let i32t = m.int(32);
    let arr = m.array(4, i32t);
    m.global("shared", arr, 3);
    assert_eq!(m.pair_lanes(None), Err(MEMORY));
}

#[cfg(windows)]
#[test]
fn aurora_paired_integer_compute_dxil_validates() {
    use crate::emit::{
        shader::{Shader, flags},
        validator::Validator,
    };
    let path = Validator::default_path();
    let mut validator =
        Validator::load(path.as_deref()).expect("Microsoft DXIL validator required");
    for paired in [false, true] {
        for kind in 0..4 {
            let mut s = Shader::new(false);
            s.threads = Some([64, 1, 1]);
            s.wave_size = Some(64);
            s.flags |= flags::WAVE_OPS;
            let b = s.entry;
            let output = s.root_uav_handle(0);
            let lane = s.op(
                b,
                "flattenedThreadIdInGroup.i32",
                Attr::ReadNone,
                s.t.i32,
                96,
                &[],
            );
            let op = s.m.i8(0);
            let unsigned = s.m.i8(1);
            let value = match kind {
                0 => s.op(
                    b,
                    "waveActiveOp.i32",
                    Attr::NoUnwind,
                    s.t.i32,
                    119,
                    &[lane, op, unsigned],
                ),
                1 => s.op(
                    b,
                    "wavePrefixOp.i32",
                    Attr::NoUnwind,
                    s.t.i32,
                    121,
                    &[lane, op, unsigned],
                ),
                2 => {
                    let k = s.m.i32(7);
                    let index = s.m.bin(b, Bin::Mul, lane, k);
                    let k = s.m.i32(64);
                    let index = s.m.bin(b, Bin::URem, index, k);
                    s.op(
                        b,
                        "waveReadLaneAt.i32",
                        Attr::NoUnwind,
                        s.t.i32,
                        117,
                        &[lane, index],
                    )
                }
                _ => {
                    let k = s.m.i32(48);
                    let p = s.m.cmp(b, pred::IULT, lane, k);
                    let four = s.m.named_struct("dx.types.fouri32", vec![s.t.i32; 4]);
                    let bits = s.op(b, "waveActiveBallot", Attr::NoUnwind, four, 116, &[p]);
                    let lo = s.m.extract(b, bits, 0);
                    let hi = s.m.extract(b, bits, 1);
                    let k = s.m.i32(32);
                    let low = s.m.cmp(b, pred::IULT, lane, k);
                    s.m.select(b, low, lo, hi)
                }
            };
            let four = s.m.i32(4);
            let offset = s.m.bin(b, Bin::Mul, lane, four);
            let undef = s.m.undef(s.t.i32);
            let mask = s.m.i8(1);
            s.op(
                b,
                "rawBufferStore.i32",
                Attr::NoUnwind,
                s.t.void,
                140,
                &[
                    output, offset, undef, value, undef, undef, undef, mask, four,
                ],
            );
            s.m.terminate(b, Term::Ret);
            if paired {
                s.pair_lanes(9).expect("single wave fixture must pair");
                assert_eq!(s.threads, Some([32, 1, 1]));
                assert_eq!(s.wave_size, Some(32));
            }
            let mut dxil = s.finish();
            validator
                .validate(&mut dxil)
                .unwrap_or_else(|e| panic!("paired={paired} kind={kind}: {e}"));
        }
    }
}
