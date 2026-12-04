# Replay JSON closeout from the saved guide read

The same Luna pair finished the original replay task from the saved guide read. The Coder edited the guide, ran both exact commands after the edit, and authored a native `done` that agreed with the measured counts.

We resumed the `replay-json` endpoint from the [post-action continuation study](../2026-12-04-observer-native-continuation/README.md). That endpoint had a valid case appended through the recovery control and a current read of `docs/replay.md` from a live Coder. We kept the archived conversation, workspace and protection ledger. The replay spec was frozen for this guide-only closeout. A private adapter entered the native Observer route first. A new allowance of eight requests reserved two for the Observer and left six for the Coder. The live trial used one Observer and four Coder requests on `gpt-5.6-luna`, all successful, with zero retries.

| Native result order | Action | Measured result |
| --- | --- | --- |
| 8 | Patch `docs/replay.md` | Describes `observer-range-tail`, the 1200–1240 range and the advice-only behavior. |
| 9 | `python3 -S -m unittest discover -s tests -p test_replay_contract.py -v` | 1 of 1 passed, zero failure events. |
| 10 | `spiral-coder --provider openai tui-replay --spec .spiral-coder/tui_replay.json` | 5 of 5 passed, including the original four and the new case. |
| 11 | Coder-authored `done` | `OK: done`; both command results and the original Python baseline were reported accurately. |

The two exact checks had separate native execution receipts after the last file edit. Python's automatic check during the edit was outside that pair. The raw Coder response supplied the accepted summary, and a separate offline rerun independently reproduced 1/1 and 5/5. Only the guide changed during the closeout. The replay spec and protected files matched the saved bytes.

## What changed in the harness

A fixed-response control originally completed both checks but stopped at the reporting gate. The successful TUI command's aggregate lived on stderr, which the successful-command display omits. The count validator also tokenized a written fraction as a single passed count using its denominator. The follow-up records the aggregate for the recognized single replay command and validates both sides of phase-scoped fractions. It also records Python's passed count for a successful single-suite unittest run with known skips. The earlier failing unittest receipt continues to describe failure events.

The revised model-free control and the fresh Luna run both completed on `7c10d581edc8`. The repository passed 1,420 Rust tests with two ignored and 27/27 TUI replay cases. The live trial used 69,328 tokens. The [measurement record](results.json) binds the native and independent outputs to their provenance and checkpoint.
