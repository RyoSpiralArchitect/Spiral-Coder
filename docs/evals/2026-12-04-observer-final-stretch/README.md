# Can the Observer use the failure and validate the proposed replay case?

The same Luna pair ran from the original three checkpoints. The CLI read dropped from 90 lines to the 19 that the Coder had yet to see. The env parser repair reproduced the prior 9/10 result. The replay Observer supplied the missing target fixture in its authored proposal, then an extra closing brace inside its patch argument prevented forwarding to the Coder.

The live run used revision `ace9c4d32baf0` with `gpt-5.6-luna` for both roles. We restored the exact archived prefixes and task workspaces from the [previous comparison](../2026-12-04-observer-preaccept/README.md). Each case got one fresh Observer request and at most one Coder request after delivery. The run used five of six available calls, with zero retries. All five returned successfully. We stopped each case after the first Coder action or refusal to forward advice.

| Case | Live Observer and Coder | Independent result |
| --- | --- | --- |
| pilot-cli | The Observer cited both the expected versus observed case list and the visible `selected = cases` line. It still hypothesized that downstream filtering might exist. The Coder accepted and read only lines 148–166. Reserving the report after that read left at least one artifact edit for a future iteration. | **6/7**. No source or documentation changed. The new lines did not locate downstream filtering. |
| env-bool | The full retained source confirmed the literal old block. The Coder accepted the offered patch and changed only `settings.py`. | **9/10**, matching the previous run. The guide example and verification command remain incomplete. |
| replay-json | The proposed new case included top-level `coder_messages` with a completed failure-like assistant reply. The nested `json_value` had one surplus closing brace. The normal validator requested a repair and the trial stopped at its registered limit. | The live workspace stayed at **0/1** on the static check and **4/4** on the original replay cases. |

## Fixed response and format controls

Replaying the prior responses on both revisions produced identical workspaces. On the candidate, the actual CLI handoff displayed 71 already-read lines and 19 potentially new lines, with the exact assertion in the Observer’s source window. The env patch still matched the full source read. The actual replay handoff identified the missing target in the old proposed case before the archived Coder’s fixed `accept`. Adding only the missing target messages to that old proposal gave **1/1** on the static check and **5/5** on native replay.

A separate control removed only the final extra byte from the fresh Observer’s nested patch value and appended the resulting row to the original fixture. That control also passed **1/1** on the static check and **5/5** on native replay. Revision `8e6d8d1d57a8` adds this bounded framing recovery. It requires one complete object with unique keys that resolves a replay target. The resulting tool arguments still pass through normal advice and edit validation. The archived provider response preserves the original bytes.

Replaying the exact fresh Observer response through that revision and returning a fixed Coder `accept` executed the recovered native patch. Its workspace also passed **1/1** and **5/5** on the independent checks. That exercised the end-to-end recovery path with zero provider requests. The fresh live run ended before a Coder response for this case.

## Usage and verification

The five matched case/role requests used 61,819 tokens, compared with 61,143 in the prior run (+676, 1.11%). The live replay case had no Coder request. Independent checks passed **15/18** Python test methods and **1/4** complete commands across the three live workspaces. The command that passed was the original replay on the unchanged workspace. All three tasks still had work open.

The repository passed 1,416 Rust tests (two ignored) and 27/27 TUI replay cases on the framing follow-up, and 84 Web tests on the candidate. The [measurement record](results.json) retains separate live and control results, source hashes, actions, and independent command receipts.
