# Trace Observer cues through the real CLI

[Issue #122](https://github.com/RyoSpiralArchitect/Spiral-Coder/issues/122)
asks the pair to extend its own read-only run inspector. The
[task](task.txt) defines the output and three editable paths. The
[design](design.json) fixes the budget and success criteria. The previous
[ledger experiment](../ledger-integrity/README.md) isolated what the
runtime can deliver when replies are held fixed. This task measures new
decisions on a fresh checkout.

## Before the first request

Pin one merged main commit for all attempts. Build the executor and the
unmodified CLI outside the candidate. Prepare a fresh archive from the
same commit for each attempt, excluding this benchmark directory and its
history. Add [the public reproducer](coupled_status_visible.rs) as
`tests/coupled_status_visible.rs` and protect it. Use isolated build
directories for the executor, candidate and independent audit. Keep the
oracle, earlier attempts, operator controls and credentials outside the
candidate's readable files. Log frozen inputs, wire attempts and first
failures. Never reset a budget on an error.

The starting CLI should pass the accounting control and fail the
cross-round projection. Run the independent oracle against the original
CLI and a separate positive control before sampling. The twenty checks
compare the new projection and the entire old output on the same fixtures.
The oracle checks the entire paired input, including both manifest counts.
Only the middle receipt's stream interruption may differ.
The public example is also checked in the guide.

## Audit a candidate

Rebuild the candidate in a clean copy from the allowed changes. Run
the tests, original regression suite and the independent checks from
outside its workspace. Use an isolated environment for the candidate
binary, with disposable writable fixtures and no provider access.

```sh
python3 -B -S oracle.py --baseline /path/to/original --candidate /path/to/rebuilt --guide /path/to/docs/coupled-status.md
```

Record whether the Observer's original primary reason names two
predictions for a one-field difference, whether that reason reached the
Coder, and whether both sides were exercised. The cue signal alone measures
the Observer reply. Check the Coder request, decision and tool receipts
separately, including when a low-confidence reply was withheld. Keep operator controls
and runtime supplements separate. Review the paired inputs and the
guide explanation directly. Passing the oracle alone cannot establish
a native completion, transfer of advice or permission to land the patch.
