# Coupled status from checkpoint L

The Luna Coder and Observer passed all six requested commands on one revision of their benchmark candidate. They then expanded the public CLI tests, exposed a duplicate-ID defect, and closed the last episode as `blocked`. The independently rebuilt terminal passed five of six commands. This series leaves the task open. [Machine-readable results](results.json)

M, N and O continued the same task in sequence. Each inherited the previous terminal source, session and request ledger. The initial L session had 367 messages. The executor stayed at `84b3c99`. Each episode had 32 task requests, eight reserved for the Observer, and four additional framing repairs. O was authorized separately after N stopped. Total usage was 96 task and 10 framing requests. The operator supplied no edits to the live candidate.

| Checkpoint | Task + framing | Current successful commands at stop | Independent terminal checks | Terminal |
| --- | --- | --- | --- | --- |
| L (input) | Earlier episode | — | 4/6 | Blocked |
| M | 32 + 4 | 0/6 | 5/6 | Budget exhausted after editing the guide |
| N | 32 + 2 | 2/6 | 5/6 | Blocked with a formatting failure |
| O | 32 + 4 | 1/6 | 5/6 | Blocked with two integration test failures |

M used the guide test's assertion diff to correct `task_id`, `changed_files` and `newly_verified`. N ran the original guide check against CLI stdout. N and O rejected both malformed pending ledgers and all 18 symlink cases, including dangling links. All six missing-component cases returned the expected unknown usage. All five public state records matched, the inconsistent completed manifest was rejected, and all 236 protected files retained their contents.

## Two revisions of O

O ran `cargo fmt --all` and then each required command. The sixth successful check arrived at zero-based request index 9. A separate copy of N changed only by the formatter matched the live inventory at that point and passed all six checks on a fresh build. The pair had yet to test duplicate IDs and had issued no successful completion report.

The expanded integration suite finished with four passes and two failures. Changing request IDs within one valid ledger from `[0, 1, 2]` to `[0, 0, 2]` still produced the same successful CLI output. The other failure was an authored fixture assertion. The unknown interrupted fixture stores its directory in `interrupted_iteration.directory` and has a null `active_iteration`. Its CLI output matched the expected record. At the recovery gate, the automatic suite failure remained registered as `cargo test 2>&1`. Five requests to run the declared integration test were held before execution.

## Reconstruct the candidate

O's native report contains 28 new tool results. The extract retains their
order, commands, execution status, automatic test outcomes and final report
header. The independent integration log retains both failed assertions.
[Native tool results](O-actions.jsonl) · [Independent integration log](O-integration.log)

Apply the first patch to the benchmark candidate prepared from `7ad8be4dca4bea603d717a3801837cb689f560ab` with the status fixtures. Apply the second patch on top to reconstruct the blocked terminal. The result manifest gives the SHA-256 of each of the six task-owned files after each patch and the ordered exit codes for each independent run. These patches are evaluation artifacts. [Benchmark setup](../../../benchmarks/self-dogfood-v2/coupled-status/README.md) · [First six passes](first-six.patch) · [Subsequent test edits](after-first-six.patch)

## Replaying O's six recovery refusals

The replay restored O's native session immediately before each of the six refused calls. The revised Coder gate and advisory preview admitted all five requests for the declared Rust integration target and held the unrelated Python check. The failed automatic suite remained outstanding in all six prefixes. This model-free replay measured routing decisions. O's original terminal result remains blocked. [Per-call decisions and session hash](O-recovery-replay.json)

## Continuations from O and P

P repaired the finalized-ledger duplicate request ID and the interrupted-fixture expectation. After a subsequent parent-linkage edit, P ran four of the six required commands and reported the other two as outstanding. The independently built terminal passed all six.

Q ran those two commands first, added a finalized row-to-ledger task ID check, then ran all six commands successfully on its final revision. During closeout the Observer emitted an invalid envelope and its single repair was rejected. The Coder's blocked report omitted the required test coverage entry. Q ended as `report_incomplete` with 13 task requests unused. Both terminals still accepted duplicate request IDs in active and interrupted pending ledgers. An isolated operator reference rejected both and preserved cross-ledger ID reuse.

On a 601-message prefix of P, the new handoff identified five pending checks, three available verification calls and one report call. Q completed its checks before the advisory window opened. Each episode restored the archived parent ledger through the experimental continuation adapter and used the original task prompt. [P and Q measurements](P-Q-results.json)

## Continuations from Q and R

R restored Q on main after PR #116. S restored R with the bounded blocked-report correction. Each restored the parent's candidate tree, session and request ledger, used the original prompt and received its own 32 task requests with eight reserved for the Observer and up to four framing repairs. The operator supplied no source edits or model hints. The third column counts commands the pair reran successfully after its final edit in that episode.

| Episode | Task + framing | Fresh native | Current including inherited | Independent rebuild | Focused CLI controls | Frozen oracle | Termination |
| --- | --- | --- | --- | --- | --- | --- | --- |
| R | 32 + 4 | 6/6 | 6/6 | 6/6 | 3/5 | 21/24 | `budget_exhausted` |
| S | 32 + 4 | 6/6 | 6/6 | 6/6 | 3/5 | 21/24 | `budget_exhausted` |

Both candidates rejected duplicates within a finalized ledger, preserved valid ID reuse across finalized ledgers, and returned the expected unknown fixture. Both still accepted duplicates within active and interrupted pending ledgers. R added an unused set of request IDs. S added checks on the number and ordering of iteration rows. The three remaining failures in the original oracle covered budget overflow, conflicting completion state and incorrect counts.

R submitted ten refused `done` calls. Six drew the validator's missing-test-coverage feedback. S submitted seven, all with that feedback. Some reports already named the finalized-ledger test under “duplicate request IDs.” Preserving that evidence while naming the two untested ledger states would give the next Coder a more precise next edit. Each pair spent 24 Coder and eight Observer task requests plus four Coder framing repairs. All report attempts came on ordinary requests, so the bounded report-only correction received zero live invocations in S.

A separate model-free replay sent Q's saved Coder response through the native validator on S's product revision. Repeating the original report consumed one correction and ended at `report_incomplete`. Adding the missing coverage entry to the operator-supplied response produced an accepted `blocked` report. Neither replay completed the task or received a third report request. [Per-episode measurements and receipt hashes](R-S-results.json)
