# Compact DXIL record encoding

Experimental Two, 2026-12-14. Enable **Experiments → Compact shader
encoding**, then restart. Default off. Direct engine launches can set
`AURORA_DXIL_COMPACT=1`. The launcher controls this variable from its saved
checkbox. The fixed benchmark route clears it for the baseline preset.

This independently implements LLVM bitstream abbreviations for common
binary operations, casts, comparisons, selections, extracts, aligned
loads/stores, branches, calls, phis, GEPs and integer/float constants.
Unmatched operand shapes and values that do not fit a fixed field fall
back to general records. Modules with fewer than 32 constructed
instructions retain plain encoding to avoid definition overhead.

Decoded records, their order, block paths, operand values, types and IDs
are preserved. No instruction transformation, dead-type pruning, helper
outlining, shader splitting, wave-width change or synchronization change
is included. This is separate from the existing compact-allocation switch.

The process fixes the mode once. Its translation cache key includes a
different explicit identity for plain and compact encoding, plus the new
encoder source. Driver PSO keys already include the resulting DXIL bytes.
Expect preparation for the new mode; retain the plain mode for comparison.
With XCL compile lanes also enabled, classification uses the size of the
encoded DXIL, as it does for every shader; smaller files can change that
background scheduling bucket.

## Verification

- An independent bitstream reader compares canonical records across 512
  synthetic modules before/after optimization. A separate matrix exercises
  boundary values through `u64::MAX`, varying operand counts, unmatched
  alignments/flags and abbreviation scope across nested/repeated blocks.
- Windows tests run in separate processes for both modes. A live integer
  compute shader is validated by Microsoft's installed DXIL validator.
- A release CPU/size comparison alternates encoding order over resident
  synthetic modules. It measures encoding only, not driver compilation,
  GPU execution or gameplay performance.
- The launcher smoke test verifies default-off, persisted controls,
  baseline-route clearing and unchanged timing/reconstruction settings.

Run the build's encoding comparison with:

```powershell
cargo test --locked -p jaxe-shader --lib --release --features host aurora_benchmark_record_encoding -- --ignored --nocapture
```

Hardware acceptance still needs matching cold/warm runs on AMD, NVIDIA and
Intel, screenshots and frame-time captures. Smaller bitcode alone does not
establish a native-FPS or image-quality improvement.

See [the wave comparison](XCL-Wave-Comparison.md) for why broader XCL
exchange elimination was not enabled. The design reference is
[LLVM's bitcode specification](https://llvm.org/docs/BitCodeFormat.html);
[XCL #3250](https://git.gtahub.st/github/xcl-dev--xcl/pulls/3250) is the
encoding-only comparison, not code imported into this implementation.
