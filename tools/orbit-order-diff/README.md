# Offline Orbit order comparison

This standalone workspace is not a game hook or a build step. It reads two
normalized UTF-8 traces and compares their ordered projection exactly. It does
not propose merges, alter waits or submit commands. No real title capture is
included. The live shadow hook remains cancelled.

From this directory:

```sh
cargo test --locked --offline
cargo run --locked --offline -- sample.order sample.order
```

The sample is synthetic. Its 13 work/cut events include a repeated execution,
two parts, an intermediate mark, a memory wait, copyback, a fence signal/wait
and a presentation. Tests compare this hand-written fixture with output from
`orbit_order_diff::encode(&submissions)` using the public Orbit stream.

## Evidence contract

Use one complete session per file. Independently assign both sides the same
stable identifiers for equivalent resources, lists, payloads, fence objects
and externally described predicates/actions. Use the same session start and
capture window. Never sort, deduplicate, align by dropping events or equate
signals based on values alone. If identifiers or capture completeness cannot be
established, do not claim a match. Native GPU traces are not accepted directly.

Each line is one record, fields separated by one ASCII space. Integers are
unsigned canonical decimal. Line endings may be LF or CRLF. See `sample.order`.

* `orbit-order-v1` opens the file. `finish N` closes it after N submissions.
* `submit SEQUENCE CLASS INDEX` starts at sequence 1. Class is Graphics, Compute
  or Copy, and index is the logical queue number. Close with `end-submit`.
* `list ID GENERATION ORDINAL` opens an execution. Generation must be nonzero,
  and ordinal counts executions from zero within the submission. `part INDEX`
  counts from zero per list. Close with `end-part` and `end-list` as applicable.
* Packets can be standalone inside a submission or inside a part. Use
  `work PHASE PAYLOAD OPAQUE` with phase Setup, Upload, Prelude, Body or
  Copyback and opaque 0 or 1. Cuts are `wait FENCE VALUE`, `signal FENCE VALUE`,
  `memory-wait ID`, `mark ID`, `observe ID`, `external ID` and `present ID`.

Exit 0 means matching ordered evidence, 1 reports the first differing line, and
2 indicates unreadable, malformed, empty or incomplete evidence. This checks
structural order only. It does not compare resource uses, shader bytes, actual
fence completion, timing, visual quality or feature retention.

## Optional synthetic route replay

Run `cargo run --locked --offline --example routes` or
`cargo test --locked --offline --all-targets` in this directory. This example
is separate from the order CLI and every product build. It emits expected
logical checkpoints, not GPU commands, observed traces or SDK results.
Inputs assume a supported windowed configuration, available resources,
successful generation, and a single immutable panel state across shows.
The Intel case models application calls only, not proxy-internal shows.
An arrival strictly before a queued deadline preempts it in this fixture;
equal timestamps take the scheduled show first. The model does not predict
actual scheduling races, validate vendor support or exercise color conversion.

Each example starts from a submitted Orbit stream. Its closed synthetic
schema uses one graphics submission per frame and the submission sequence
as frame ID. An optional reset precedes pre-UI color, depth and motion reads;
a capture cut seals them before a matching Present boundary. The replay
checks their ordered identities and generations against a binding snapshot.
This is not a general parser for title traces. It cannot prove actual plane
contents, alias safety, GPU lifetime, jitter, exposure or camera history.
