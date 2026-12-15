#![forbid(unsafe_code)]
use orbit_order_diff::{Difference, compare};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [a, b] = args.as_slice() else {
        eprintln!("usage: orbit-order-diff REFERENCE.order CANDIDATE.order");
        return ExitCode::from(2);
    };
    let read = |path: &std::ffi::OsString| {
        std::fs::read_to_string(path).map_err(|e| Difference::Invalid(format!("{path:?}: {e}")))
    };
    match read(a).and_then(|left| read(b).and_then(|right| compare(&left, &right))) {
        Ok(count) => {
            println!("MATCH: {count} ordered work/cut events; order only, not rendering parity");
            ExitCode::SUCCESS
        }
        Err(Difference::Invalid(e)) => {
            eprintln!("INVALID: {e}");
            ExitCode::from(2)
        }
        Err(Difference::Mismatch {
            line,
            reference,
            candidate,
        }) => {
            eprintln!("DIFFERENT at line {line}: reference [{reference}], candidate [{candidate}]");
            ExitCode::FAILURE
        }
    }
}
