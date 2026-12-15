//! Orbit's single-shader pressure experiment. Do not extend this to dynamic
//! descriptors or move resource reads on the strength of this proof.

use super::{Attr, Const, FxHashMap, MdDef, Module, Op, Term, V, for_each_operand};

const GATHER3: u64 = 0x915ed81ea580a276;

fn selected(hash: u64, value: Option<&str>) -> bool {
    hash == GATHER3 && value == Some("1")
}

pub(in crate::emit) fn enabled(hash: u64) -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    hash == GATHER3
        && *ON.get_or_init(|| {
            selected(
                hash,
                std::env::var("ORBIT_GATHER3_SINK_HANDLES").ok().as_deref(),
            )
        })
}

#[derive(Clone, Copy, Default)]
enum Uses {
    #[default]
    None,
    Body {
        block: usize,
        first: u32,
        single: bool,
    },
    Other,
}

impl Module {
    // Literal integer data only: an LLVM `undef` is a constant too, but not
    // something whose original and sunk definitions may be equated.
    fn orbit_handle_literal(&self, id: u32) -> bool {
        match &self.consts[id as usize].1 {
            Const::Int(_) => true,
            Const::Aggregate(items) => items.iter().all(|&item| self.orbit_handle_literal(item)),
            Const::Float(_) | Const::Undef => false,
        }
    }

    /// Sink a constant `createHandleFromBinding` and its sole `annotateHandle`
    /// to just before the annotation's first use if all its uses are in one
    /// *other* block. Both calls are readnone, with the same constant binding,
    /// index, uniformity and annotation in either place. No extra calls are
    /// emitted; no load, arithmetic, branch, phi, or synchronization moves.
    pub(in crate::emit) fn orbit_sink_fixed_handles(&mut self) -> usize {
        let find = |name| {
            self.funcs
                .iter()
                .position(|f| f.name == name && f.attr == Some(Attr::ReadNone))
        };
        let (Some(bind), Some(annotate)) = (
            find("dx.op.createHandleFromBinding"),
            find("dx.op.annotateHandle"),
        ) else {
            return 0;
        };
        let mut uses = vec![Uses::None; self.insts.len()];
        let mut defined = vec![None; self.insts.len()];
        for (block, blk) in self.blocks.iter().enumerate() {
            for &id in &blk.body {
                defined[id as usize] = Some(block);
                for_each_operand(&self.insts[id as usize].op, |v| {
                    if let V::Inst(v) = v {
                        let u = &mut uses[v as usize];
                        *u = match *u {
                            Uses::None => Uses::Body {
                                block,
                                first: id,
                                single: true,
                            },
                            Uses::Body {
                                block: b, first, ..
                            } if b == block => Uses::Body {
                                block,
                                first,
                                single: false,
                            },
                            _ => Uses::Other,
                        };
                    }
                });
            }
        }
        // A phi uses its operand on a predecessor edge, not in its own block.
        // Do not sink across any edge use (or an instruction metadata use).
        let mut escape = |v| {
            if let V::Inst(v) = v {
                uses[v as usize] = Uses::Other;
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
        let mut before = FxHashMap::<u32, Vec<u32>>::default();
        let mut count = 0;
        for (id, inst) in self.insts.iter().enumerate() {
            let Op::Call(f, args) = &inst.op else {
                continue;
            };
            let [V::Const(op), V::Inst(raw), V::Const(props)] = args.as_slice() else {
                continue;
            };
            let (
                Some(from),
                Uses::Body {
                    block: to, first, ..
                },
            ) = (defined[id], uses[id])
            else {
                continue;
            };
            if *f as usize != annotate
                || self.consts[*op as usize].1 != Const::Int(216)
                || !self.orbit_handle_literal(*props)
                || from == to
                || defined[*raw as usize] != Some(from)
            {
                continue;
            }
            if !matches!(uses[*raw as usize], Uses::Body { first, single: true, .. } if first as usize == id)
            {
                continue;
            }
            let Op::Call(f, args) = &self.insts[*raw as usize].op else {
                continue;
            };
            let [
                V::Const(op),
                V::Const(binding),
                V::Const(index),
                V::Const(uniform),
            ] = args.as_slice()
            else {
                continue;
            };
            // Only handles explicitly marked uniform, never heap handles.
            if *f as usize != bind
                || self.consts[*op as usize].1 != Const::Int(217)
                || self.consts[*uniform as usize].1 != Const::Int(0)
                || !matches!(self.consts[*index as usize].1, Const::Int(_))
                || !self.orbit_handle_literal(*binding)
            {
                continue;
            }
            moved[*raw as usize] = true;
            moved[id] = true;
            before.entry(first).or_default().extend([*raw, id as u32]);
            count += 1;
        }
        if count != 0 {
            for blk in &mut self.blocks {
                let mut body = Vec::with_capacity(blk.body.len());
                for &id in &blk.body {
                    if !moved[id as usize] {
                        if let Some(pairs) = before.get(&id) {
                            body.extend_from_slice(pairs);
                        }
                        body.push(id);
                    }
                }
                blk.body = body;
            }
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(m: &mut Module, opcode: &str, nonuniform: bool, dynamic: bool) -> (V, V) {
        let int = m.int(32);
        let bit = m.int(1);
        let handle = m.named_struct("dx.types.Handle", vec![int]);
        let bind_ty = m.func_ty(handle, vec![int, int, int, bit]);
        let ann_ty = m.func_ty(handle, vec![int, handle, int]);
        let binding = m.function(opcode, bind_ty, Some(Attr::ReadNone), false);
        let annot = m.function("dx.op.annotateHandle", ann_ty, Some(Attr::ReadNone), false);
        let op_bind = m.i32(217);
        let op_ann = m.i32(216);
        let c = m.i32(3);
        let uniformity = m.bool(nonuniform);
        let index = if dynamic { m.phi(0, int) } else { c };
        let raw = m.call(0, binding, vec![op_bind, c, index, uniformity]);
        let annotated = m.call(0, annot, vec![op_ann, raw, c]);
        (raw, annotated)
    }

    fn user(m: &mut Module, name: &str, ty: super::super::Ty, attr: Attr) -> V {
        let void = m.void();
        let f = m.func_ty(void, vec![ty]);
        m.function(name, f, Some(attr), false)
    }

    fn id(v: V) -> u32 {
        let V::Inst(id) = v else {
            panic!("expected instruction")
        };
        id
    }

    #[test]
    fn exact_hash_and_opt_in_only() {
        for off in [None, Some("0"), Some("true"), Some(" 1")] {
            assert!(!selected(GATHER3, off));
        }
        assert!(selected(GATHER3, Some("1")));
        assert!(!selected(GATHER3 ^ 1, Some("1")));
    }

    #[test]
    fn sinks_pair_once_before_first_use_without_reordering_effects_or_edges() {
        let mut m = Module::default();
        let int = m.int(32);
        let handle = m.named_struct("dx.types.Handle", vec![int]);
        let void = m.void();
        let main_ty = m.func_ty(void, vec![]);
        m.function("main", main_ty, None, true);
        let entry = m.new_block();
        let header = m.new_block();
        let body = m.new_block();
        let exit = m.new_block();
        let (raw, annotated) = pair(&mut m, "dx.op.createHandleFromBinding", false, false);
        let consume = user(&mut m, "test.consume", handle, Attr::NoUnwind);
        let barrier = user(&mut m, "dx.op.barrier", int, Attr::NoDuplicate);
        let c = m.i32(1);
        let entry_barrier = id(m.call(entry, barrier, vec![c]));
        let body_barrier = id(m.call(body, barrier, vec![c]));
        let first = id(m.call(body, consume, vec![annotated]));
        let second = id(m.call(body, consume, vec![annotated]));
        let condition = m.bool(true);
        m.terminate(entry, Term::Br(header));
        m.terminate(header, Term::CondBr(condition, body, exit));
        m.terminate(body, Term::Br(header));
        m.terminate(exit, Term::Ret);
        let baseline = m.write();
        assert_eq!(m.orbit_sink_fixed_handles(), 1);
        assert_eq!(m.blocks[entry].body, [entry_barrier]);
        assert_eq!(
            m.blocks[body].body,
            [body_barrier, id(raw), id(annotated), first, second]
        );
        assert!(matches!(m.term(body), Some(Term::Br(t)) if t == header));
        assert!(matches!(&m.insts[first as usize].op, Op::Call(_, args) if args == &[annotated]));
        assert_ne!(m.write(), baseline);
        let changed = m.write();
        assert_eq!(m.orbit_sink_fixed_handles(), 0);
        assert_eq!(m.write(), changed);
    }

    #[test]
    fn leaves_nonuniform_dynamic_heap_shared_and_edge_uses_unchanged() {
        for reason in [
            "nonuniform",
            "dynamic",
            "undef",
            "heap",
            "raw other use",
            "phi",
            "split",
            "metadata",
            "same block",
        ] {
            let mut m = Module::default();
            m.new_block();
            let dst = m.new_block();
            let other = m.new_block();
            let opcode = if reason == "heap" {
                "dx.op.createHandleFromHeap"
            } else {
                "dx.op.createHandleFromBinding"
            };
            let (raw, annotated) =
                pair(&mut m, opcode, reason == "nonuniform", reason == "dynamic");
            let ty = m.type_of(annotated);
            let consume = user(&mut m, "test.consume", ty, Attr::NoUnwind);
            let dst = if reason == "same block" { 0 } else { dst };
            m.call(dst, consume, vec![annotated]);
            match reason {
                "undef" => {
                    let int = m.int(32);
                    let undefined = m.undef(int);
                    if let Op::Call(_, args) = &mut m.insts[id(raw) as usize].op {
                        args[2] = undefined;
                    }
                }
                "raw other use" => {
                    m.call(dst, consume, vec![raw]);
                }
                "phi" => {
                    let p = m.phi(other, ty);
                    m.set_phi(p, vec![(annotated, 0)]);
                }
                "split" => {
                    m.call(other, consume, vec![annotated]);
                }
                "metadata" => {
                    m.md_value(annotated);
                }
                _ => {}
            }
            let before: Vec<_> = m.blocks.iter().map(|b| b.body.clone()).collect();
            assert_eq!(m.orbit_sink_fixed_handles(), 0, "{reason}");
            assert!(
                m.blocks.iter().zip(before).all(|(b, body)| b.body == body),
                "{reason}"
            );
        }
    }
}
