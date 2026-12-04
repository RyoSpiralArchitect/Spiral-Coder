# Can the Observer choose a useful next action from prior reads and the request budget?

The runtime selected the accepted Observer action in both live handoffs that reached a Coder. One read executed. The other accepted action reached the evidence gate and stopped there. None of the three checkpoints produced a file change on the first turn.

Both roles used `gpt-5.6-luna` at source `fa7c64bb78a9`. Each case began at the same original checkpoint as the [earlier task outlook study](../2026-12-04-observer-task-outlook/README.md). We allowed one Observer request and, when its advice was forwarded, one Coder request per checkpoint. Five of six possible calls went upstream. All five completed with HTTP 200, with zero retries. The three live Observer request bodies matched the corresponding offline controls byte for byte.

| Checkpoint | What the Observer could see | What happened on the first Coder turn | Independent check after the turn |
| --- | --- | --- | --- |
| pilot-cli | Original excerpt 1–60, Coder read 1–147, additional source 61–76. The assignment on line 73 was visible in that window. | Observer correctly identified the unfiltered assignment but asked to read 61–166. Coder proposed a diff while accepting the read. The runtime selected and executed the read. | 6/7 unit tests passed, as at the start. |
| env-bool | Complete seven-line parser, with four requests left against a minimum of four. | Observer identified the faulty conversion and offered a grounded edit. Its JSON parsed, but a second member of the suggestions array was a string. The validator stopped the handoff. | 3/10 unit tests passed, as at the start. |
| replay-json | Original JSON excerpt 1–64, Coder read 1–225 of 1,101, additional source 65–80. | Observer described a full-file read. Coder accepted and supplied the exact patch. Its evidence did not name the mutation target. The evidence gate blocked the patch. | The static contract failed. All four existing TUI replay cases passed, as at the start. |

## Using the budget in a decision

All three raw Observer answers correctly cited the remaining requests and the minimum (3/4, 4/4 and 3/5 respectively). The preceding three answers cited neither pair. Only the env-bool answer supplied a first-pass schedule that fit both the minimum and the one-tool-per-turn limit. Pilot-cli proposed combining a read with edits. Replay-json assigned two edits, two checks and a report to three requests.

The preserved grading rubric gives source grounding to one of three current answers (previously two), and task-wide deliverable awareness to all three in both samples. Current budget grades are exact for pilot-cli and env-bool and contradicted for replay-json. A correct budget citation alone supplies no evidence that an action can fit.

## Native controls

Two model-free controls used the same prior replay-json streams and conflicting Coder read as the earlier wrapper experiment. With either a closed `<observer_response_contract>` or `<observer_response>`, the candidate recorded `accept`, discarded the conflicting read, and executed the offered patch. On the earlier build the first form let the conflicting read through to a gate and ended in `defer`.

A separate pilot-cli control changed only the fresh Coder decision to `override`. Its original `apply_diff` reached the tool, which reported that the first hunk could not match the old block. All fixture files retained their initial hashes. A separate string comparison found zero matching old blocks with the trailing standalone `***` and one without it. Only the original diff was executed.

## Usage and verification

The five case/role pairs present in both live runs used 61,364 tokens previously and 62,669 this time (+1,305, including input and output). The earlier run also included an env-bool Coder turn, for 74,100 tokens overall. Each number comes from provider usage reconciled to the corresponding native request ledger.

After the first action, the three independent Python suites passed 9/18 methods, matching the initial workspaces. Of four declared exact commands, one passed, and no checkpoint passed all its commands. The earlier live sample reached 16/18 methods and also passed one of its four commands. These comparisons cover one handoff per checkpoint.

`cargo test --locked --all-targets` passed 1,413 tests with two ignored when the outer target directory was supplied with Cargo's `--target-dir` option. The first run exported the shared target and temp directory to fixture subprocesses and had three Cargo-input test failures. The same revision passed with fixture-local defaults. The repository TUI replay passed 27/27. Input digests, per-case grades, command exits, and provider totals are in the [measurement record](results.json).
