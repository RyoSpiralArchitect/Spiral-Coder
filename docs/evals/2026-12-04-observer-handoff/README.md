# Observer handoffs at three retained Luna checkpoints

The candidate reduced the handoff from 2,426 to 1,926 tokens across three fixed action envelopes (20.6%). The three new live Observer responses produced two Coder handoffs. Both Coders wrote a leading `decision: accept` without the requested block heading. The native dispatch selector recorded **0 events in 2 eligible accepts**. One Coder independently chose the exact delivered action. The other chose its own patch.

## Live first actions

Both roles used `gpt-5.6-luna`. The frozen budget allowed one Observer call and, after a forwarded action, one Coder call per checkpoint. The run used five calls. No upstream request was retried.

| Checkpoint | Historical first Coder action | New Observer and Coder |
| --- | --- | --- |
| pilot-cli | Accepted a repeat of the immediately preceding source read, then attempted a different `apply_diff` that failed. | Observer proposed the previously clipped lines 148–166. Coder independently requested those lines and received their contents. The explanation incorrectly placed the failing selection branch in that tail. Its assignment was already visible at line 73. |
| env-bool | Accepted the proposed source patch and attempted it verbatim. The native evidence gate blocked that first attempt. | Observer proposed a patch with 0.99 confidence. Coder accepted, then changed the source with different patch arguments. The mutation succeeded and the automatic suite still failed on the outstanding documentation requirement. |
| replay-json | Accepted the proposed JSON patch and executed it on the first attempt. | Observer proposed a patch with 0.72 confidence. The native 0.75 threshold withheld it. The prescribed cutoff left this case with one Observer call. |

First execution of an independently matched proposal was **1/3 in each live arm**, on different cases. The original trials had 3/3 handoffs and 3/3 written accepts. The new trial had 2/3 handoffs, 2/2 written accepts, 1/2 matching native first selections and 0/2 instrumented dispatches. The prospective measure retains all three frozen checkpoints in its denominator. Entering a missing deterministic branch, executing a runtime replacement, applying an independently proposed edit, and completing the task have distinct evidence requirements.

## Replaying the actual replies after the parser change

The same five provider response streams were replayed byte-for-byte with no new provider calls. At `7ce6c84f86de10edb8f52ca4d9782d34d61dd761`, the native selector recorded **2/2 dispatches** for the two leading bare accepts, up from 0/2 on the live candidate. Both selected actions executed. The pilot read already matched. For env-bool, the router discarded one mismatched patch and applied the delivered patch verbatim. The native mutation succeeded and its automatic test still failed on documentation. Replay-json again returned work below the confidence threshold. Raw independent adherence stayed at 1/3 because the provider responses were held fixed. A third replay on final code `b0c69db5d53a9203066630b6dde790c06e986a6a` reproduced every per-case selection, gate, mutation and low-confidence outcome listed in the parser comparison. Both post-fix replays used zero new model calls.

## Held-response comparison

The same reconstructed Observer envelope and original Coder reply were evaluated on each build. The candidate retained the same delivered action identity in 3/3 cases. Following explicit accepts with the expected block heading, exact native selection increased from 2/3 to 3/3. Executed exact actions stayed at 1/3. The native progress gate blocked a redundant read in pilot-cli, and the evidence gate blocked the env-bool patch. The replay-json patch executed successfully. A separate no-tool accept selected the offered read and encountered the same progress gate. Override and defer controls retained the Coder's alternative tool.

| Message contents over three checkpoints | Base | Candidate | Change |
| --- | ---: | ---: | ---: |
| Observer input, `o200k_base` tokens | 31,357 | 30,402 | −955 (3.0%) |
| Coder handoff, `o200k_base` tokens | 2,426 | 1,926 | −500 (20.6%) |
| Coder handoff, UTF-8 bytes | 11,369 | 9,158 | −2,211 (19.4%) |

Full copies of the action arguments went from three to two for the bounded read and from two to one for each patch. Token counts in this table sum individual message contents and exclude chat framing.

## Provider usage

| Case-role slots | Requests | Input | Output | Total |
| --- | ---: | ---: | ---: | ---: |
| Historical, all roles | 6 | 73,526 | 4,012 | 77,538 |
| Historical, same five slots as candidate | 5 | 58,750 | 3,541 | 62,291 |
| Candidate Observer | 3 | 30,432 | 2,583 | 33,015 |
| Candidate Coder | 2 | 26,868 | 699 | 27,567 |
| Candidate, all roles | 5 | 57,300 | 3,282 | 60,582 |

The five matched case-role slots used 1,709 fewer provider-reported tokens (2.7%). Those responses were newly sampled. The held-response comparison isolates changes in message size. The unmatched historical replay-json Coder used 15,247 tokens.

## Provenance

The base was `6fe4a1919cf31a8bda1385108a14a24dc5ab53c3`. The live candidate was `a0e6e6838cbb8a07cac53f53fab36ccf4ab6dc24`. The original ladder was captured on an earlier revision. Historical Coder actions, tool results and usage came from the native records. The original raw Observer responses were unavailable. Each offline pair reused one reconstructed envelope, including a reconstructed rationale for env-bool.

The harness imported the original task and parent ledger, replayed the original two or three Coder calls before the Observer checkpoint, and verified the resulting tool receipts and original conversation content at the boundary. A transport adapter sent native hosted payloads through a call-limited relay. Native policy and tool execution handled the subsequent action in a copied fixture. One local bookkeeping guard was corrected before the third case contacted the provider. This study ends at the first Coder attempt and supplies no task-completion or general capability estimate. Per-case counts, receipt provenance and freeze hashes are in [results.json](results.json).
