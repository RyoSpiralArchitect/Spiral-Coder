# Reconcile malformed and duplicated run receipts

This exercise starts at `89f86a896252f318944accfdcf94fdce17fc7b31`. The pair repairs the real `coupled-status` command, authors CLI regression tests, and updates the existing guide. Partial and completed runs are both in scope. The expected behavior preserves the distinction between known zero and unknown usage, and lets each finalized directory contribute at most one ledger.

The task and limits are in [task.txt](task.txt) and [design.json](design.json). Add [coupled_status_visible.rs](coupled_status_visible.rs) at `tests/coupled_status_visible.rs` in the candidate copy and protect it from edits. The public reproduction should run two tests with one behavior failure. Build the executor from a separate tree and retain the candidate's patch, native ledger, and first terminal reply. The cap is 16 task and two transport requests per iteration, with four of the task requests reserved for the Observer. Up to two native iterations may run.

Run the frozen independent CLI oracle against the candidate binary outside the candidate workspace. A complete assessment checks all 16 behavior cases plus the documentation examples, requires all three task artifacts, and verifies the exact native checks ran after the final edit before the authored `done`. The oracle uses the saved shape in [native_work.json](native_work.json) and checks that every inspected archive keeps its original bytes.

```sh
python3 -S oracle.py PATH_TO_CANDIDATE_BINARY --doc PATH_TO_CANDIDATE_GUIDE
```

The initial executor passed 6/16 independent behavior cases. The separate operator reference passed 16/16 and both visible tests. These controls fix the target before model requests. Stock Rust, Python and TUI checks run independently; the authored report and independent qualification are recorded separately.

## First live episode

The same Luna pair used 36 calls across two native iterations. The first reproduced the public failure, applied a source patch and wrote a CLI test file before an accepted blocked report. The second passed the exact public check, leaving the authored test command pending. The final report was rejected for incomplete acceptance evidence. The guide stayed at its starting revision.

The external auditor measured 10/16 behavior cases and a missing documentation check. The new results cover request collection shape and malformed report work. Request entry shape, invalid charges, duplicate finalized rows and null report work remain open. [Results and accounting](results.json)

The trace exposed an automatic whole-suite test after a successful scoped edit. Loopback listeners failed in the isolated candidate environment and the runtime sent the pair back to diagnosis. The next harness revision checks an inferred project test against the human task's declared check list before starting it. Explicit project overrides retain their priority. The Observer prompt also states the exact JSON types of `response_contract.required` and `based_on`; both fields caused format repairs in this episode.

The executor was pinned separately and the operator oracle and source reference were outside the candidate tree. The builds shared a Cargo cache. For stricter evidence isolation, use a dependency cache with candidate package outputs cleared between reference and candidate runs. The relay recorded each wire receipt and the native ledger supplied estimates. Exact provider usage was unavailable.

## Repeat with isolated build outputs

The repeat started from the same candidate revision and frozen inputs, with the
executor at `5937063`. The candidate started with an empty build target. The
reference and the independent post-run build used separate targets. Probes
under the same isolation profile confirmed that the candidate could read the
visible fixture and that reads of the reference source, binary and oracle
were denied.

The pair again used 36 calls across two iterations. The source patch skipped
the inferred whole-suite test. Coder ran the public check after the last edit
and passed 2/2. Both iterations ended with an accepted blocked report. The
candidate added duplicate-row reconciliation and reached **11/16** behavior
cases. The independent build also passed the three authored tests, the three
original status tests and the stock checks. The combined exact command still
needed a post-edit native receipt, and the guide stayed pending. [Isolated run assessment](results-isolated.json)

The trace also exposed a handoff that restored Diagnose after a native read
recorded a declared test file as still absent. The local follow-up preserves
the earlier diagnosis on that marked read. The regression reproduces the
failure on the executor revision and passes on the follow-up, including a
control for an ordinary failed read. The repeat measured the executor before
this follow-up.

## Episode C and the accepted test write

With executor `0c85271`, both iterations returned accepted blocked reports
after 32 task requests and four transport repairs. The pair reproduced the
failure, changed the source at step 8 and passed the visible check at step 9.
The later marked read of the absent test file did not reopen diagnosis. The
visible check was already green at that point, so this trace cannot isolate
the earlier recovery change.

At step 19 the Observer supplied a 314-byte instruction as the literal body
of a Rust test. The Coder accepted the suggestion and supplied 4,413 bytes of
Rust for the same path. The native dispatcher selected the Observer's exact
arguments. Step 26 added an unused set without an inferable element type.
The final candidate failed compilation and neither exact check had a current
receipt. The independent behavior score and TUI result are unavailable.
[Episode C assessment and replay digests](results-write-replay.json)

A separate reconstruction of the step 8 source passed 11/16 behavior cases.
The discarded test used the wrong Cargo binary name. Supplying an alias
only in a diagnostic copy let two of four tests pass on that source and
three of four on the reference. One assertion required diagnostic wording
beyond the task.

We replayed the same first 25 recorded replies through three executors on
fresh candidate copies with no provider traffic. The loopback server stopped
at the next request. The original reproduced the 314-byte write. The
guarded and combined versions kept the Coder's 4,413 bytes exactly. The
combined version also carried the launch key from the earlier native read
into both requests at the handoff. This tests selection and delivery only.
The archived responses cannot show how a model would use the new context.
