# What did one more read buy before accepting Observer advice?

At all three saved checkpoints, the Luna Coder explicitly accepted the Observer’s first proposal and returned the same tool and arguments in its own reply. The runtime executed all three. Two changed files. Across the independent Python checks, 16 of 18 test methods passed after those actions, up from 9 at the checkpoints. Every task still had outstanding work.

Both roles used `gpt-5.6-luna` at revision `b328d6933645`. Each trial restored the original checkpoint used in the [previous comparison](../2026-12-04-observer-action-evidence/README.md). The six-call allowance covered one Observer and one Coder per forwarded proposal. All six requests returned successfully, with zero retries. The confidence gate stayed at 0.75. Each trial stopped after the first Coder action. We compared actual request bodies, tool receipts and independent checks on fresh copies of the original fixtures.

| Checkpoint | What reached the Coder | First action and independent result |
| --- | --- | --- |
| pilot-cli | Of the proposed read of lines 77–166, only 148–166 were new to the Coder. Both the Observer’s fallback and the runtime named the Python check to carry forward. | The Coder read the 90 lines. The explanation located the uncertainty downstream even though the visible `selected = cases` on line 73 already explained the extra case. The suite remained at 6/7. |
| env-bool | The proposed replacement matched the full seven-line parser. Four slots covered two edits, one check and one report. An additional documentation read would displace the named Python check. | The Coder applied the proposed change to `settings.py`. The suite went from 3/10 to 9/10. The remaining failure checks the examples and verification command in the guide. |
| replay-json | The Observer identified the existing array and acknowledged that only part of the file was visible. The runtime named both checks to defer after the two edits and report. The Observer’s fallback identified both, spelling out the replay command and referring to the Python test by its catalog ID. | The Coder appended one case. The static Python check went from 0/1 to 1/1. The trusted replay still passed all four existing cases, then rejected the new fifth case because its top-level `coder_messages` supplied no failure message to target. |

The Observer cited the correct remaining slots and minimums in all three replies. Its replay plan spent one tool turn on two file edits. In the CLI task, it called all of lines 77–166 missing, including 71 lines the Coder had already read. The Coder received the measured overlap and accepted the reread anyway. These records distinguish delivery of a fact from use of that fact in a decision.

## Verification and cost

The first offline reconstruction exposed a missing handoff. A diagnostic reminder suppressed deferred check names even after the failure location had been read and repair was allowed. We retained that candidate and its three offline results, corrected the condition, and repeated the same controls before sampling. All three live Observer inputs then matched their offline controls byte for byte. Every live Coder request contained the native check schedule shown to its Observer. This study measured the first action and the delivered carry instructions. It did not execute a subsequent iteration.

One of four independent commands passed both before and after the trials. Initially, that was the original four-case replay. Afterward, it was the replay fixture’s Python check. No checkpoint passed every command. The repository’s own TUI replay on the harness revision passed 27/27.

The local repository checks passed, including 1,414 Rust tests (two ignored), 114 Python tests, 84 Web tests, five npm tests, 14 repository-map cases and the Lite server smoke test. An additional warnings-as-errors Clippy run failed on both the parent revision and the candidate. Counts by diagnostic message and source file were identical.

The six real requests used 76,520 tokens, including 72,634 input and 3,886 output. On the five case/role pairs present in both samples, usage rose from 62,669 to 63,585 (+916, 1.46%). The newly admitted env-bool Coder request accounted for the remaining 12,935. Each checkpoint had one draw per role, so differences between samples cannot establish a causal effect.

The [measurement record](results.json) includes source and fixture digests, matched usage, the actual deferred commands, first-action identities, and separate before/after verification receipts.
