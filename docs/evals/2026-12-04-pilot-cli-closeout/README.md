# Pilot CLI closeout from the saved source repair

The Luna pair completed the original CLI task from the native source repair. The Observer asked to read the guide, the Coder applied the documentation edit, and the exact command passed 7/7 after that edit. The authored `done` matched the recorded outcomes.

We started after the CLI patch in the [exact-response recovery control](../2026-12-04-observer-native-continuation/README.md#replaying-the-blocked-cli-edit). That control had applied the original Luna Coder's patch through the corrected evidence gate and independently passed 7/7. We restored its workspace, conversation and protection ledger. The study used the same Observer-first adapter and fresh eight-request allowance as the replay and env closeouts, with two Observer slots reserved. The source script and supplied tests were frozen for this guide-only continuation.

| Native result order | Action | Result |
| --- | --- | --- |
| 8 | Read `docs/pilot.md` | The Observer authored this read directly, and the Coder accepted the exact request. |
| 9 | Patch `docs/pilot.md` | Documents the alpha/gamma example, deduplication, original suite order, unknown IDs and the default. |
| 10 | `python3 -S -m unittest discover -s tests -p test_coupled_pilot.py -v` | Actual explicit check passed **7/7** after the final edit. |
| 11 | Coder-authored `done` | `OK: done`. The report matched the historical seven tests run and one failure event, and the final seven passes. |

The automatic test triggered by the guide edit was separate from the explicit post-edit check. An independent run also passed 7/7. Only the guide changed from the saved endpoint, and the repaired script and protected files retained their exact bytes.

## Preventing an unobserved guide edit

The env closeout spent a Coder turn on an edit before obtaining the guide's text. This revision gives the Observer explicit guidance to ask for the missing anchor. It also converts a high-confidence patch of the last declared Markdown artifact into a same-path read when the retained native conversation has no read or search support. The regular recovery checks still validate that read. The original patch stays in the assist receipt, and the normal evidence gate still validates a subsequent edit.

The model-free control supplied an unobserved patch. Its authored patch stayed in the receipt, and its selected read executed before the guide edit and full closeout. The live Observer chose the read itself, so its assist needed no replacement.

Both live roles used `gpt-5.6-luna` at `bce4772bef51`. All five requests succeeded with zero retries. The Coder used four requests and the Observer used one, for 70,344 tokens. The [measurement record](results.json) binds the saved inputs to the native actions, independent output and raw Coder report.

Repository checks passed 1,421 Rust tests with two ignored, 27/27 TUI replay cases, and 84 Web tests. The initial Rust run with the host's Python 3.9 failed two tests that depend on the unittest diagnostic format. The same revision passed with Python 3.12 selected on the test path.
