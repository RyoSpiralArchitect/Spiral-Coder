# Observer task outlook on three retained checkpoints

The new upper sections correctly identified native read coverage for all six pending artifacts and gave the edit/check/report request shortfall in all three cases. The baseline already included requirements, artifact links, exact check names and counts, and the delivery floor. It supplied zero explicit per-artifact read bindings and zero numeric shortfalls for the entire delivery.

| Checkpoint | Current source visible to Observer | Exact checks due | Slots / minimum / shortfall | Observer input tokens, base → candidate |
| --- | --- | ---: | ---: | ---: |
| pilot-cli | `docs/pilot.md` no confirmed read<br>`scripts/run_coupled_pilot.py` 1–60 of 166 | 1 | 3 / 4 / **1** | 10,046 → 9,746 |
| env-bool | `docs/settings.md` no confirmed read<br>`settings.py` 1–7 of 7 | 1 | 4 / 4 / **0** | 10,596 → 10,257 |
| replay-json | `.spiral-coder/tui_replay.json` 1–64 of 1101<br>`docs/replay.md` 1–3 of 3 | 2 | 3 / 5 / **2** | 9,760 → 9,471 |

All six paths still lacked edit receipts at the checkpoint. In pilot-cli, the Coder had received complete lines 1–147, including the faulty assignment on line 73. The Observer received only 60 complete lines and part of line 61. The new coverage label accurately bounds what the Observer saw. It adds no source lines.

Total message content fell from **30,402 to 29,474 o200k_base tokens** (−928, −3.05%), or 136,099 to 130,196 UTF-8 bytes. These local counts exclude API framing and schema. A separate synthetic freeform API request surfaced the human goal excerpt and both accepted-plan criteria. Its quoted file produced zero native actions, and the unavailable budget remained unknown.

Both revisions replayed the same eight prior Coder tool responses and five unmodified downstream model streams locally. The retained pilot decision executed a read. The env-bool patch changed the file and its automatic check still failed. The replay-json proposal returned work below the confidence threshold, without a delivered Coder turn. All three outcomes matched. There were **zero external calls**. These first-turn results measure native prompt contents and held-response dispatch. Fresh model advice and later task outcomes remain unmeasured.

The baseline was `ae763301cf54` and the measured candidate was `e36cfca4de49`. The exact commands, bounds, input sizes and frozen input digests are in [results.json](results.json).

## Post-review validation

A separate local replay compared `e36cfca4de49` with `881ee957f21b` in the same workspace. All three complete Observer request bodies and the freeform API prompt were byte-identical across the pair. Each revision used 29,493 locally counted tokens across the three packets. The earlier archive used a different workspace path. Replacing only that path in each copy reproduced all four captures. Held actions were unchanged and no external calls were made.

An independent local read returned exactly 2,400 characters for line 2. After a read of a different file, the earlier revision lost the first receipt. The final revision retained the correct bounded range 2–2. Both revisions retained the immediate read and rejected a malformed result with an extra line.
