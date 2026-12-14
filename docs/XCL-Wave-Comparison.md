# XCL wave-exchange comparison

Reviewed 2026-12-14 on `experimental-two`, starting at
`2c9f427f6a74ce36a02d0d34139e055e97273b94`. The comparison uses Aurora's
local source and the public XCL archive frozen December 3. The archive's
PR descriptions and reviews are evidence of their designs and reported
tests, not an audit of Austin Ayers' unavailable private fork.

## Findings

| Technique | Aurora implementation | Decision |
| --- | --- | --- |
| Recognize reductions and prefixes | `emit/wave.rs` symbolically simulates whole-wave sections and lowers proven shapes to host wave operations. Half-float sums require a balanced tree. | Already present; do not substitute an unchecked instruction pattern. |
| Avoid first-lane exchanges for uniform values | `emit/lower.rs`: `lane_uniform`, `scalar_made`, `first_lane`; `emit/made.rs` tracks EXEC coverage. `emit/alike.rs` also checks loop rounds and divergence for the named programs. | Already present, with distinct proofs and per-program rules. No evidence that XCL's uniformity analysis is a safe blanket replacement. |
| Batch lane reads | `emit/lower.rs`: `batch_slots`, `lane_batch`, `lane_reads`; selected by `emit/by_hash/batched_lane_reads.rs`. | Already present for selected programs. Broader admission needs recorded shaders and GPU output comparisons. |
| Omit redundant LDS barriers | `emit/lower.rs`: `lds_meetings` places legal meetings around divergent regions; `lds_left_out` tracks writes since the last meeting. Program-owned barriers and rules have separate handling. | Already present. An exchange's second barrier still protects shared slots from reuse before all readers finish. |
| Let halves run independently | `emit/own_bits.rs` proves a restricted loop over each lane's own bits. `with_local_waves`/`with_local_waves_any` also exist as compatibility fallbacks with documented limitations. | Do not promote fallback semantics to a general performance optimization. Whole-wave results used as data must retain both halves. |
| Lazy mask exchanges and folded cross-half reductions | XCL #3655/#3766 use a separate planner and instruction-level operand tracking. Aurora has SSA/value, EXEC-coverage and structured-control-flow analyses rather than that planner. | Defer a port. XCL #3758 reports wrong GPU results with its analyses enabled; #3766 repairs eager-fold rollback, modifiers, implicit destination reads and other cases, but does not establish that the whole planner is safe. |
| Exchange synchronization | Aurora `exchange_halves` stores per-wave LDS words, meets, loads both words, then meets before reuse. XCL's discussed split form uses spin-exchange arrival/exit protocols. | Different mechanisms. Removing an Aurora group barrier based on an XCL spin-planner rule is not justified. |
| Internal DXIL helper functions | Aurora's writer emits the entry body plus intrinsic declarations. XCL #3654 was closed after #3707 restored inlined helper bodies for consumer compatibility. | Keep the single entry body; no helper-outlining port. |

The closer comparison found no validated missing wave optimization that
should be enabled without captures. This pass changes no shader operations,
wave width, barriers, waits, resource lifetime or pacing. Hardware validation
is still needed to measure the existing per-program paths against a broader
candidate. CPU equivalence alone cannot establish GPU synchronization safety.

## Encoding work selected next

LLVM bitcode record abbreviations can preserve every decoded record and its
operands while reducing serialized size. Aurora currently uses general
unabbreviated records. The first experiment covers common function and
constant records, retains a plain-encoding comparison, and keeps all
instructions, constants, type numbering and metadata unchanged. It does not
introduce XCL's compact interpreter, shader splitting or internal functions.

Compare decoded records, validate actual DXIL with Microsoft's validator,
and build pipelines on the available test adapter. Report size and encoder
CPU cost separately from driver compilation and gameplay frame time. XCL
#3250 itself reports a large size reduction with only a small cold-driver
time difference for its encoding-only change.

## Primary references

- [XCL #3655: exchange and barrier reductions](https://git.gtahub.st/github/xcl-dev--xcl/pulls/3655)
- [XCL #3758: incorrect exchanges and GPU reproductions](https://git.gtahub.st/github/xcl-dev--xcl/issues/3758)
- [XCL #3766: reduction and implicit operand fixes](https://git.gtahub.st/github/xcl-dev--xcl/pulls/3766)
- [XCL #3654: closed helper-outlining experiment](https://git.gtahub.st/github/xcl-dev--xcl/pulls/3654)
- [XCL #3707: inline helpers before DXIL emission](https://git.gtahub.st/github/xcl-dev--xcl/pulls/3707)
- [XCL #3250: encoding-only change and reported measurements](https://git.gtahub.st/github/xcl-dev--xcl/pulls/3250)
- [LLVM bitcode encoding specification](https://llvm.org/docs/BitCodeFormat.html)
