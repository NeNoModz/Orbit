//! LLVM 3.7 record encodings, independently implemented from its bitstream
//! specification. All unmatched records retain the general VBR6 encoding.
//! No value, type, instruction or metadata numbering is changed.

use super::{CONSTANTS_BLOCK, FUNCTION_BLOCK, Writer};

#[derive(Clone, Copy)]
enum Field {
    Literal(u64),
    Fixed(u32),
    Vbr(u32),
    /// Remaining operands, encoded as a length and VBR elements; must be last.
    Array(u32),
}

pub(super) struct Pattern {
    code: u64,
    fields: &'static [Field],
}

use Field::{Array, Fixed, Literal, Vbr};

const FUNCTIONS: &[Pattern] = &[
    Pattern {
        code: 2,
        fields: &[Vbr(6), Vbr(6), Fixed(4)],
    },
    Pattern {
        code: 3,
        fields: &[Vbr(6), Vbr(6), Fixed(4)],
    },
    Pattern {
        code: 28,
        fields: &[Vbr(6), Vbr(6), Fixed(6)],
    },
    Pattern {
        code: 29,
        fields: &[Vbr(6), Vbr(6), Vbr(6)],
    },
    Pattern {
        code: 26,
        fields: &[Vbr(6), Vbr(6)],
    },
    Pattern {
        code: 20,
        fields: &[Vbr(6), Vbr(6), Literal(3), Literal(0)],
    },
    Pattern {
        code: 44,
        fields: &[Vbr(6), Vbr(6), Literal(3), Literal(0)],
    },
    Pattern {
        code: 11,
        fields: &[Vbr(6)],
    },
    Pattern {
        code: 11,
        fields: &[Vbr(6), Vbr(6), Vbr(6)],
    },
    Pattern {
        code: 34,
        fields: &[Literal(0), Literal(1 << 15), Vbr(6), Vbr(6), Array(6)],
    },
    Pattern {
        code: 16,
        fields: &[Vbr(6), Array(6)],
    },
    Pattern {
        code: 43,
        fields: &[Literal(0), Vbr(6), Vbr(6), Array(6)],
    },
];

const CONSTANTS: &[Pattern] = &[
    Pattern {
        code: 4,
        fields: &[Vbr(6)],
    },
    Pattern {
        code: 6,
        fields: &[Fixed(32)],
    },
];

pub(super) fn patterns(block: u64) -> &'static [Pattern] {
    match block {
        FUNCTION_BLOCK => FUNCTIONS,
        CONSTANTS_BLOCK => CONSTANTS,
        _ => &[],
    }
}

impl Pattern {
    pub(super) fn matches(&self, code: u64, ops: &[u64]) -> bool {
        if code != self.code {
            return false;
        }
        let array = matches!(self.fields.last(), Some(Array(_)));
        let fixed = self.fields.len() - usize::from(array);
        if ops.len() < fixed || (!array && ops.len() != fixed) {
            return false;
        }
        self.fields[..fixed].iter().zip(ops).all(|(f, &o)| match f {
            Literal(v) => *v == o,
            Fixed(w) => o < 1u64 << w,
            Vbr(_) => true,
            Array(_) => unreachable!("array field must be last"),
        })
    }
}

impl Writer {
    fn define_field(&mut self, field: Field) {
        match field {
            Literal(value) => {
                self.emit(1, 1);
                self.vbr(value, 8);
            }
            Fixed(width) | Vbr(width) => {
                self.emit(0, 1);
                self.emit(if matches!(field, Fixed(_)) { 1 } else { 2 }, 3);
                self.vbr(u64::from(width), 5);
            }
            Array(width) => {
                self.emit(0, 1);
                self.emit(3, 3);
                self.define_field(Vbr(width));
            }
        }
    }

    pub(super) fn define_pattern(&mut self, pattern: &Pattern) {
        self.emit(2, self.width()); // DEFINE_ABBREV
        let array = usize::from(matches!(pattern.fields.last(), Some(Array(_))));
        self.vbr((1 + pattern.fields.len() + array) as u64, 5);
        self.define_field(Literal(pattern.code));
        for &field in pattern.fields {
            self.define_field(field);
        }
    }

    pub(super) fn pattern_record(&mut self, id: u64, pattern: &Pattern, ops: &[u64]) {
        self.emit(id, self.width());
        for (i, &field) in pattern.fields.iter().enumerate() {
            match field {
                Literal(_) => {}
                Fixed(w) => self.emit(ops[i], w),
                Vbr(w) => self.vbr(ops[i], w),
                Array(w) => {
                    self.vbr((ops.len() - i) as u64, 6);
                    for &o in &ops[i..] {
                        self.vbr(o, w);
                    }
                }
            }
        }
    }
}
