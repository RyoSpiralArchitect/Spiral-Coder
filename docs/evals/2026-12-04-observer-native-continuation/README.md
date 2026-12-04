# What happens after the read or source edit?

The new Luna handoff moved the CLI task from a repeated read to a grounded patch proposal. The patch reached the evidence gate and was rejected because the Coder wrote two target paths as a single string joined with `and`. For the two cases with a source or fixture change already recorded, the Coder carried out the next diagnostic or guide read.

Both roles used `gpt-5.6-luna` at source revision `4919c2389e80`. The seed workspaces came from the [prior study](../2026-12-04-observer-final-stretch/README.md). CLI and env used the post-action live workspaces. Replay used the workspace where native format recovery and fixed acceptance had applied the fixture append. We started a fresh eight-request allowance for each original task. A private test adapter entered the native Observer route first from the saved state. It preserved the task messages, tool receipts, workspace and protection ledger. We allowed at most one real Observer and one real Coder per case and stopped after the first Coder action.

| Case | First continuation action | Independent result |
| --- | --- | --- |
| pilot-cli | The Observer used the joined read coverage and failing comparison to propose filtering the existing `cases` in suite order. The Coder accepted. The mutation stopped at the evidence-path format check. | **6/7**, workspace unchanged. A separate locally authored one-line edit passed **7/7**. |
| env-bool | The Coder accepted and read the required `tests/test_settings.py` after the parser edit. The handoff named the pending guide and its exact check. | **9/10**, workspace unchanged. The guide test still fails. |
| replay-json | The Coder accepted and read `docs/replay.md` for the current revision. The handoff retained both checks for after the guide edit. | **1/1** static and **5/5** replay, matching the saved fixture. The guide still needs editing. |

All six provider requests returned successfully, and the native ledgers matched their usage receipts. The run used 70,152 tokens with zero retries. Across three workspaces, 16/18 Python methods and two of four complete commands passed, both before and after. The original task reports remained incomplete.

The local replay of the three archived inputs also checked the planning view under a tighter allowance. CLI exposed the earlier lines 77–96 alongside the later 148–166 read, with zero uncovered lines. With three Coder slots, env had a one-slot shortfall after accounting for the required test-file read, or two if a guide anchor also required a read. With two slots, replay needed two more requests for both exact checks and the report after its guide edit, or three if it also needed an anchor read.

## Replaying the blocked CLI edit

The follow-up at `4d925c5bd950` reads an authored `and`-joined evidence entry as two paths only when both paths are declared by the original task and one exactly names the mutation target. It preserves a declared filename that uses `and` literally. The ordinary checks for prior observations and the remaining mutation requirements still run.

Replaying the exact saved Luna Observer and Coder streams reproduced the rejection on the original revision. On the follow-up, the Coder's original patch arguments executed and changed only `scripts/run_coupled_pilot.py`. The independent test went from **6/7 to 7/7**. That comparison used zero provider requests. The saved task still needs its guide edit, a fresh exact check after all edits and the authored report.

The final repository revision passed 1,419 Rust tests with two ignored, all 27 TUI replay cases and 84 Web tests.

The [measurement record](results.json) includes the preserved starting receipts, native action outcomes, token totals and independent check results.
