# Automatic continuation from a blocked report

A Luna Coder and Luna Observer resumed three saved tasks in increasing difficulty. Each seed contained the original task, a real failing baseline command and a native accepted `blocked` report. On the improved harness, one of three tasks reached native `done` and passed the original independent evaluator. Two advanced to a second iteration. The third stopped when its first iteration produced no new edit or verification. [Public study protocol](protocol.json) · [Results, native receipt hashes and per-role usage](results.json)

| Case | First iteration → terminal | Original independent evaluator | Strict result | Requests (task + framing) | Process wall | Provider tokens (input / output) |
| --- | --- | --- | --- | --- | --- | --- |
| `env-bool` | Blocked → completed | Passed | Passed | 11 + 2 | 69.426 s | 162,602 / 4,694 |
| `pilot-cli` | Blocked → stopped | Failed | Failed | 8 + 1 | 40.538 s | 106,553 / 2,495 |
| `replay-json` | Blocked → blocked at iteration cap | Failed | Failed | 16 + 1 | 89.860 s | 211,635 / 5,632 |
| **Total** | **2 automatic continuations** | **1/3 passed** | **1/3 passed** | **35 + 4** | **199.824 s** | **480,790 / 12,821** |

The improved arm spent 39 of the 54 permitted wire requests. All 39 returned input and output usage. Each iteration had eight task requests, including two reserved for the Observer, plus one framing repair. Each case had at most two iterations. The unmodified fixture failed and the reference repair passed the original independent evaluator for each case. The benchmark supplied no additional operator hints during the runs.

## What happened at the boundary

- **Environment boolean parsing.** The first iteration changed `settings.py` and submitted a blocked report. That edit admitted iteration two. The Coder updated `docs/settings.md`, ran the exact check and authored the accepted report. The independent checkout ran all ten original tests successfully and preserved the supplied files.
- **CLI case selection.** Iteration one recorded neither an edit nor a new verification, so the runtime stopped. The independent suite ran seven tests and failed the repeated reverse-selection case. Selecting gamma and alpha should invoke only alpha then gamma in suite order. The candidate also invoked beta. The evaluator found the requested documentation missing.
- **TUI replay maintenance.** The first iteration edited both the replay specification and its guide. Iteration two verified the Python contract, then reached its limit with the native replay still failing. The independent evaluator confirmed preservation of the existing replay JSON and the requested documentation. The actual TUI runner passed each of the four original cases in order. The new fifth case lacked a Coder message identifying the failure for the Observer to act on, so the runner stopped before exercising the requested advice.

The traces measured 66 ms between the accepted `env-bool` blocked report and iteration two's first Coder request. For `replay-json`, the interval was 4,545 ms and included an Observer request using 3,386 input and 345 output tokens. From the first iteration's `agent_end` to the next Coder request, the two intervals were 62 and 66 ms respectively. These are timestamps from two individual handoffs.

## What the input comparison measures

Two local comparisons restored the same saved input to each arm and captured the first Coder POST before a model could respond. In the comparison using the actual parent-import adapter and the final live revision, total request size fell from **128,471 to 125,715 bytes**. The tool schemas and request options matched across arms. [Parent-import measurements](results.json)

| Case | Parent import, before → after | Isolated prompt change, before → after | Local message-content tokens saved |
| --- | --- | --- | --- |
| `env-bool` | 43,889 → 43,025 B | 42,968 → 42,104 B | 152 |
| `pilot-cli` | 41,687 → 40,823 B | 40,910 → 40,046 B | 152 |
| `replay-json` | 42,895 → 41,867 B | 42,118 → 41,090 B | 184 |

The isolated comparison used native `--seed-session` to measure the prompt change on its own. Counting string-valued message content with the locally verified `o200k_base` encoding gave 23,240 tokens before and 22,752 after. That count excludes tool schemas and provider framing. The actual paid totals above span every request, including later iterations. [Isolated inputs, encoding and seed hashes](matched-first-wire.json)

The historical episodes started from different states, used different budgets and recorded no provider-reported token counts. Their process times and wire counts were 91.967 s / 16 requests for `env-bool`, 125.456 s / 24 for `pilot-cli` and 72.986 s / 15 for `replay-json`. Historical strict qualification also passed only `env-bool`, although the earlier `replay-json` received native completion. The paid ladder ran only the improved revision, so the paired evidence measures first-request size. It cannot establish a reduction in end-to-end time or billed tokens. [Historical inputs and comparisons](protocol.json)

## Pilot CLI follow-up on the saved terminal

The Coder's held one-line replacement matched the source it subsequently read at line 73. Applying those exact arguments to an isolated copy passed all seven original source tests. The guide was still incomplete and the live run had no accepted completion report.

The post-run change allows one more predeclared iteration when the Coder has exhausted its allowance and the native history confirms this sequence. The held patch must have a unique target in the current source, the Coder must have read that exact target, and its accepted blocked report must identify the proposed replacement. The normal edit, approval and verification checks still apply. In an offline replay the saved pilot boundary qualified once, and reusing the same evidence in the next round did not qualify again. The live measurements above used the earlier revision. [Native iteration contract](../../state-schema.md)

## Replaying the two unfinished cases

In `replay-json`, Luna proposed the missing failure-like assistant message. Its literal patch expected the tags immediately before the Observer response. The actual file placed the case ID immediately before that response. A read of lines 1050–1146 showed an unrelated root extension. The subsequent search located the case at line 337, but the episode ended before the pair read that location. On an isolated terminal copy, the native patch tool reproduced the failed search. Changing only the anchor to the uniquely measured ID line inserted Luna's original message bytes unchanged. Both required commands and the original independent evaluator then passed, including all four existing replay cases in order and the new fifth case. Giving that same message the user role reproduced the fifth-case failure. The operator supplied the anchor. The live episode remains blocked. [Reconstruction data and four controls](replay-json-reanchor.json) · [Pilot CLI continuation evidence](pilot-suffix.md)
