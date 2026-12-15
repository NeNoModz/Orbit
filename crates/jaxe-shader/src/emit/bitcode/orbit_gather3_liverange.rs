//! Experimental scheduling for Gather_Classified_3 only. No resource or wave operations move.

use super::{Bin, Const, MdDef, Module, Op, Term, TypeDef, V, for_each_operand};

const GATHER3: u64 = 0x915ed81ea580a276;

fn selected(hash: u64, flag: Option<&str>) -> bool {
    hash == GATHER3 && flag == Some("1")
}

pub(in crate::emit) fn enabled(hash: u64) -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    hash == GATHER3 && *ON.get_or_init(|| {
        selected(hash, std::env::var("ORBIT_GATHER3_SINK_INTEGER").ok().as_deref())
    })
}

#[derive(Clone, Copy, Default)]
enum Uses {
    #[default]
    None,
    Body { block: usize, first: usize },
    Other,
}

impl Module {
    /// Sink one-instruction scalar i32 calculations to their only consuming
    /// block when the input is already used again there, after insertion.
    /// The original valid SSA definition dominated every use; moving a total
    /// arithmetic op before the first body use requires no edge rewriting.
    /// This trades an early derived value for recomputation on a taken path
    /// (possibly each loop iteration). The driver can undo the scheduling.
    pub(in crate::emit) fn orbit_gather3_sink_integer_ops(&mut self) -> usize {
        let mut used = vec![Uses::None; self.insts.len()];
        let mut defined = vec![None; self.insts.len()];
        for (block, blk) in self.blocks.iter().enumerate() {
            for (at, &id) in blk.body.iter().enumerate() {
                defined[id as usize] = Some(block);
                for_each_operand(&self.insts[id as usize].op, |v| {
                    if let V::Inst(v) = v {
                        let u = &mut used[v as usize];
                        *u = match *u {
                            Uses::None => Uses::Body { block, first: at },
                            Uses::Body { block: prev, .. } if prev == block => *u,
                            _ => Uses::Other,
                        };
                    }
                });
            }
        }
        let mut escape = |v| {
            if let V::Inst(v) = v {
                used[v as usize] = Uses::Other;
            }
        };
        for blk in &self.blocks {
            for &id in &blk.phis {
                for_each_operand(&self.insts[id as usize].op, &mut escape);
            }
            if let Some(Term::CondBr(v, _, _)) = blk.term {
                escape(v);
            }
        }
        for md in &self.mds {
            if let MdDef::Value(_, v) = md {
                escape(*v);
            }
        }

        let mut moved = vec![false; self.insts.len()];
        let mut before = vec![Vec::new(); self.insts.len()];
        let mut count = 0;
        for (id, inst) in self.insts.iter().enumerate() {
            let (Some(from), Uses::Body { block, first }) = (defined[id], used[id]) else {
                continue;
            };
            if from == block || self.types[inst.ty.0 as usize] != TypeDef::Int(32) {
                continue;
            }
            let Op::Bin(op, input @ V::Inst(_), V::Const(k)) = inst.op else {
                continue;
            };
            let Const::Int(k) = self.consts[k as usize].1 else {
                continue;
            };
            match op {
                Bin::Add | Bin::Sub | Bin::And | Bin::Or | Bin::Xor => (),
                Bin::Shl | Bin::LShr | Bin::AShr if k < 32 => (),
                _ => continue,
            }
            let body = &self.blocks[block].body;
            let anchor = body[first] as usize;
            // Neither this anchor nor the independent input user may itself
            // be a moved instruction. A same-instruction input use counts.
            if matches!(self.insts[anchor].op, Op::Bin(..)) || !body[first..].iter().any(|&i| {
                let op = &self.insts[i as usize].op;
                if matches!(op, Op::Bin(..)) {
                    return false;
                }
                let mut reads_input = false;
                for_each_operand(op, |v| reads_input |= v == input);
                reads_input
            }) {
                continue;
            }
            moved[id] = true;
            before[anchor].push(id as u32);
            count += 1;
        }
        if count != 0 {
            for blk in &mut self.blocks {
                let old = std::mem::take(&mut blk.body);
                for id in old {
                    let i = id as usize;
                    if !moved[i] {
                        blk.body.append(&mut before[i]);
                        blk.body.push(id);
                    }
                }
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::bitcode::{Attr, pred};

    #[test]
    fn exact_hash_and_flag_only() {
        assert!(selected(GATHER3, Some("1")));
        assert!(!selected(GATHER3, None));
        assert!(!selected(GATHER3, Some("on")));
        assert!(!selected(GATHER3 ^ 1, Some("1")));
    }

    #[test]
    fn sinks_bit_operation_but_not_memory_barrier_or_phi_inputs() {
        let mut m = Module::default();
        let entry = m.new_block();
        let body = m.new_block();
        let exit = m.new_block();
        let i32t = m.int(32);
        let v = m.void();
        let get_ty = m.func_ty(i32t, vec![i32t, i32t]);
        let barrier_ty = m.func_ty(v, vec![i32t, i32t]);
        let main_ty = m.func_ty(v, vec![]);
        let get = m.function("dx.op.threadId.i32", get_ty, Some(Attr::ReadNone), false);
        let barrier = m.function("dx.op.barrier", barrier_ty, Some(Attr::NoUnwind), false);
        m.function("main", main_ty, None, true);
        let zero = m.i32(0);
        let one = m.i32(1);
        let idop = m.i32(93);
        let barop = m.i32(80);
        let input = m.call(entry, get, vec![idop, zero]);
        let derived = m.bin(entry, Bin::And, input, one);
        let edge = m.bin(entry, Bin::Xor, input, one);
        let too_far = m.i32(32);
        let shift = m.bin(entry, Bin::Shl, input, too_far);
        m.terminate(entry, Term::Br(body));
        let phi = m.phi(body, i32t);
        m.set_phi(phi, vec![(edge, entry), (zero, body)]);
        let sync = m.call(body, barrier, vec![barop, one]);
        let user = m.cmp(body, pred::EQ, derived, shift);
        let _keep_input = m.cmp(body, pred::NE, phi, input);
        m.terminate(body, Term::CondBr(user, body, exit));
        m.terminate(exit, Term::Ret);
        let id = |v| match v { V::Inst(id) => id, _ => panic!("expected instruction") };
        let before = m.write();
        assert_eq!(m.orbit_gather3_sink_integer_ops(), 1);
        assert_eq!(m.blocks[entry].body, [id(input), id(edge), id(shift)]);
        assert_eq!(&m.blocks[body].body[..3], [id(sync), id(derived), id(user)]);
        assert_eq!(m.blocks[body].phis, [id(phi)]);
        assert_ne!(m.write(), before);
        assert_eq!(m.orbit_gather3_sink_integer_ops(), 0);
    }
}
