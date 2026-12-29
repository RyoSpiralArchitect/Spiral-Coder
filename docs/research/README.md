# Spiral-Coder research & development

[Documentation](../README.md) · [Use Spiral-Coder](../getting-started.md)

For the complete [evaluation archive](https://github.com/RyoSpiralArchitect/Spiral-Coder/tree/main/docs/evals)
and the nested Rust projects used in live evaluations, use a Git checkout.

The research unit is **Coder + Observer together**. We study how the execution
harness helps that pair diagnose failures, preserve the original task, make a
useful edit and verify it. Separate contexts, tool execution and an authored
"done" message are not themselves evidence of a correct repair.

## Choose a starting point

| Goal | Read |
| --- | --- |
| Understand the runtime | [Architecture](../runtime-architecture.md), [state ownership](../state-schema.md) |
| Follow a task across Coder and Observer | [Coupled work loop](../coupled-work-loop.md), [shared work progress](../observer-work-progress.md) |
| Work on recovery and tool behavior | [Model-independent recovery](../model-independent-recovery.md), [follow-up edits](../followup-edit-safety.md), [file tools](../file-tools.md) |
| Understand what counts as completion | [Task requirements](../task-requirements.md), [evaluation contract](../evaluation.md) |
| Run bounded cross-family self-dogfood | [Runner and frozen contracts](../self-dogfood.md), [task catalog](../../benchmarks/self-dogfood-v1/README.md) |
| Extend Spiral-Coder through a longer coupled run | [Read-only status task](../../benchmarks/self-dogfood-v2/coupled-status/README.md), [frozen runs and limits](../evals/2026-11-11-coupled-status/README.md) |
| Reproduce ordinary runtime examples | [Benchmark examples](../examples/README.md) |
| Practice a small complete coding loop | [Boolean settings and JSONL examples](../../benchmarks/examples-v1/README.md) |
| Try larger repository maintenance tasks | [CLI selection and JSON replay extension](../../benchmarks/coding-v1/README.md#repository-maintenance-with-the-practical-pair-budget) |
| Contribute a change | [Build and checks](../usage.md#build-and-contribute), [contributor rules](../../AGENTS.md) |

## Experiments and open questions

The [context-compression readout](../evals/2026-11-11-context-compression/README.md)
separates provider context from retained native history. Matched captures reduce
Coder message bytes by 38.8% and Observer prompt bytes by 26.4–30.4%, preserving
native evidence projections. One saved-state Luna reporting continuation finishes
in one request. The [fresh R24 run](../evals/2026-11-11-context-compression/long-run/README.md)
completes the catalog repair in two iterations and 70 wires, with six independent
groups passing and one frozen ledger gate failed. The subsequent
[fresh R25 run](../evals/2026-11-11-context-compression/r25/README.md) passes all
frozen chain and independent gates in three iterations (73 task requests,
80 wires); #49 is closed on that bounded result.

The next [coupled-status task](../../benchmarks/self-dogfood-v2/coupled-status/README.md)
adds a read-only command, durable interrupted-budget accounting, npm routing and
a measured guide. Its six-iteration envelope is a harder task under a larger
budget, not a matched comparison with #49. The [readout](../evals/2026-11-11-coupled-status/README.md)
retains failed launches, provider interruption and incomplete candidates.

The [CLI continuity follow-up](../evals/2026-10-31-cli-continuity/README.md)
retains edit-diagnosis provenance across continuation, with newer-failure controls
and replay of the three previously blocked native prefixes. The same GPT pair
then strictly qualifies on CLI source and documentation repair in 17 requests.
That live episode avoids actual edit failures, so completion evidence and direct
recovery-fix evidence remain separate.

The [repository-maintenance readout](../evals/2026-10-31-repo-maintenance/README.md)
raises task complexity with the same GPT pair and budget. The replay extension
passes both exact checks and preserves the existing JSON, while the CLI repair
stops without an edit. Frozen qualification is 0/2; correcting a report-parser
false negative yields 1/2 on the unchanged receipts. Offline replay of the CLI
session reproduces a lost edit diagnosis across continuation. Noisy JSON diffs
and the single-file patch boundary are further self-repair targets.

The [GPT-pair pre-dogfooding readout](../evals/2026-10-31-gpt-pair/README.md)
uses the same binary, tasks and assessor as the preceding Mistral pair. GPT
completed both source-and-documentation repairs in 38 requests. The JSONL pair
reached its final check after two failed patches and a Plan Gate refusal.

The [Observer reconnect readout](../evals/2026-10-30-observer-reconnect/README.md)
implements one native EOF/body-read recovery within the existing task budget.
Both same-pair candidates pass original independent tests, but only settings
qualifies; JSONL retains three Plan Gate refusals and an unverified blocked report.
The live wave did not exercise reconnection. Native TUI/headless transport tests
cover that path, while the retained plans identify a separate continuity issue.

The [plan and report follow-up](../evals/2026-10-29-plan-report/README.md)
adds admitted-plan anchors and native test-count facts shared by both roles.
The adaptive runs retain a checker false positive and its correction, plus an
Observer completion-contract repair that exhausted its output limit.

The [diagnostic-action follow-up](../evals/2026-10-29-diagnostic-actions/README.md)
uses the current native failure location to constrain Coder's next offered tools,
then restores work tools after an actual read. Mistral Large 4 in both roles
qualifies both small tasks with 14 requests each. Frozen qualification, remaining
plan refusals and inaccuracies in incidental report prose are recorded separately.

The [practical examples readout](../evals/2026-10-28-practical-examples/README.md)
starts with short source-and-documentation tasks. After OpenAI quota exhaustion,
Mistral Large 4 fills both roles. A boolean parser repair reaches strict
qualification in one adaptive follow-up; the initial JSONL attempt stopped before
its documentation update. Frozen failures, report-contract alignment, quota
retry repairs and an offline report-assessment correction are recorded separately.

The [budget-rhythm readout](../evals/2026-10-27-budget-rhythm/README.md) implements
a bounded transport-rejection pool, protected Observer capacity, truthful blocked
reports and development milestones under a new explicit prompt. Four fixed
Luna/Large 4 episodes spend 77 requests; none qualifies. The new cadence runs,
but both treatment episodes stop on Mistral body interruptions. One candidate
has only a no-op edit receipt; the other regresses a later-failure control and
then fails to compile. No repair-performance improvement is established.

The [failure-routing readout](../evals/2026-10-26-failure-routing/README.md)
uses a Gemini-free Luna/large-Mistral matrix in both directions, with separate
baseline and candidate attempts: 101 requests, no independently qualified repair.
The runtime retains distinct failed checks through handoff and actual context
pruning; seven malformed Mistral opening prefixes recover live. A later Observer
stream interruption and blocked truthful incomplete reports identify the next
control-flow questions.

The [Observer-return readout](../evals/2026-10-26-observer-return/README.md)
compares a cache-corrected baseline with repeated Coder slices, fresh-failure
handoffs and narrow JSON opener recovery: four attempts, 77 requests. Luna's
new trajectory records three failure handoffs and passes the visible test, but
its patch regresses later-failure controls and does not qualify. The new Argon
episode stops at a provider HTTP 402 before Observer; two retained malformed
Large 4 responses recover in offline replay. Freshness across multiple failed
checks and overbroad candidate state transitions remain open questions.

The [visible-regression readout](../evals/2026-10-26-visible-regression/README.md)
records two episodes and 42 requests with a protected, executable failing test
and the original six independent controls. Neither pair repaired the defect;
both stayed natively incomplete. It changes the task presentation and prepared
baseline, so it is reported separately from a runtime-only comparison. Post-run
review also found shared Cargo cache ambiguity; the readout preserves that
limitation and the runner now invalidates package artifacts between copies.

The preceding [cross-family readout](../evals/2026-10-25-self-dogfood/followup-r5.md)
records six episodes and 131 provider requests across its full series. No repair
candidate qualified. The latest Luna→Argon run reached native completion but
left the behavioral defect; Argon→Large 4 stopped after malformed Observer
output. Those failures motivate the visible reproducer, no-op edit handling,
and retaining useful diagnosis when an action cannot be executed.

Other entry points:

- [Model capacity comparison](../evals/2026-10-23-capacity/README.md)
- [Small-model repair iterations](../evals/2026-10-24-small-model-repair/README.md)
- [Format recovery](../evals/2026-10-25-format-recovery/README.md)
- [Historical benchmark milestones](historical-milestones.md)

## Keep claims tied to evidence

Record native completion, actual mutations, executed checks, independent
qualification, file scope and request accounting separately. Freeze the task,
driver, limits and baseline before calls. Retain unsuccessful and interrupted
attempts. A passing local suite establishes its covered regressions, not a
general repair success rate; a model-generated candidate still needs review
before adoption. See the [evaluation contract](../evaluation.md) and
[self-dogfood boundary](../self-dogfood.md#assessment-and-evidence).

The project began as a two-day Mistral hackathon experiment. The
[earlier full overview](https://github.com/RyoSpiralArchitect/Spiral-Coder/blob/394a339fa3ab37e4ffa40f9257489199f8cef731/README.md)
retains the former long-form README for provenance; current usage starts in the
[getting-started guide](../getting-started.md).
