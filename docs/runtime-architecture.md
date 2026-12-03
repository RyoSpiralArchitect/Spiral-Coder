# Spiral-Coder Runtime Architecture (WIP)

Spiral-Coder is not "a chat app that sometimes runs commands".
It is a **controlled execution runtime** for LLMs, with human gates and a safety governor.

This document describes the target structure we are converging on:

```text
CLI
 │
 ▼
Session Manager
 │
 ▼
Task Graph
 │
 ▼
Agent Loop
 │
 ▼
Safety Governor
 │
 ▼
Tool Router
 │
 ▼
Tools (exec / file ops / approvals / ...)
```

The point of the layering is to make failures legible and prevent the classic agent drift:
- repeating the same command
- nested git repo disasters
- "Done" without verification
- phase drift (polish advice during core failures)
- approvals and actions getting entangled

The new rule of thumb is:
- runtime overlays learn quickly
- promoted overlays require green eval proof
- source-contract promotion happens through a reviewable candidate artifact, not a silent live rewrite

Related docs:

- `docs/state-schema.md` — typed state ownership and persistence boundaries
- `docs/tui-agent-split-plan.md` — extraction plan for `src/tui/agent.rs`
- `AGENTS.md` — contributor replay/eval policy and high-touch file rules

## Mapping To Current Code (2026-03)

The runtime is already present, but parts are still "in one file". This mapping makes it explicit.

### 1) CLI

- `src/main.rs` (subcommands: `agent`, `tui`, `serve`, `review`, ...)
- `src/tui/mod.rs` (TUI entrypoint, tool_root isolation)
- `web/app.js` (Web UI, longrun agent loop client-side)

### 2) Session Manager

Responsibilities:
- load/resume session
- atomic save + crash resume
- track tool_root / checkpoint / cwd
- (optionally) trace output
- refuse git checkpoint commits when an eval sandbox is only a subdirectory of the real repo

Current code:
- `src/agent_session.rs` (`AgentSession`, `SessionAutoSaver`)
- `src/project.rs` (project scan: stack/git/test_cmd)
- `src/progress_state.rs` (`.spiral-coder/progress.json`, repo-level objective / artifact / verification snapshot used by the progress bridge)
- `src/tui/agent.rs::git_create_checkpoint` (checkpoint creation is limited to tool roots that are themselves the git top-level)

### 3) Task Graph

Responsibilities:
- represent "what work exists" and "what is done"
- allow routing to Coder vs Observer tasks
- persist across runs

Current code:
- TUI tasks tab + TaskRouter: `src/tui/app.rs`, `src/tui/events.rs`
- Web UI tasks list: `web/app.js` (thread tasks)

### 4) Agent Loop

Responsibilities:
- iterative model calls
- append messages (OpenAI tool-call format)
- execute tools and feed results back
- carry required docs/replay/runtime-eval follow-up edits before verification
- enrich verified final handoffs with requested artifact paths and non-command required literals the model omitted
- prefer the fixture/project configured verification command during automatic goal checks
- pause repeated-observation mutation pressure after a malformed file-tool patch so recovery can re-read the target snippet safely
- synthesize a narrow fix-existing mutation when a no-tool turn stalls after enough implementation evidence is already present
- stop conditions + goal checks

Current code:
- TUI/CLI agentic loop: `src/tui/agent.rs::run_agentic_json`
- Required follow-up edit coercion: `src/tui/agent/followup_requirements.rs`
- Final handoff artifact repair: `src/tui/agent/final_handoff.rs`
- Evaluator/meta-harness pressure gates: `src/tui/agent/evaluator_loop.rs`, `src/tui/agent/harness_evolution.rs`, `src/tui/agent/task_harness.rs`
- Streaming adapter: `src/streaming.rs`
- Web longrun loop: `web/app.js::runCoderAgentic`

### 4b) Observer Critique Layer

Responsibilities:
- summarize transcript/tool risk after the coder loop
- surface repo-rule follow-ups such as required docs or replay/eval proof
- emit a typed Coder diagnostic packet with mutation anchor, required follow-ups, verification command, final-handoff literals, and one concrete next action
- emit a typed benchmark plan packet with the next smallest regression lane, case id hint, checks, and success criteria
- expose the same diagnostic packet to TUI and GUI so humans can approve sending it back to the Coder inside explicit `<observer_...>` handoff tags
- route approved `<observer_benchmark_plan>` handoffs through the `benchmark_plan` Task Harness lane so runtime-eval and TUI-replay proposals first land on their matching `.spiral-coder/*.json` spec before patch/verify
- repair malformed benchmark-plan spec patches by synthesizing the smallest JSON update from `case_id_hint` and `src/...rs` evidence when the model drifts after reading the spec
- keep UI proposal truncation separate from diagnostic generation so lower-displayed but required follow-ups do not disappear from the Coder packet
- feed proposal recurrence memory into analyzer-stage risk generation so repeated unresolved findings become first-class risks, not just score bumps
- keep "next improvement" suggestions small enough to feed back into dogfood work

Observer separates attempted actions from successful results. Native results are
matched to preceding tool calls once; a rejected edit cannot create a mutation
anchor or satisfy a documentation follow-up. `execution_evidence` supplies the
same positive write/exec and first automatic-test status checks used by Coder.
Failed automatic tests preserve the write and its failure diagnostic. Exact
successful Rust test-result lines are excluded from the bounded failure digest,
even when their test names contain `failed` or `assertion`. Rust warning headers
and their arrow locations cannot displace the failing test's diagnostic. A
panic retains its location and one bounded following cause line, including
fixture preconditions without an `error` keyword. Real compiler error locations
and bare historical locations remain available. Display filtering
changes neither the native exit status nor evidence decisions. A passing
automatic test without a recorded command supplies no exact replay/eval proof.
Replay/eval proof requires a successful result and the real CLI grammar for the
expected spec; printed command names, help, status masking, another spec and
untracked directory/root changes do not satisfy that requirement. Ordinary
`git status` and `git diff` are observations, not behavioral verification.

Legacy display transcripts cannot establish a file write from an edit marker
alone. Such edits are marked unconfirmed and request an artifact read, rather
than manufacturing a mutation anchor. Command success requires the UI's `exit:`
metadata outside the output fence. These Observer diagnostics are advisory and
do not grant Coder proof or completion authority.

Current code:
- deterministic critique engine: `src/observer/engine.rs`
- Coder handoff diagnostic contract: `src/observer/coder_diagnostic.rs`
- Benchmark planning contract: `src/observer/benchmark_plan.rs`
- transcript/event analysis: `src/observer/detector.rs`, `src/observer/analyzer.rs`
- recurring critique memory: `src/observer/memory.rs`
- repo-rule follow-up heuristics: `src/observer/repo_rules.rs`
- TUI/GUI rendering: `src/tui/ui.rs`, `web/observer/logic.js`, `web/app.js`

TUI next-action transport and repair live in
`src/tui/events/observer_request.rs`. Invalid action contracts trigger at most one
model correction using the original packet, schema validation feedback and the
quoted failed response. Tool identity and arguments are never filled in by the
runtime. Valid uncertainty does not trigger a confidence-raising retry. Changed
Coder context invalidates late advice and pending repair.

Native next-action stream EOF/read failures use
`events/observer_request/reconnect.rs`: one fresh Observer delivery from the
unchanged context, with current budget accounting and no partial response in the
new input. The native receipt supplies a typed interruption cause and the fresh
receipt links to it through `retry_of`. The same pending-work owner handles TUI
and headless recovery, protects a Coder continuation slot, rejects changed routes
or context, and suppresses automatic retry loops after failure. The reconnect
has one wire attempt even if the HTTP adapter requests a compatibility retry.
Authentication, quota and protocol errors never activate it. This is separate
from the existing single schema repair and does not change completion gates.

Coder and Observer share the current `done` vocabulary through
`agent/acceptance_schema.rs`: stable criterion references, exact current commands
and report guidance. Returned arguments still require authored evidence mapping.
If a rejected Observer `done` repair ends at the output limit,
`events/report_closeout.rs` can admit one Coder report-only wire attempt from
remaining budget after rechecking declared native obligations. The same TUI and
headless path restricts execution to `done`. If the native blocked-report validator
rejects the Coder's incomplete report and Coder budget remains, a second
report-only request lets the Coder correct the report. A second refusal ends the
closeout. The native validator supplies feedback from the current delivery, which
waits for both panes to become idle. The Coder receives quoted check references
as plain text. Each request has its own one-wire ceiling inside the shared budget.
`WorkBudget` records the purpose of both requests;
neither rejected advice nor an empty response becomes completion proof.

### 5) Safety Governor

Responsibilities:
- stop repetition loops (same cmd / same output / same error)
- classify failures to route recovery strategy
- detect suspicious "success" (exit=0 but error markers)
- sandbox constraints (cwd/tool_root)
- phase gating (core/feature/polish)

Automatic tests after successful file edits have a typed `NotRun`/`Passed`/
`Failed` outcome, determined by the first runtime status only. A failed test
preserves the edit as a mutation, revokes earlier build and behavioral proof,
and enters `Diagnose` immediately. The agent can inspect the failure before
repairing it without repeating a test already known to fail. A missing or
unrecognized status grants no proof; an untested fix still requires verification.
`src/tui/agent/recovery.rs` owns the phases, and shared file-result accounting
keeps live and restored verification timestamps consistent.

During `diagnose`, fresh recovery obligations take precedence over
trace-derived repeated-observation pressure. Repeated-read meta/evaluator
policies and learned progress prompt overlays are suspended for that phase; saved policies and verification
requirements remain intact. The progress gate counts successful observations
since the last confirmed mutation, using the same correlated-result window as
MetaHarness. Rejected writes cannot reset that window. A real edit permits a
fresh inspection, while unchanged read loops remain bounded. When the same attempted
call is governor-blocked repeatedly by this gate, the block escalates: when the
attempted `read_file` targets a path whose latest authenticated complete read is
known (native full-read header, no partial/truncation marker), the block rejects the
re-read inline and injects that snapshot; partial, failed, and never-read targets are
pointed at `list_dir`/`search_files`. Observation maps key on a normalized lexical
path so `./src/x.rs` and `src/x.rs` share one cached read and one repeated-call
signature.
Fix-existing focus inference prefers a module file that was actually read (e.g.
`tui/mod.rs`) over a guessed sibling (`tui.rs`) that may not exist on disk.
The separate new-repo scaffold
policy retains the recovery gate's existing missing-artifact creation allowance.

The failed-command classifier (`verification::classify_error`) picks the
environment, syntax, path, dependency, network or logic hint shown before the
diagnosis protocol. A failed assertion's message quotes the program under test,
so keywords inside it (for example its `No such file or directory` stderr or a
`parse error` it reported) do not select a runner path or syntax class:
`assertion_message.rs` removes Python/Node/pytest `AssertionError` and Rust
assertion messages up to the next blank line or report structure, and a failure
with no other evidence becomes a logic failure. Genuine `FileNotFoundError`,
`SyntaxError` or missing-command output outside an assertion keeps its class.

Current code:
- `src/tui/agent.rs` (AgentState)
- `src/tui/agent/verification.rs`, `src/tui/agent/assertion_message.rs` (error classifier)
- `src/tui/agent/failure_memory.rs` (shared live/resume repetition state + stuck hints)
- `src/tui/agent/reflection_action.rs` (execution-relevant action identity for reflection alignment)
- `src/tui/agent/progress_gate.rs` (evidence-aware observation and baseline-check pressure)
- `src/exec.rs` (dangerous command checks, cwd validation)
- `web/core/exec.js` (bash→PowerShell normalization, dangerous command guard)
- `web/app.js` (loop governor + goal_check probes + recent-runs memory)

Repetition and progress evidence:

- Reflection `adjust`/`abandon` compares full execution-relevant arguments. A
  changed patch search/replacement, write content, diff, path, command or requested
  working directory is a distinct attempt. Case, digits, quoted whitespace,
  multiline content and suffixes are preserved; call IDs, provider metadata,
  JSON formatting and ignored fields do not change identity. Display summaries
  are bounded independently. This in-memory comparison grants no observation,
  repair, verification or completion evidence and leaves recovery gates intact.
- Reflection repair feedback gets `last_outcome` choices from the shared enum
  contract, so its examples survive the same parser used on the next model turn.
- Replay case-input errors retain the spec, case and original cause before a
  report exists (including target-selection and Observer-input failures). Their
  input paths are relative to the execution root when possible, ahead of bounded
  case labels, so automatic-test digests can retain them in deeply nested runs.
  Empty filter selections explain the input and existing case IDs; they remain
  errors and produce neither check results nor completion evidence.
- Replay schema diagnostics inventory up to four independently invalid check
  positions before the shared shape/kind guidance. The input identity precedes
  the long serde error. This fits the existing four-line automatic-test budget,
  explicitly counts omitted positions, and does not relax validation or edit
  any assertion on the model's behalf.
- Repeated output means the same complete command produced the same output
  consecutively. Different successful commands may all be silent; their empty
  output does not require a strategy change. Command identity preserves case,
  quoted whitespace, suffixes, and multiline content in live and resumed runs.
- In an existing-files task, a first read of a new target remains available even
  after project discovery. Inferred focus and aggregate observation counts cannot
  establish that the target was inspected. Unchanged repeated reads still trigger
  progress pressure, and creation lanes keep their observation limits.
- A baseline verification command must actually have executed before the progress
  gate calls it a rerun. A governor block or user rejection does not count as an
  execution. Subsequent unchanged reruns remain subject to progress pressure;
  completion still requires all applicable fresh verification and acceptance gates.

- A refuted `file exists at <path>` assumption blocks an existing-file patch
  only when its actual target is that exact path. Path text inside another file's
  replacement, a new-file write, or a verification scratchpad is not an existence
  dependency. Diagnostic reads and discovery remain available to gather evidence.
  Diagnostic and verification `exec` calls can also gather evidence regardless
  of how a refuted assumption is worded. The gate uses the same typed execution
  context as proof accounting, including exact project-configured tests and
  root-approved required checks; unknown or extended mutation commands retain
  their assumption checks. This exemption does not bypass independent progress,
  recovery, repetition, or completion gates.
  The exact write-mode formatter that recovery focus prescribes for a failed
  formatter check (`cargo fmt` or `cargo fmt --all`, from `formatter_for_check`)
  is not reuse of a refuted formatting assumption either: it applies the reported
  diff and depends on no premise. Chained, extended, or other mutation commands
  keep the keyword check, and the recovery gate still requires the diagnostic read
  and the exact recheck.
  A subsequent successful read or write of that exact path confirms its existence
  through an event-local result hook; replay applies the same update in transcript
  order using correlated tool-call IDs. Earlier successes, unpaired results, cached
  reads, and plan/think text cannot clear a newer refutation. Reads of a currently
  refuted existence path bypass its cached content so diagnosis inspects the file.
- Fix-existing mutation synthesis/restoration receives the typed recovery stage.
  It does not rewrite diagnostics into patches during `diagnose` or `verify`;
  requested repairs in `fix` and ordinary planning retain their existing behavior.

Command classification:

- `src/tui/agent/exec_classification.rs` recognizes command words rather than
  lowercased/truncated substrings. A filename such as `verification_receipt.txt`
  cannot match the diagnostic `cat` command, and quoted argument text cannot
  turn `echo` into `cargo test` verification.
- The supported shell subset is simple commands, literal quotes, leading
  environment assignments, `env` assignments, `cd` prefixes, `&&` chains, and
  stderr-to-stdout `2>&1`. Every element of an inferred verification chain must
  be a recognized diagnostic or verification command. Git branch/remote queries
  and numeric `sed -n` print ranges have restricted read-only forms.
- File redirects, substitutions, multiline scripts, pipelines, status masking,
  and unknown compound commands are conservatively actions and do not earn
  inferred verification credit. This is not a shell parser or sandbox; unsupported
  benign commands may require an additional explicit verification step.
- An exact configured test command can authorize custom scripts and `&&`
  chains. Matching preserves case and quoted whitespace. It does
  not override unsupported shell syntax or known write flags. Approved benchmark
  `required_checks` retain their separate explicit command-evidence contract.
- Suggested configured checks retain their original case and quoted whitespace;
  normalized failure-memory signatures are never rendered as executable commands.
- `exec_classification/replay.rs` recognizes model-free `spiral-coder tui-replay`
  through the actual CLI parser, including global options and executable paths.
  A preliminary replay is verification rather than an action: it cannot advance
  a mutation timestamp, clear failed-edit memory, or mark a focused fix as written.
  Exact required checks and pending focused failures remain separate obligations.
  Other subcommands, help, malformed options, and unsupported shell syntax gain
  no new verification authority.
- `src/tui/agent/exec_verification.rs` carries the root task's approved required
  commands alongside project configuration. Exact required-command matches are
  verification in live execution, restored generic proof, and restored working
  memory, including custom runners or explicit receipt-writing checks. Assistant
  scratchpads and command substrings cannot grant this authority. The independent
  benchmark ledger still requires every declared check; finishing its custom
  checks does not create a spurious mutation requiring another composite rerun.
- The benchmark proof ledger also renders pending exact commands before each
  model turn and at a rejected `done`. Feedback lists remaining obligations
  together and separates verification from the final report. Combined or altered
  calls do not earn individual command proof. The final-turn prompt permits one
  call and never asks for an extra smoke test followed by a second call.

- `src/tui/agent/exec_proof.rs` shares generic verification timestamp accounting
  between live exec results and resumed transcripts. Any possibly executed action,
  including failure or timeout after partial writes, advances the mutation step.
  An executed verification failure clears both prior verification levels, so an
  older behavioral success cannot mask a newer failed build. Explicit pre-execution
  blocks and user rejections preserve evidence. Resume accepts only the strict
  runtime success header (including the pruning suffix); live execution uses its
  effective return status. A fresh applicable check restores verification credit.

Repair feedback:

- `protocol_lists.rs` owns numbered protocol lists. Positive ordinals must
  introduce item text; embedded exit statuses, decimal versions and numeric
  dates do not create extra plan steps or acceptance criteria. Compact `1)Read`
  remains supported, and real extra criteria still face the same size limits.
- `src/tui/agent/protocol_validation.rs` owns native plan/think/reflection/impact validation.
  It reports independent defects together with field-format guidance while
  preserving all existing acceptance conditions. Diagnostics never modify model
  claims, calls, or signatures. Reflection feedback includes the exact enum choices;
  impact feedback lists bounded current plan references without claiming progress.
  This avoids one turn per missing field or repeating an unexplained invalid value.
- Replay data errors put the failing case/check index and the matching typed
  enum shape before the full schema examples so the bounded automatic-test digest
  and old-result history retain the information needed to repair that check.
  The source remains unchanged and the original failure status is preserved.
- Failed semantic replay reports identify the input spec as well as the failed
  assertion, enabling focused diagnosis of the edited input. Observer parse and
  Coder-system assertion failures explain their actual input surfaces; neither
  check results nor fixture contents are changed by this feedback.
- File-existence refutations recognize canonical `file exists at PATH` and bounded
  literal aliases such as `PATH exists in the repo` and bounded affirmative file
  descriptions such as `the generated configuration file exists at PATH`.
  Negated, conditional, quantified and compound descriptions retain semantic
  handling. Exact target dependencies and
  fresh evidence use the same recognition in live execution and restore. Mentioning
  that missing path as text in another file does not depend on its existence;
  patching the missing file itself still does. General prose retains its existing
  semantic assumption guard.
- Reflection/impact gates that reject missing/invalid blocks or zero native calls explain
  the function/tool interface at that early boundary. A textual XML call
  remains text, the call-count gate still rejects it, and normal verified text
  completion outside those required gates remains available.
- [Cross-provider repair analysis](model-independent-recovery.md) separates these
  fixes from remaining edit-preservation, completion-progress, and evaluation
  contract limitations.

### 5b) Harness Evolution Overlay

Responsibilities:
- persist trace-derived runtime policy overlays outside the ephemeral loop
- feed deterministic `MetaHarness` / `EvaluatorLoop` findings back into later turns
- keep "overlay first, source-contract later" promotion boundaries explicit
- connect green eval runs to merge-ready evidence and failed runs to rollback evidence

Current code:
- `src/tui/agent/harness_evolution.rs` (`ContractPatchProposal`, `HarnessEvolutionQueue`, runtime overlay prompt)
- `.spiral-coder/policy_patch_queue.json` (project-local overlay queue)
- `src/tui/agent.rs` (load/save wiring, telemetry, prompt injection)
- `.spiral-coder/governor_contract.overlay.json` (eval-gated promoted overlay rules)
- `src/main.rs::run_eval` (promotion step from passing eval case to promoted overlay)
- `src/eval_merge_gate.rs` + `.tmp/runtime_eval_*/merge_gate.json` (generated merge readiness / rollback / promoted-overlay evidence)
- `src/main.rs::run_merge_gate` / `spiral-coder merge-gate` (CLI reader for merge readiness, CI status, and rollback previews)
- `src/merge_gate.rs` + `.spiral-coder/runtime_eval.merge_gate_review.json` (human approve / hold review state layered over the latest generated merge gate)
- `src/runtime_eval.rs` (benchmark reports now include agent config plus approximate transcript token telemetry for dogfood/example docs)
- Runtime evaluation completion, command freshness, auto-test provenance, exact artifact checks, and promotion prerequisites are defined in [evaluation.md](evaluation.md). New reports carry `metrics.evaluator_revision: "outcome-proof-v2"`; historical evidence remains unchanged.
- `src/runtime_eval.rs` checks can assert copied tool-root files exist and contain expected literals, so regression specs can prove real artifact mutation instead of relying only on the final assistant text
- `src/runtime_eval.rs` checks can require proof-level verification with `verified_command_seen` and `auto_test_passed`, allowing benchmark-plan cases to distinguish artifact mutation from verified PR-ready closeout
- approved benchmark-plan eval fixtures now cover single-spec updates and compound docs+spec updates, exercising PR-ready artifact sets rather than isolated file edits only
- `src/tui/agent/final_handoff.rs` checks explicit final-answer requirements against the **rendered** `done` answer before recording completion. A nonempty authored summary remains required. Bounded English path categories (a changed Rust file, documentation, a structured spec, or an artifact) resolve from correlated successful file edits; basename-only mentions do not satisfy a full recorded path. One matching path satisfies a category; incidental edits are not all mandatory. Quoted literals and explicitly named unquoted paths are extracted only from the final-answer clause, never from unrelated task examples. In a comma/and list that names a path, short unqualified values are also treated as named phrases; descriptive requests such as "a concise explanation" remain prose. The runtime asks the model to supply missing phrases and never appends them as factual status. Missing items return a correction hint without discarding successful verification. This is a lexical handoff contract, not a semantic judge of arbitrary prose or status claims.
- Legacy text finalizers can append recorded artifact paths and fresh verification commands, but never invent requested status/approval labels. Failed or unpaired tools, stdout success strings, and commands invalidated by a later mutation do not supply that receipt. Execution proof and final-answer completeness remain separate gates.
- `src/tui/agent/benchmark_proof.rs` owns the approved plan's command evidence: every distinct `required_checks` item needs a successful, tool-call-correlated `exec` result before closeout. The harness selects the first pending item in plan order. Command case, quoting, and internal whitespace are significant; only surrounding whitespace and Markdown backticks around plan entries are ignored.
- Successful `write_file`, `patch_file`, and `apply_diff` results invalidate earlier benchmark-plan command evidence, including edits whose appended auto-test fails. Attempts to execute commands outside the approved `required_checks` also invalidate all prior checks when the runtime classifies them as `ExecKind::Action` (for example, `sed -i`). Nonzero exits and timeouts may follow partial writes, so only explicitly blocked or user-rejected actions retain earlier evidence. Benchmark gates and eval reports use the same `execution_evidence::exec_may_have_run` predicate. Explicit required checks remain verification commands even when they use custom scripts. Diagnostic commands and additional recognized verification commands retain prior proof. A failed rerun revokes that required command's earlier success. Proof comes from the runtime's exit-status header, not command output or final-answer claims; external edits and shell mutations misclassified by the runtime remain outside this transcript gate's coverage.
- The compound docs+spec benchmark-plan eval lists and asserts both verification commands separately, so success on the first command cannot satisfy the second requirement.
- Output pruning may append the runtime's `[pruned NL]` suffix to a successful status header; this retains the original command proof. Message-window compaction preserves the active plan's verification exchanges, file-mutation exchanges, and action-exec exchanges together, so trimming history cannot erase success or revive success invalidated by a later edit. The context limit remains a soft cap for these protected exchanges.
- `approved-benchmark-plan-exec-proof-resume` seeds two successful required checks, a later successful shell edit, and a rerun of only the first check. The second check must run again and refresh a stale receipt in the copied fixture. This bounded runtime eval complements deterministic proof/compaction regressions; its seeded transcript is test input, not a record of live model performance.
- `src/tui/agent/benchmark_replay.rs` generates typed TUI replay cases with seeded coder messages, a recorded Observer response, and checks for suggestion parsing and the queued Coder hint. The generated cases run through the actual replay parser and runner in offline tests. This verifies handoff plumbing for the named path; it does not establish live-model performance or test the named source file's behavior.
- The TUI benchmark-plan smoke now runs the generated case using `spiral-coder --provider openai tui-replay --spec .spiral-coder/tui_replay.json --filter review-panel-replay-sensitive`, in addition to the path check. The `spiral-coder` binary must be on PATH when launching that runtime eval; a development run can prepend its `target/debug` directory. The replay command itself uses the recorded response and makes no provider call.
- `src/harness_promotion.rs` + `spiral-coder promote-harness` (reviewable promotion candidate artifact for GUI/TUI or human approval)
- `src/harness_gate.rs` + `.spiral-coder/governor_contract.promotion_gate.json` (human-gated approve / hold / apply-to-contract state shared by TUI and GUI)
- `src/server.rs` + `web/app.js` + `src/tui/promotion_gate.rs` + `src/tui/merge_gate.rs` (review surfaces that consume the same board artifacts and gate files)

### 6) Tool Router

Responsibilities:
- map tool names to tool implementations
- enforce sandbox + approvals
- normalize OS-specific command behavior

Current code:
- `src/tui/agent.rs` (routes tool_calls to exec / read/write/patch/apply_diff / glob / search)
- `src/exec.rs` (exec runner)
- `src/file_tools.rs` (file tools)
- `src/approvals.rs` + `src/pending_*` (approval gating)

### 7) Tools

Current code:
- exec: `src/exec.rs`
- files: `src/file_tools.rs`
- approvals: `src/approvals.rs`, `src/pending_commands.rs`, `src/pending_edits.rs`

## Next Refactor Milestones

1. Introduce `src/engine/` module to make the layers explicit in code.
2. Move session + trace concerns behind a single `SessionManager` API.
3. Promote TaskRouter outputs into a DAG (dependencies + statuses), persisted into the session.
4. Formalize governor decisions as structured events (so UI can visualize "why we stopped").
5. Keep tools stable (their safety properties are the foundation), improve orchestration above them.

## Coupled Coder/Observer task

The [coupled work-loop contract](coupled-work-loop.md) documents native same-task continuation, generation isolation, joint request budgets, artifact preservation, and browser approval feedback. Its integrated pilot is versioned separately from the historical runtime suite.

A valid current Observer primary action below the unchanged 0.75 hint threshold
is not forwarded or upgraded by choosing a secondary action. While native work
remains on a Coder work turn (an outstanding artifact, exact check, diagnostic
read, or a failed edit or check still awaiting repair), the headless driver
returns the Coder an ordinary work slice without the advice, so the iteration
keeps its remaining allowance. In trial T, a pending edit failure did not count:
the iteration closed with 27 of its 32 task requests unused, 20 of them the
Coder's, and without a new edit the run stopped. At the report turn, or
when no native work is left, a declared task with an admitted plan may instead
receive one report-only Coder request from its remaining allowance. The request
exposes only `done`; the Observer's tool, arguments and response contract are not
delivered. Missing checks and artifacts remain pending, and unsupported
completion still fails. Stale replies, malformed envelopes, approval barriers,
exhausted budgets, already-blocked tasks and repeated closeout attempts cannot use
this path. An accepted blocked report can reach the next predeclared iteration
only through the existing progress/no-refusal rule. No progress still stops; caps
never grow. The first such report of a round is returned once as work when it
names a next step and the Coder can still afford one edit, the required checks
and a report.


Pending native recovery owns repair guidance as well as the initial diagnostic
read. `task_harness` suppresses old implementation guesses/coercions until the
correlated failure resolves, and progress feedback retains the failure's cause,
location and exact check. The diagnostic may be in an authored test or a supplied
test; the original scope and preservation gates still decide what can be edited.
A read never grants completion proof, and unrelated successful checks do not
clear the pending failure. This avoids sending an authored fixture failure back
to an unrelated production module merely because that module was read earlier.
Symmetrically, an unrelated successful check does not revoke a diagnosis already
made for the pending failure. An `unlocalized` or `unavailable` focus has no
exact location left to read and never becomes `observed`; once a diagnostic
result has moved it to the fix stage, a different check passing keeps that
stage instead of returning to diagnose. A failure still re-opens diagnosis, and
an `awaiting_read` focus still requires its exact read.

### Follow up after a repeated diagnosis

Two runs of the same failed check in the workspace root can return equivalent
retained failure output. When both required reads also return the same result
and no other process or edit intervenes, the coupled Coder slice can yield
after the second read. The early return requires room for an Observer request
and subsequent Coder work. Later repetitions of that retained sequence reuse
the same diagnostic context.

Both roles receive the failed check, the two failure calls and the completed
read. Observer can use the existing general advice contract to identify one
missing fact and choose a bounded comparison or a supported edit. A new
observation informs the repair and the exact failed check supplies proof after
the repair.

For a clipped Python unittest assertion, a simple module, class or method
check can supply a ready `exec` comparison when the retained failure names one
method in the diagnosed file. Observer can forward the exact arguments to
Coder. The command runs that method and keeps the assertion's changed lines
and the test exit status. When an ordinary failing assertion supplies a
message beginning with a short scalar label such as `case=empty`, its
comparison includes that label from the assertion's message argument. This
lets both roles distinguish loop inputs that fail at the same assertion.
The runner bounds each operand around the first
differing span and marks incomplete output. Live execution and resume use
the same history predicate and a native observation receipt before
preserving the completed diagnosis. The execution ledger expires current exact checks
when this command runs. The advice includes those checks as follow-up work.
The current diagnostic also has a short `check_id` for Coder and Observer.
The ID binds the command to the workspace and failed call. The native check
catalog expands it before approval and execution. The full command remains
available to providers that require signed arguments. A comparison can expose
the failing input and both operands while the original check remains pending.

### Author tests from declared requirements

Coder and Observer receive links from declared test artifacts to the
requirements they exercise. They can check each requested input, control
and assertion against the actual test code before beginning the final
verification sweep. Observer can hand over a concrete scenario or a bounded
read when a complete edit is unavailable. The existing exact checks still
supply native proof, and an independent evaluation can measure test sensitivity.
If an Observer edit supplies only a declared test path and an explanation,
the native delivery layer can keep that explanation as no-tool advice during
an eligible work turn. It preserves confidence and clears the tool and
mandatory response contract. The raw response remains available for audit.

## Resuming after an incomplete closeout

An accepted native `done` call with an `OK: blocked` result and nonempty
`blocked_report.remaining_acceptance` is retained as historical reporting.
Its assistant turn does not replace the resumable work plan, last work
reflection, working-memory strategy or shared strategy summary for either role. These projections require the matching
call ID and adjacent native result; rejected, unmatched and text-only reports
do not qualify. Earlier work strategies, failed-check recovery, approval
barriers, outstanding obligations and the full terminal transcript remain.
If the closeout holds the only validated native plan, its goal and acceptance
are available for plan admission and reporting after resume. A tool turn that
inherits this plan uses it for validation. Work plan snapshots, step labels
and strategy recall resume when the Coder supplies a validated work plan.
No new persisted state, budget, progress credit or completion exception is added.

## Observer intervention decision brief

The Observer prompt derives a bounded brief from native execution receipts before
compaction: the last six proposed actions retain executed/succeeded/freshness
separately, with an explicit omission count. Only the latest unexecuted native
governor rejection can identify a current admission barrier. Complete goal and
acceptance fields quoted by a native Plan Gate rejection can be copied verbatim;
truncated or malformed fields stay unknown. Historical gate messages or strings
printed by executed commands do not become current admission instructions.

The brief uses the current native work ledger's last recorded assist and the
retained calls matched to its exact suggestion. It gives Observer the Coder
decision, read window, execution outcome and latest retained matching result.
Observer can tell whether a repeated read needs a prerequisite, a missing region
or a different action after an observation. Ambiguous repeated call IDs leave
the latest matching result unknown. Recent attempts identify approval refusal,
pending approval and governor rejection even when there is no prior assist.
Consumed advice records execution whether or not its response contract calls
for an explicit Coder decision.

General, diagnostic and handoff prompts all ask for a concise decision rationale
using existing fields: missing fact, consequence of the next observation, a
plausible alternative and remaining capacity. Explanatory placeholders must not
be offered as executable patch bytes. This is advisory guidance, not a semantic
validator or permission expansion. Existing diagnosis, recheck, approval,
confidence and completion gates remain unchanged. No new persisted state or
provider request is introduced.

When the Coder yields its first funded test coverage plan, the focused Observer
review asks for one clarification or bounded source read. The hosted OpenAI
request uses the same typed response shape as diagnostic reads. The original
request and its single format repair use the same schema. If both answers are
unusable, the interactive and headless loops can return once to the already
delivered test plan. This requires a current completed repair and actionable
native work on an ordinary Coder turn. The raw answers and their charges stay
in the ledger and transcript. The Coder chooses its own edit and verification.

A retained assertion comparison is checked against the diagnosis recorded when
it ran. After the Coder edits the implementation, a resumed slice can rerun
that exact failed check. The comparison keeps its failing exit status. A new
independent failure still requires its own diagnosis.
