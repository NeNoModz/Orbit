//! Independent test decoder for the LLVM bitstream forms this writer emits.
//! Canonical records include their block path, but exclude encoding definitions.

#[derive(Clone)]
enum Operand {
    Literal(u64),
    Fixed(usize),
    Vbr(usize),
    Array,
}

struct Bits<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn read(&mut self, n: usize) -> u64 {
        assert!(n <= 64 && self.pos + n <= self.bytes.len() * 8);
        let mut out = 0;
        for i in 0..n {
            out |= u64::from((self.bytes[(self.pos + i) / 8] >> ((self.pos + i) % 8)) & 1) << i;
        }
        self.pos += n;
        out
    }

    fn vbr(&mut self, n: usize) -> u64 {
        assert!((2..=32).contains(&n));
        let mut out = 0;
        let mut shift = 0;
        loop {
            assert!(shift < 64);
            let chunk = self.read(n);
            let payload = chunk & ((1 << (n - 1)) - 1);
            assert!(payload <= u64::MAX >> shift);
            out |= payload << shift;
            if chunk >> (n - 1) == 0 {
                return out;
            }
            shift += n - 1;
        }
    }

    fn align(&mut self) {
        self.pos = self.pos.next_multiple_of(32);
    }

    fn definition(&mut self) -> Vec<Operand> {
        let n = self.vbr(5);
        (0..n)
            .map(|_| {
                if self.read(1) == 1 {
                    Operand::Literal(self.vbr(8))
                } else {
                    match self.read(3) {
                        1 => Operand::Fixed(self.vbr(5) as usize),
                        2 => Operand::Vbr(self.vbr(5) as usize),
                        3 => Operand::Array,
                        code => panic!("unexpected encoding {code}"),
                    }
                }
            })
            .collect()
    }

    fn operand(&mut self, op: &Operand) -> u64 {
        match op {
            Operand::Literal(v) => *v,
            Operand::Fixed(n) => self.read(*n),
            Operand::Vbr(n) => self.vbr(*n),
            Operand::Array => panic!("nested array"),
        }
    }

    fn block(&mut self, width: usize, end: usize, path: &mut Vec<u64>, out: &mut Vec<Record>) {
        let mut definitions = Vec::new();
        while self.pos < end {
            let id = self.read(width);
            match id {
                0 => {
                    self.align();
                    assert_eq!(self.pos, end);
                    return;
                }
                1 => {
                    let block = self.vbr(8);
                    let width = self.vbr(4) as usize;
                    self.align();
                    let words = self.read(32) as usize;
                    let limit = self.pos + words * 32;
                    assert!(limit <= end);
                    path.push(block);
                    out.push((path.clone(), u64::MAX, Vec::new()));
                    self.block(width, limit, path, out);
                    path.pop();
                }
                2 => definitions.push(self.definition()),
                3 => {
                    let code = self.vbr(6);
                    let n = self.vbr(6);
                    let operands = (0..n).map(|_| self.vbr(6)).collect();
                    out.push((path.clone(), code, operands));
                }
                id => {
                    let definition: &Vec<Operand> = &definitions[id as usize - 4];
                    let mut operands = Vec::new();
                    let mut i = 0;
                    while i < definition.len() {
                        if matches!(definition[i], Operand::Array) {
                            assert_eq!(i + 2, definition.len());
                            let n = self.vbr(6);
                            operands.extend((0..n).map(|_| self.operand(&definition[i + 1])));
                            break;
                        }
                        operands.push(self.operand(&definition[i]));
                        i += 1;
                    }
                    let code = operands.remove(0);
                    out.push((path.clone(), code, operands));
                }
            }
        }
        assert!(path.is_empty(), "unterminated block");
    }
}

pub(crate) type Record = (Vec<u64>, u64, Vec<u64>);

pub(crate) fn records(bytes: &[u8]) -> Vec<Record> {
    assert_eq!(&bytes[..4], b"BC\xc0\xde");
    let mut bits = Bits { bytes, pos: 32 };
    let mut out = Vec::new();
    bits.block(2, bytes.len() * 8, &mut Vec::new(), &mut out);
    assert_eq!(bits.pos, bytes.len() * 8);
    out
}

#[test]
fn aurora_patterns_round_trip_boundaries_and_fallbacks() {
    use super::{CONSTANTS_BLOCK, FUNCTION_BLOCK, METADATA_BLOCK, MODULE_BLOCK, Writer};
    let write = |compact| {
        let mut w = Writer::with_capacity(256);
        w.compact = compact;
        w.bytes(b"BC\xc0\xde");
        w.enter(MODULE_BLOCK, 3);
        for block in [
            FUNCTION_BLOCK,
            CONSTANTS_BLOCK,
            METADATA_BLOCK,
            FUNCTION_BLOCK,
        ] {
            w.enter(block, 4);
            // Exercise all forms and unmatched shapes. Fixed fields must fall back
            // before writing any bytes if even one operand exceeds their width.
            for code in [1, 2, 3, 4, 6, 11, 16, 20, 26, 28, 29, 34, 43, 44, 46, 99] {
                for value in [
                    0,
                    15,
                    16,
                    31,
                    32,
                    63,
                    64,
                    u32::MAX as u64,
                    1 << 32,
                    1 << 63,
                    u64::MAX,
                ] {
                    for n in 0..=8 {
                        w.record(code, &vec![value; n]);
                    }
                }
            }
            for (code, ops) in [
                (20, vec![64, 31, 3, 0]),
                (44, vec![64, 32, 3, 0]),
                (34, vec![0, 1 << 15, 1, 64]),
                (34, vec![0, 1 << 15, 1, 64, u64::MAX]),
                (43, vec![0, 1, 64]),
                (43, vec![0, 1, 64, 1 << 63]),
            ] {
                w.record(code, &ops);
            }
            w.exit();
        }
        w.exit();
        w.finish()
    };
    let plain = write(false);
    let compact = write(true);
    assert_ne!(plain, compact);
    assert_eq!(records(&plain), records(&compact));
}

/// Validate a live integer compute workload in the selected encoding. CI
/// runs this in separate processes with both cache/encoding modes.
#[cfg(windows)]
#[test]
fn aurora_record_encoding_validates_compute_dxil() {
    use super::{Attr, Bin, Term};
    use crate::emit::{shader::Shader, validator::Validator};
    let mut s = Shader::new(false);
    s.threads = Some([64, 1, 1]);
    let b = s.entry;
    let output = s.root_uav_handle(0);
    let zero = s.m.i32(0);
    let tid = s.op(b, "threadId.i32", Attr::ReadNone, s.t.i32, 93, &[zero]);
    let mut value = tid;
    for i in 0..64 {
        let k = s.m.i32(0x9e37_79b9u32.wrapping_mul(i + 1));
        value = s.m.bin(b, Bin::Xor, value, k);
        let k = s.m.i32(1_664_525);
        value = s.m.bin(b, Bin::Mul, value, k);
    }
    let four = s.m.i32(4);
    let offset = s.m.bin(b, Bin::Mul, tid, four);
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
    let mut dxil = s.finish();
    let path = Validator::default_path();
    let mut validator =
        Validator::load(path.as_deref()).expect("Microsoft DXIL validator is required");
    validator
        .validate(&mut dxil)
        .expect("encoded compute DXIL must validate");
    println!(
        "validated compute DXIL: {} bytes; compact={}",
        dxil.len(),
        crate::emit::compact_encoding()
    );
}
