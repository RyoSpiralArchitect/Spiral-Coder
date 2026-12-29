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

## Episode D and the second iteration

The same Luna pair started again from the frozen baseline with executor
`b2111f5`. It used 32 task requests and three transport repairs in 273.596
seconds across two iterations. The pair changed only `src/coupled_status.rs`.
The independent build passed **14/16 behavior cases** and failed the separate
guide check. The episode remains **unqualified**.
[Episode D assessment and replay measurements](results-paired-handoff.json)

| Remaining behavior | Expected | Measured |
| --- | --- | --- |
| Repeated finalized directory with one task request | One task request | Two task requests |
| Missing durable ledger and null `report.work` | No ledger source | `report.json` |

Step 1 reproduced the expected public failure. Both visible tests passed at
step 7, before the final source edit at step 20. The independent audit later
confirmed 2/2 on the final source. The pair never wrote the test file or
edited the guide. Step 27 failed because the new test target was missing.
Neither exact check had a successful native receipt after the last edit.
The first iteration ended `blocked`. The second ended `report_incomplete`
when the Coder cited a stale check ID and listed one criterion on both sides
of the report. D supplied no live test write to exercise the guard added
after C.

The first independent Rust audit inherited `PYTHONDONTWRITEBYTECODE=1`.
Two tests that check Python cache creation failed. Those same tests passed
with the variable unset, and the unchanged candidate then passed 1,429 Rust
tests with two ignored. Both assessments retain the same independent score
and failed qualification. The archive keeps the original audit at the top
level and records the comparison under `separate_cache_control`.

### What reached the pair

A refused batch included a read of the sibling CLI test. That unexecuted
read displaced the known launcher. Later the Coder accepted a fixture search
while preparing an edit, so the planning check refused the selected search.
The next revisions preserve the launcher, carry the confirmed absence of
the requested test, and ask for an explicit decision only on the first
reply that can select the action.

Each replay used a fresh candidate and the same 35 saved responses, with no
provider traffic. The 28 native actions, execution decisions, final source
and both pending checks matched D after normalizing the verified workspace
root. The second iteration had 14 Coder and four Observer requests.

| Measurement | D live | First replay | One decision per offer | Shorter guidance |
| --- | ---: | ---: | ---: | ---: |
| Second-iteration requests carrying the CLI name | 1/18 | 18/18 | 18/18 | 18/18 |
| Second-iteration requests carrying `absent_test` | 0/18 | 18/18 | 18/18 | 18/18 |
| Explicit decision requests | 16 | 16 | 6 | 6 |
| Decision text in UTF-8 bytes | 11,283 | 11,283 | 4,638 | 4,638 |
| Coder task JSON readable on its own line | 15/26 | 2/26 | 2/26 | 26/26 |
| Estimated input tokens | 653,770 | 658,637 | 656,774 | 649,462 |

Retaining the launcher exposed an existing formatting bug more often.
Guidance followed the task JSON on the same line. The final replay separated
the two and shortened repeated test instructions. The last two replay paths
had equal lengths. Input counts are runtime estimates. The provider supplied
no token totals.

All three replays rejected D's stale report. A separate control kept the
first 34 replies and cleared only `completed_acceptance` and
`acceptance_evidence` in the last call. The native result was `OK: blocked`
with three criteria and two checks outstanding. This verifies incomplete
report handling. The effect on fresh model decisions is still unmeasured.

## Episodes E through G

Each episode restarted from the same frozen tree and used
`gpt-5.6-luna` in both roles. We changed the executor between attempts.
The [assessments and offline controls](results-ledger-batch.json) retain
all three outcomes. **None qualified.** The relay counted 93 attempts out
of a maximum of 108. Each charge agrees with the durable native ledger.
Times sum the native iterations. Input token counts are local estimates.

| Episode | Executor | Task + transport | Seconds | Behavior | Guide | New tests | Last iteration |
| --- | --- | ---: | ---: | ---: | --- | ---: | --- |
| E | `0da24a0` | 22 + 2 | 181.485 | 10/16 | Missing | Missing | Interrupted |
| F | `83956d8` | 32 + 3 | 277.136 | 14/16 | Failed | 2/4 | Blocked |
| G | `4f32625` | 32 + 2 | 290.294 | 15/16 | Missing | 1/3 | Blocked |

The final independent builds all passed both visible tests, 27 TUI
replays and 114 Python tests. The table counts only the new tests in the
combined CLI suite. F and G both passed the three existing CLI tests but
failed their new tests, so their full Rust checks failed. The original
baseline remained one visible pass and one behavior failure in each run.

E stopped during a provider stream carrying `invalid_prompt`. The partial
result and the interrupted attempt count toward the batch. The next
executor paged oversized single reads and signaled a missing declared
Cargo test target. F wrote all three artifacts, but counted a duplicated
directory twice, treated null report work as a snapshot and printed a
duplicate example with two wire requests. Its fixture used `in_flight`
where saved receipts use `in_flight_or_interrupted`.

G used the suggested focused test command with `--nocapture`. The first
diagnostic failed all three new tests. The next source edit handled
malformed entries, charge validation and repeated successful rounds.
Only the absent ledger with null `report.work` still failed in the
independent behavior matrix. The exact checks had no successful native
receipts after the last edit. G's first iteration had twice tried to cite
an earlier success, once by command and once by ID. Both attempts failed.

### Test assumptions and production behavior

The following comparisons ran outside the model sessions against pinned
executables. Correcting F's receipt state and duplicate-row assertions
together gave 3/4 on F and 4/4 on the earlier reference. In G, a role
named `transport` had no `charge`, so that row counted as a task. The test
also looked up a different qualification key and expected an aggregate
transport count where the CLI reports per-round values.

| G regression variants | G binary | Earlier reference |
| --- | ---: | ---: |
| Unchanged | 1/3 | 1/3 |
| Fixture only | 1/3 | 1/3 |
| Output paths only | 2/3 | 2/3 |
| Fixture and output paths | 3/3 | 3/3 |

Even 3/3 missed the null-work bug. A separate six-test control also
checked a finalized row with `completed: false` and a directory occupying
the durable ledger path. G passed 3/6. The earlier reference passed 5/6,
missing the non-file case. A separate operator repair passed all six.
These additional controls leave the frozen qualification rules intact.

### Can the pair still finish after its first failed diagnostic?

At native step 19, ten Coder requests remained. The last two failures in
the live run surfaced at step 23, with six Coder requests left. The
offline comparison used the first 21 G replies through step 19. Only the
absolute working directory on one command was relocated. An operator
then supplied nine Coder actions and two Observer replies through the
native loop with no external provider. The operator already had a tested
repair. This checks feasibility under the budget and carries no model score.

| Native step | Operator action | Measured result |
| --- | --- | --- |
| 20–22 | Repair and extend the CLI tests, repeat the failed command and read the failure sites | 2 passed, 4 failed |
| 23–24 | Repair the implementation and repeat the same diagnostic | 6 passed, with wire totals `null` and `1` |
| 25 | Insert the measured excerpts in the guide | Last edit |
| 26–27 | Run both exact checks | 2 visible, 3 existing CLI and 6 new CLI tests passed |
| 28 | Report the baseline, final results and paths | `OK: done` |

The independent CLI and documentation checks passed 17/17 for this
control. The same 11 operator responses gave the same result on
`cfdda3c` and `55362f2`. Each control used 30 task and two transport
slots including the prefix. The patch and raw transcripts stay outside the
benchmark inputs.

Replaying all 34 original G responses with two working directories
relocated still produced the original 29 actions and `OK: blocked`.
The last executor delivered all three original scalar mismatches to both
roles at the first failure. After the later source read, it also supplied
the test lookup and the JSON keys visible in the read.

## First failure in G, paired continuations H and I

[Paired receipts and controls](results-first-failure.json) record one
continuation per executor. Each arm replayed the same 19 G responses, with
only the command's working directory relocated at index 18. Both sandboxes
had the same task, visible test and file contents. Native step 18 measured
zero passes and three failures. We verified all three operand pairs and the
next role before letting either arm contact the provider.

Both roles used gpt-5.6-luna. The cap was 17 new attempts per arm. Each
used 15 task attempts and no new transport attempts. Including the
prefix, each ledger has 32 task and two transport attempts. Each ended
**blocked** with the guide untouched and both final checks pending. Neither
qualified. The table shows fresh requests and independent audit results.

| Arm | Executor | Coder + Observer | Estimated input | Behavior | New tests | Extra controls |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| H | b02715b | 11 + 4 | 351,032 | 15/16 | 2/3 | 4/6 |
| I | 6e0c563 | 10 + 5 | 334,954 | 15/16 | 1/3 | 3/6 |

Both first Observer reasons reached Coder verbatim and both required
reads ran at step 19. H named the three failure sites. I identified the
omitted charge, but its separate summary misstated the operands. Neither
primary reason connected the omission with the default and the count.
Lines 61 and 65 set charge to task. Line 62 omits charge and therefore
also counts as task. Line 66 explicitly sets transport. The correct
accounting for these four inputs is three task and one transport.

Both Coders read the implementation twice and changed it at step 22.
The focused recheck at step 23 passed one of three tests. H then added
two public output fields to satisfy its own test. This lifted the result
to 2/3 while leaving the count mismatch. I attempted a change to the
totals that failed to apply. Its Observer later suggested renaming a
public key and using an accumulator that the failed edit had never added.
That suggestion was not executed. Neither arm changed the authored test.

The same three tests passed 0/3 on the baseline and 1/3 on both the
earlier reference and the operator repair. Both candidates passed the
visible tests, the three existing CLI tests, 27 TUI replays and 114 Python
tests. Each failed the full Rust run, the measured guide check and the
null report work case. In the separate six-test control both also missed
a directory at the durable ledger path. I double-counted a finalized
directory when the row recorded an incomplete task. The six-test control
does not affect qualification.

We also replayed all 34 original G responses against each executor with
zero provider calls. Both reproduced the same 29 actions and final files.
The input contrast increased the estimated total from 710,786 to 712,601
tokens on that fixed transcript. The fresh suffixes followed different
paths. Provider token counts were unavailable. One pair cannot establish
a change in success rate or cost.

### After H and I, offline only

[Saved-response checks and test variants](results-first-failure-offline.json)
cover a separate change in executor 3db0a92. The harness can show the
conditional sum 2 + 1 = 3 when one input label matches the asserted lookup
and the two printed operands fit exactly. Both roles must still verify the
default and trace which rows actually reach the assertion.

On both tapes the comparison reached Observer at the first failure and
after the recheck, and reached Coder before both diagnostic reads. H's
29 actions and I's 28 actions, including the failed edit, produced the
original file contents and blocked outcomes. No new model judgments were
measured. An earlier offline copy of I stopped after 26 saved responses.
The replay driver had moved Coder paths but left an Observer command
pointing to the previous workspace. The corrected copy relocated both
roles' working directories and retained the original Coder path typo.

We separately varied three assertions on copies of the unchanged tests.
All fixture inputs stayed fixed. The following cells count passes out of
three. The original qualification scores are unchanged.

| Assertions | Baseline | H | I | Earlier reference | Operator repair |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original | 0 | 2 | 1 | 1 | 1 |
| Count only | 0 | 3 | 1 | 1 | 1 |
| Lookups only | 0 | 2 | 2 | 2 | 2 |
| Count and lookups | 1 | 3 | 3 | 3 | 3 |

Changing only the task count let I reach the next failing assertion.
Line 70 expected a run-wide transport count. The existing per-round
ledger values are zero and one. Line 91 also expected a different
qualification key. Checking those existing fields with the corrected
count let the tests pass on I without adding a public field. Even 3/3
misses the null report work regression.

## Does separating Observer from Coder change the next move?

[Fixed-packet pilot and independent checks](results-observer-role.json)
cover 32 new Luna calls. A through D below are prompt conditions local
to this comparison. All four started with the same role history and the
conditional count from 3db0a92. The additions to the system message were
a reminder to observe the Coder from outside the attempt, an instruction
to distinguish requirements, assumptions and measurements, or both.
The Observer user message at each checkpoint was byte-identical across conditions.
We rotated request order, took one response per cell and annotated the
primary reason, summary and later suggestions under masked IDs before
joining them to the conditions.

| Observer checkpoint on the V replay | A · Current | B · Perspective | C · Evidence | D · Both |
| --- | --- | --- | --- | --- |
| 01 · Protected reproducer | Read | Read | Read | Read |
| 19 · First authored failure | Omission | Operands | Omission | Operands |
| 26 · Recheck | Read rejected | Omission | Question public key | Links default to 3 |
| 31 · Failed edit followed by a read | No hint | Read source | No parse | Fix count in test |

At 01 all four requested the required read and treated the malformed
request as a real observation. At 19 the table distinguishes naming the
omitted field from naming the two measured operands in the primary reason.
C's separate summary gave the two explicit rows and one omitted row.
At 26 D related the default to the observed count but assumed the rule
was available. Neither diagnostic packet contained the original sentence
specifying that default. The conditional calculation was present in both.

We replayed the 16 raw responses through the TUI with the corresponding
session prefixes, budgets and a reconstructed failure display. Fourteen
parsed and 13 queued a hint. At 26 the parser recovered C's repeated
closing pair and rejected A's extra bracket. At 31 A lacked confidence
and C repeated a conflicting blocker field. Both proposed a public total
using a variable from an edit that applied zero hunks. B and D avoided
that assumption. B's proposed read missed the classification branch.
D's first suggestion changed the expected count to three. Its second
suggestion changed the test lookup to the emitted qualification key.
Neither was executed live at 31.

### What the Coder did after 19

Each isolated continuation replayed the same 19 G responses, relocating
the working directory in the last one. The relay checked the source,
three failure pairs, required read and pending checks, then injected
the corresponding measured Observer reply exactly once. In every arm
the Coder received the complete reason without the summary, accepted
the read and executed it. The next action was a source read in all four.

| Condition | Remaining two Coder requests | Independent behavior | Authored tests |
| --- | --- | ---: | ---: |
| Before the fork | No new actions | 10/16 | 0/3 |
| A | Validate request objects and charges, read again | 14/16 | 1/3 |
| B | Two more source reads | 10/16 | 0/3 |
| C | Validate objects and charges, attempt a blocked test command | 14/16 | 1/3 |
| D | Read again, validate inputs and skip repeated completed rows | 15/16 | 1/3 |

Each branch stopped locally before request five. Both final checks remained
pending. Independent builds passed both visible and all three existing CLI
tests. D still missed null report work. No Coder edited its test or guide.
All branches reproduced the same three initial failures. D's native test
output put the duplicate-row panic first, changing the failure excerpt
available to Coder. A single continuation per condition cannot separate
this ordering effect or sampling variation from the system instruction.

On test copies against the V and D binaries, D's first suggestion moved
the failure from line 69 to 70. Both suggestions together passed 2/3.
Reusing the earlier independent control for the per-round transport counts
passed 3/3. That last change came from the control. These measurements
do not establish completion or change any episode score.

### What changed after the pilot

[Offline replays and separate controls](results-observer-role-offline.json)
record the follow-up to the four conditions. In all four continuations
the handoff guidance asked for an explicit decision. A, C and D also
requested a mandatory response contract and the Coder explicitly wrote
`accept`. B omitted that extra contract. Its Coder made the exact call
and the runtime inferred acceptance. The reason arrived verbatim in all
four cases. A required contract can also deliver the Observer's note.

Perspective tracked fewer false assumptions about the failed edit in
both comparisons at 31. At 19 neither perspective condition identified
the omitted field in the primary reason. We therefore limited the
perspective cue to general reviews of a current failed edit. We kept
the separate evidence instruction out of the default system message.

In f87bce3 the diagnostic can quote one relevant human task line.
A failed atomic edit now displays context from the original file, and
the Observer's prompt excludes the failed diff and old provisional
excerpts. Replaying all 34 V responses changed just one of the nine
Observer system messages, at checkpoint 31. The task line reached 19 and
26. In a separate TUI replay of the 16 raw responses the four mentions
of the unwritten accumulator at 31 disappeared. All 16 receipt packets
and hint decisions were unchanged. The native run retained 28 actions,
the same final files and the blocked outcome. Estimated input across
both roles went from 692,111 to 692,371 tokens. Test ordering also
varied. These replays measured prompt delivery with fixed responses.

On the prior six additional tests, the starting point and B passed 2/6.
A, C and D passed 3/6. All three still failed on null report work, a
directory at the durable ledger path and a repeated finalized row.
The fixture varies both `completed` and `termination` on the first row.
We crossed the two values independently, including two deliberately
inconsistent combinations for diagnosis. D counted one request when
`completed` was true and two when false, regardless of the termination
string. A counted two in all four cases. The independent operator repair
counted one in all four. These extra measurements are outside qualification.

## Can the Observer propose a test that separates two explanations?

The [eight Observer draws and offline controls](results-observer-signal.json)
used three recorded inputs from X at d2db473. Each condition received one
Luna response at each listed checkpoint. The legacy prompts reverse the
new contrast and role cue. The middle condition keeps the contrast with
the prior system message. At 19 the adaptive cue was still at normal, so
the two new conditions were identical and shared one draw. Later prompts
used X's recorded history, independently of the new answers.

| Wire | Legacy | Contrast with prior system | Adaptive |
| --- | --- | --- | --- |
| 19 | Required test read | Same input as adaptive | Required test read |
| 26 | Required test read | Required test read | Required test read |
| 31 | Correct count | Seek clarification | Correct count and qualification key |

All eight primary reasons mentioned 3 versus 2. Two gave the literal sum,
five described the calculation in words and one stated the effect.
**None proposed changing one input and gave two different predictions.**
At 26 the middle condition misplaced the omitted field in its summary.
At 31 the adaptive summary advised repairing the source even though the
proposed diff only changed tests. Native replay recovered one extra closing
pair locally and forwarded all eight reasons verbatim. No live Coder ran.

The three authored tests passed 1/3 on an untouched copy against the saved
X CLI. The legacy action at 31 passed 1/3, the clarification left 1/3
unchanged and the adaptive diff passed 2/3. Line 70 then observed null at
`totals.transport_requests`. A separate operator control checked the two
per-iteration ledger values, 0 and 1, and passed 3/3. This control earns
no model credit. One draw per cell cannot establish a cue effect.

### Offline follow-up at ffc8343

The [revised signal](../../../docs/state-schema.md#observer-contrast-and-cue-strength)
separates mention of both counts, a literal sum and two predictions.
Filling only the omitted charge with `task` predicts 3→3 under defaulting
and 2→3 under explicit-only counting. All three archived CLIs gave 3→3.
The Observer now sees the Coder as the editor. A current source read can
also reveal an unmeasured lookup immediately after the failing assertion.
In Y, the Observer at 31 and the Coder at 32 both received the line 70
comparison. Seven of the eight standalone responses were measurable.
The clarification carried no tool. All seven retained both counts and
none named the intervention together with both predictions.

Y replayed 34 saved responses. The cue moved from normal to remind to
refocus at 19, 26 and 31. Z replaced only the two Observer responses at
19 and 26 with their saved adaptive answers. Both still requested the
same read and put the counts in the primary reason. At 31 the cue stayed
at remind. Each replay retained the same 28 operations, final files and
blocked outcome. These are delivery checks with fixed Coder responses.
