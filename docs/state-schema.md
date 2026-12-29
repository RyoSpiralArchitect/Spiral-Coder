# State Schema

This document defines the main state surfaces in `spiral-coder` and which layer
owns each kind of data.

Explicit task requirements are owned by `src/tui/agent/requirement_proof.rs`.
The contract lives in the original human message; pending artifact/check/baseline
obligations are derived from paired native exchanges. There is no additional
persistent store. Both Coder and Observer use `TaskObligations.task_requirements`;
Web completion uses the same native projection. See [task requirements](task-requirements.md).
`execution_evidence.rs` parses confirmed exec success/failure from the complete
correlated runtime result before the advisory packet truncates its display text.
An unrecognized result has `succeeded: null`; it may have executed but cannot
prove a required failing baseline. No new persisted status field is introduced.
If the original task explicitly requests standalone `Before: FAILED` and
`After: PASSED` lines and its declared baseline and final requirements have
current proof, `final_answer.standalone_outcome_lines` gives both roles the
exact lines to author. The native done gate checks individual lines in the
summary. Explicit quoted, backtick-delimited and bare outcome labels are recognized,
including the conditional wording `only if supported`; examples and negations do
not create a report requirement. A blocked report can still describe pending work.
An overlength `read_file` request reports its inclusive line count, the
first legal window and the start of the remainder. Coder file reads and
Observer repair feedback use the same bounds. The original request is
rejected until a valid range is proposed.
The same projection exposes `required_diagnostic_read` from `RecoveryFocus` while
its correlated failure still awaits inspection. Its path is the failure location,
not authority to edit that file. Both Observer consumers validate a confident
tool suggestion against this pending read before forwarding or using their one
repair attempt; no-tool and uncertain advice is not retried for confidence.
The Coder's `next_action::Contract` projects the same current diagnostic read
into a `diagnose` phase with an exact-path `read_file` schema and runtime
refusal for other proposed actions. `done` stays available for a blocked report;
the final shared report slot wins over diagnosis. Actual failed reads release
the narrow schema for ordinary access/path diagnosis without resolving the
failure. A read that fails only because a declared artifact without native edit
receipts does not exist yet is not a failure to diagnose. The recovery stage,
reflection requirement and agent state stay as they are, and the hint says to
create the file. When a later slice restores a pending edit diagnosis from
history, it skips such a read as well. In S31, three writes creating the test file were held after
such a read. `task_requirements.pending_artifact_paths` is a deduplicated projection
of declared artifacts without native edit receipts, shared with both roles and
the next-action contract. These fields add no persisted state or proof authority.
For a pending Markdown artifact, a current partial read can also yield
`task_requirements.document_ending`. It cites that read and gives native
`read_file` arguments for the final twelve lines so an append can use an
observed anchor. Both roles receive the same suggested window. Editing a
declared file through the shell leaves its native file-edit obligation open.
While a correlated recovery failure remains pending, module-discovery guesses
from older reads cannot supply a replacement repair target or rewrite an
observation into a different source read. Fix-stage guidance and observation
stall feedback use the same pending failure, even after its required read.
This adds no persisted field or edit authority. Actual successful checks resolve
the existing recovery obligations before ordinary discovery hints resume.

`report_outcomes.rs` derives `final_answer.outcome_rows` only for recognized,
explicit before/after test-result report clauses. Before is the last confirmed
check before the first mutation; after is the latest check after the last
mutation. Missing/unknown proof stays NOT RECORDED or NOT VERIFIED. These rows
must appear in the authored summary and never create execution proof.
`structured_output.rs` and the protocol/Observer adapters derive normalized
fields from retained authored text; they do not mutate native call arguments or
create durable state. `repair_brief.rs` derives recent failing check/case identities
from correlated native results. `report_surface.rs` removes only an exact current
report-context echo for validation/display. The original transcript remains owned
by `AgentSession`; these projections grant no execution or completion authority.
JSON protocol selection recognizes an already-open legacy field even after a
prose preamble. A JSON example inside that field remains field data and cannot
silently replace the enclosing plan or supply its missing acceptance criteria.
`FailureMemory` is reconstructed from the current human task's correlated native
history. A matching successful automatic check clears the failed command's
in-memory repetition counters in live execution and resume. This creates no
explicit `exec` receipt and does not discharge exact task requirements.
`RecoveryFocus` derives bounded failing test identities from its diagnostic
summary and exposes them in the pending verification hint as diagnostic-only
context; these names do not prove a case outcome. Successful automatic tests
can satisfy the generic verification floor, but any later mutation requires a
fresh verification result before successful completion.
The PR-ready handoff decision flow is exercised by
`tests/fixtures/runtime-self-fix-pr-ready-merge-approval/src/tui/agent/merge_approval.rs`
and its runtime-eval case; it is fixture code, not a second production state owner.
Confident Observer `done` advice uses the same authored-summary normalization and
report validator as Coder, after checking its native acceptance citations. A
missing report field withholds forwarding and can use the existing one repair
attempt. The advice remains advisory; it creates no completion receipt. Uncertain
or no-tool advice is not retried to increase confidence.
Repair feedback retains up to 640 characters, prioritizing the actual missing
report fields over the report validator's generic instruction preamble.
TUI `Message.raw_content` is owned by the in-memory pane message and stores the
original successful Observer response before formatting. The coupled-run report
exports it alongside `observer_display`; it is not a second session store and
does not enter provider requests, task proof, or suggestion execution. Earlier
coupled reports without this optional field retain only formatted successful
Observer answers, so they cannot establish which format fallback was used.

The goal is simple: new features should not invent "just one more place" to
store state without first choosing the correct owner.

## State layers

| Layer | Owner | Lifetime | Backing store | Examples |
|---|---|---|---|---|
| Provider/runtime config | `src/config.rs` | process / launch | CLI args + env | `PartialConfig`, `RunConfig` |
| Project-local TUI prefs | `src/tui/prefs.rs` | cross-session | `.spiral-coder/tui_prefs.json` | `TuiPrefs`, `PanePrefs`, `coder_realize_preset`, pane model/provider/mode |
| Session persistence | `src/agent_session.rs` | resumable run | `session.json`, `.spiral-coder/tui-session.json` | `AgentSession`, `ObservationCache`, recent reflections, `SessionBridge` |
| Coupled task budget and receipts | `src/work_budget.rs` | same human task, resumable | `.spiral-coder/tui-work.json` / `.spiral-coder/web-budgets/<task-id>.json` | immutable cap/root, wire requests, assist outcomes, preservation baselines |
| Browser native task | `web/core/work-loop.js` | thread task, reloadable | `spiral-coder.work.v1.<thread>` localStorage | native calls/results, revision, pending advice, request/assist receipts |
| Pending browser edits | `src/pending_edits.rs` | server process, until resolved | memory only | original/prepared content, preserved task budget, approval preview and correlated native result |
| Native message provenance | `src/task_origin.rs` | resumable run | optional `origin` in session messages | human task versus runtime continuation/feedback; stripped before provider requests |
| Provider tool continuation | `src/streaming/provider_metadata.rs` | resumable exchange | optional `tool_calls[].extra_content.google.thought_signature` | opaque Google metadata attached to the original call; not execution evidence |
| Unresolved edit attempts | `src/tui/agent/edit_failure.rs` | current human task | reconstructed from correlated transcript exchanges | failed edit count, repeated arguments, last successful edit reset anchor |
| Verification failure ownership | `src/tui/agent/recovery_focus.rs`, `recovery_obligations.rs`, `recovery_snapshot.rs` | current human task, resumable | optional local tool-result metadata | newest failure to diagnose plus older unresolved checks; each retains its own location and observation state |
| Project-local repo progress snapshot | `src/progress_state.rs` | cross-session | `.spiral-coder/progress.json` | current objective, completed artifacts, verified commands, repo-level progress bridge memory |
| Project-local reflection ledger | `src/reflection_ledger.rs` | cross-session | `.spiral-coder/reflection_ledger.json` | recurring wrong assumptions, next minimal actions, reflection counts |
| Project-local harness evolution queue | `src/tui/agent/harness_evolution.rs` | cross-session | `.spiral-coder/policy_patch_queue.json` | trace-derived runtime overlay proposals, seen/applied counts, promotion readiness |
| Project-local promoted governor overlay | `src/tui/agent/harness_evolution.rs` | cross-session | `.spiral-coder/governor_contract.overlay.json` | eval-gated promoted harness policies, green case IDs, stable overlay defaults |
| Project-local contract promotion candidate | `src/harness_promotion.rs` | generated artifact | `.spiral-coder/governor_contract.promotion.json` | UI-ready candidate list, patch previews, promotion decisions for `shared/governor_contract.json` |
| Project-local contract promotion review gate | `src/harness_gate.rs` | cross-session | `.spiral-coder/governor_contract.promotion_gate.json` | human review decisions like approved/held/applied, GUI/TUI gate state for source-contract updates |
| Runtime eval merge gate | `src/eval_merge_gate.rs` | generated artifact | `.tmp/runtime_eval_*/merge_gate.json` | merge readiness, rollback availability, promoted overlay paths, checkpoint status |
| Project-local merge gate review state | `src/merge_gate.rs` | cross-session | `.spiral-coder/runtime_eval.merge_gate_review.json` | human approve/hold decisions for latest runtime eval merge-gate cases, shared by TUI and GUI |
| Observer/Coder diagnostic contract | `src/observer/coder_diagnostic.rs` | per Observer run | API/formatted Observer output | `CoderDiagnostic`, `MutationAnchor`, required follow-ups, verification command, next Coder action |
| Observer benchmark plan contract | `src/observer/benchmark_plan.rs` | per Observer run | API/formatted Observer output | `BenchmarkPlan`, case id hint, lane, required checks, success criteria |
| Observer critique memory | `src/observer/memory.rs` | per Observer thread / API caller | request/response payload, Web thread state | `CritiqueMemory`, proposal recurrence counts, analyzer-stage recurring risk bias |
| In-memory orchestration state | `src/tui/app.rs` + `src/tui/agent/task_harness.rs` + `src/tui/agent/meta_harness.rs` + `src/tui/agent/evaluator_loop.rs` | live TUI session / live coder loop | memory only | `App`, `pending_auto_fix`, `TaskHarness`, `TaskLane`, `ArtifactMode`, `MetaHarness`, `FailurePattern`, `PolicyDelta`, `EvaluatorLoop`, `EvaluatorFinding`, `PolicyPatch` |
| Intent state | `src/tui/intent.rs` | live session, optionally persisted later | memory only today | `IntentAnchor`, `IntentUpdateKind`, normalized constraints/success criteria |
| Web message provenance | `web/app.js` + `web/core/state.js` | Web thread lifetime | browser-local thread state | optional `message.origin` (`user` or `runtime`) for human messages versus runtime handoffs |
| TUI next-action repair | `src/tui/events/observer_request.rs` + `src/tui/app.rs` | one Observer assist request | memory only | `ObserverAssistRequest`: source-context stamp, active prompt, one action repair, one typed stream reconnect and failure owner |
| Web recovery attempt history | `web/app.js` + `web/observer/logic.js` | Web thread lifetime | browser-local thread messages | existing `metaKind=observer_next_action` and `metaTargetId` identify assistance already attempted for a Coder message |
| Replay/eval fixtures | `.spiral-coder/*.json` + `src/runtime_eval.rs` + `src/tui_replay.rs` | versioned test input/output | repo files + `.tmp/` artifacts | runtime eval spec, TUI replay spec, reports, file-existence/file-content checks |

## Current ownership map

The Web recovery assistant uses its persisted message metadata to avoid retrying
the same automatic next-action request after a page reload. A recorded Observer
assistant entry for the same Coder target counts as an attempt even when the
request failed, was stopped, or was interrupted. A new Coder target can trigger
new automatic assistance; the explicit next-action button can still retry an
existing target. No separate retry ledger is stored.

Web provider presets update the Chat/Coder routing fields supplied by that
preset. They preserve workspace, approval policy, explicit Observer routing,
and other runtime preferences. Connection checks and dialog focus are transient
UI state; a failed status refresh clears stale server capabilities and can be
retried with Refresh.

Explicit Web API keys live only in the three pane input states. Legacy
`apiKey`, `chatApiKey`, `codeApiKey`, and `observerApiKey` configuration fields
are excluded when loading and persisting configuration. A routing change
clears a pane's explicit key when its effective provider or base URL changes,
including a URL inherited from Chat. Independent Observer routing and its key
remain intact when their destination is unchanged. Cross-pane key fallback is
allowed only for the same provider and base URL; an independently configured
Observer key must never be used for a newly selected Chat/Coder destination.

### 1. Runtime/provider config

Code:

- `src/config.rs`

Owns:

- provider/model/base URL selection
- mode/persona defaults
- temperature/max_tokens/timeout
- provider-specific defaulting and normalization

`PartialConfig::resolve()` retains its launch-time authentication checks. TUI
startup and provider selection use `resolve_for_interactive_setup()`, which
performs the same structural validation but defers missing Mistral/Anthropic
credentials until send time so `/keys` remains accessible. Every TUI provider
request validates the destination pane before starting; a blocked send preserves
its draft. This adds no persisted credential or readiness state.

Restoring a different TUI provider/base URL or changing `/base_url` resolves the
new target's environment credential; an explicit key from the previous target
is not carried across. Unchanged provider/endpoint settings retain their explicit
key. The preferences JSON format remains unchanged and stores no credentials.

Should not own:

- live session memory
- replay artifacts
- intent drift state

### 2. Persistent TUI prefs

Code:

- `src/tui/prefs.rs`

File:

- `.spiral-coder/tui_prefs.json`

Owns:

- per-pane preferences that should survive restarts
- global TUI knobs like language, auto-observe, realize preset, right tab

Examples:

- `TuiPrefs`
- `PanePrefs`
- `coder_realize_preset`
- `ui_lang`
- pane `provider/mode/model/base_url/persona/temperature`

Should not own:

- evidence from tool use
- stuck-case history
- observer suggestions from the current live run

### 3. Session persistence

Code:

- `src/agent_session.rs`

Owns:

- resumable chat/tool history
- recent reflection summaries
- observation-backed memory that is useful across resumes
- typed resume bridge memory such as last good verification and repeated dead-ends

Examples:

- `AgentSession`
- `ObservationCache`
- `ObservationReadCache`
- `ObservationSearchCache`
- `ObservationResolutionCache`
- `SessionBridge`
- `SessionVerificationMemory`
- `SessionAcceptedStrategy`
- `SessionDeadEnd`

This is the right home for typed operational memory such as:

- canonical path resolution
- evidence-backed observations
- recent successful commands used for `done` citation
- accepted strategies that were already matched to successful follow-up actions
- repeated dead-end commands that should not be retried first after resume

Resume repair:

- `src/session_resume.rs` checks tool-call/result pairing before the saved
  transcript is sent to a provider again. Call IDs must be nonempty and unique
  within an assistant's tool-call group; every result must match a pending ID.
- A missing, duplicate, or mismatched result discards the entire still-pending
  exchange and its following tail, keeping earlier complete exchanges intact.
  An orphan result after a complete exchange is discarded without removing that
  completed exchange. Repair is idempotent: its output needs no second repair.
- If repair changes history, `AgentSession` rebuilds reflection summaries and
  the session bridge from the retained prefix so discarded tail metadata cannot
  supply verification or recovery hints. Valid sessions keep their seeded state.
- Repair changes history, not the filesystem: interrupted tools may have already
  produced side effects. A missing result is not evidence that an action failed.

Request context compression:

- `src/tui/agent/context_compaction/` owns disposable provider projections, not
  persistent state. New Coder turns retain native messages in `AgentSession`;
  recovery, approval, evidence, requirement checks, budget accounting and Observer
  validation always read those original messages. Previously shortened sessions
  remain loadable; omitted historical bytes are not reconstructed or certified.
- Above a 64 KiB metadata-free serialized-message target, the Coder projection
  replaces eligible old complete exchanges with a labelled historical digest.
  It keeps the last eight tool turns and sixteen messages, current observations
  and check receipts, unresolved diagnostic checks, recovery transitions, held
  proposals, approval refusals, latest structured anchors and admitted plan.
  Human, runtime and system messages remain intact. Signed, ambiguous and
  incomplete exchanges are retained. Eligible exchanges from earlier human tasks
  have a separate digest before the current task root. Each digest displays up
  to twelve historical action excerpts and counts omitted entries. A recognized
  outdated read in the current task contributes its file and range header.
  Native actions from the current task establish its execution and completion
  proof.
- On a compacted current task, the Coder digest can include `role_history`.
  Observer requests use the same receipts with the Observer perspective on long
  tasks and when a review, handoff or comparison is available. First person
  identifies the role continuing the task across invocations. A Coder edit
  requires a changed file-tool receipt with a unique call ID and matching path.
  A focused review records the Observer's proposal, the Coder's explicit reply
  and any later confirmed edit to that path as separate events. Terminal
  Observer advice is quoted as a proposal with its source task ID. A Coder's
  accepted incomplete report can be quoted separately when its summary matches
  the recorded `done` call. Each role can repeat the same error. A new human
  task starts a new scope.
- A captured unittest comparison carries its original check and read IDs.
  Where a full native read shows the failing single-line positional
  `self.assertEqual` and exactly one supported expression reads stdout, the
  display pairs each operand's changed lines with its source expression.
  Other forms retain the signed frame. A later successful run of the same
  check in the same directory retires that comparison. The native transcript
  and completion checks keep their original inputs.
- A fresh comparison of decoded JSON stdout can record `unchanged_after_edit`
  for a labelled input with unambiguous differing integer fields.
  It links a pair of consecutive source-bound comparisons of the same labelled
  input to one declared source edit and its subsequent failed baseline check.
  Both captures must agree on the assertion site, command, working directory and
  all differing field values. The role history cites the native call IDs and
  can quote a short excerpt from the patch. The Observer can ask the Coder
  to vary one input on a disposable copy and predict which output would
  distinguish competing explanations. A saved projection grants no execution
  authority or verification credit.
- For a fresh repeated difference, `task_obligations.input_probe` can offer
  a diagnostic exec check. It binds one unittest method, assertion line, input
  label, native test-source hash and observed integer values. Its two comparison
  IDs bracket `source_edit_count` changes to one declared source file.
  Additional writes to explicitly declared Markdown documentation are counted
  in `documentation_edit_count`. All of these writes must precede the failed
  recheck. The single-edit attribution in role history requires exactly one
  source edit and zero documentation edits. When the test
  invoked a local build on a disposable directory containing an identifiable
  JSON record array, the check runs the same CLI twice on a separate copy at
  the same path. It verifies the original public output, removes the last
  record and reports the two measured outputs. The receipt can include up to
  eight other changed public integer values, with their JSON pointers and
  before/after values, even if the failing totals stayed fixed. Ambiguous inputs, source drift
  and failed controls yield an inconclusive result. A high-confidence Observer
  request to reread an edited file already read in full can carry this exec
  instead. The Coder retains its accept, defer and override choices. The
  original declared check remains the source of verification credit.
  After a registered experiment succeeds at the workspace root, recovery keeps
  the observed failure open for the next source read or edit. Both roles can
  reconstruct `receipts.fixture_measurement` using the workspace root and the
  registered native exec. The tool row saves the validated result in
  `recovery_focus.fixture_measurement` before stdout display truncation.
  Older rows use their complete stdout when available. Both paths check the
  command and bound control values. A later edit, executed command or tool
  result with ambiguous attribution marks the measurement as historical.
  The optional `directory_references` array samples up to four literal JSON
  pointers in other fixture files whose values name a parent directory of
  the varied input. Each entry names the file, pointer and directory observed
  on the control.
  A directory entry added or removed by the control or variant makes the
  fixture experiment inconclusive. The ordinary exec freshness rules
  still apply to prior verification because the originating test may build code.
- `task_obligations.prior_failed_revision` recalls a failure recorded on an
  earlier revision of one file while the original check is pending. The Coder
  and Observer see its path, the call identifying the source, SHA-256 of the
  reconstructed bytes, the changed line from that revision and the edit that
  replaced it. `failure.exact_failure_call_id` identifies a failed native run.
  A source-bound comparison on those bytes can also provide its input label,
  call ID and observed and target values. After an edit, a failed rerun and
  the required diagnostic read, `post_edit_comparison` can identify the fresh
  failure call and its registered focused check. On a work turn an eligible
  Observer proposal to restore the exact old bytes or reread the reconstructed
  source can forward this check to the Coder. The reread requires a current
  byte-for-byte match on disk. The Coder can accept, defer, or override.
  A subsequent labelled capture has its own call ID and field values in
  `later_measurement`. Both inputs remain available. Rerunning the original
  check retires the measurement of the preceding failure.
  The runtime follows up to 96 correlated results in the same task. A complete
  native read anchors replay of write, patch and diff operations using their
  native result fingerprints. Up to four tested revisions of a bounded
  source file are compared byte for byte. Declared tasks link the source to
  its baseline check. A task without a declaration can use its sole edited
  file. A passing original check, an unknown mutating command or an
  unaccounted tool result breaks continuity.
  An eligible Observer handoff can cite this history on a read or diagnostic
  action or when a proposed edit would restore those bytes. `restored_by`
  identifies a recorded edit that already did so. A deliberate rollback uses
  the usual edit and verification path. Verification credit still comes from
  executing the original check.
- A single unittest failure can also yield `diagnostic_followup.process_rejection`
  after a complete native read of the failing method. It binds a retained
  `0 == 0` failure to a subprocess call and a nonzero-exit assertion at the
  traceback line. Both roles receive the bounded setup and any following
  stream assertions. A previous assertion may be quoted when its subprocess
  uses the same local and executable operand. The program binding, subcommand
  and fixture still determine whether it supplies a positive control. Only the failing return code
  is an observation. The source excerpts describe what the check requires.
  The original check stays pending after the edit.
- When the comparison of decoded JSON stdout contains unambiguous paired
  integer or null fields, both roles see the public values and the comparison targets.
  A fresh comparison can ground an Observer source edit addressing one of
  these fields. Its primary suggestion carries an optional `output_effect`
  with `comparison_call_id`, `field`, `observed` and `predicted`. The
  validator checks the observed value and that the prediction moves toward
  the target. A transition involving null requires the exact target value.
  Disposable numeric fixture probes still require integer fields throughout.
  Both roles can also receive `receipts.source_branch` for a declared Rust
  source file from a complete native read in the current task. A later edit
  or potentially mutating command retires that read. An intervening uncorrelated
  tool result also breaks the source history. The projection uses
  the recorded bytes and can run without opening the workspace. It pairs
  the comparison and its input label with the local guard definition and the
  two arms assigning a same-named field. Up to three assignments sharing
  one guard are quoted with line numbers. A current registered fixture
  observation can supply the control after its diagnostic exec. These are
  source locations for a hypothesis. A post-edit check measures the effect.
  Identical search and replacement text cannot effect a change.
  A changed file, a potentially mutating command or another run of the
  original check retires the prediction basis. The Coder receives the
  prediction with the advice and the original check measures the outcome.
  A newly executed integer or null capture yields the coupled Coder slice to the
  Observer before the next edit, using the existing request budget when
  an Observer turn, a Coder work turn and a report can still fit. Historical
  receipts on resume do not trigger another yield. The trace records
  `observer_output_comparison` with the native comparison call ID and fields.
  When read or search advice cites the measured numbers, the runtime renders
  its rationale from the correlated stdout and assertion operands, labels
  an older capture as historical, and preserves the requested tool and
  arguments. The raw Observer reply remains available for inspection.
  Before forwarding a high-confidence file search, the runtime previews the
  Coder's recovery and progress checks. If a blocked search names a file
  inside the tool root, it can instead offer a bounded first read of that
  file after validating the replacement. The read identifies its intended
  symbol and does not claim to have found it. Blocked directory searches
  receive feedback through the existing action-repair path.
  During a fix, a partial native read can justify one literal symbol lookup
  in that same file. The requested identifier must appear in the returned
  lines. A completed search of that file in the current observation window
  consumes the opportunity even when the next query uses another spelling.
  The ordinary tool returns the matching line numbers; the read and search
  do not count as an edit or a successful verification.
  A blocked report records an optional `measured_output` with the comparison
  call ID, numeric fields and `current_at_report`. In the displayed report
  and the next iteration's summary, the native measurement supplies the
  numbers and labels earlier output after a subsequent edit as historical.
  Next steps retain proposed actions, target values for other inputs, and code
  spans. Standalone numerical claims in next steps yield to the measured output.
  The original authored summary and next steps remain in the `done` call.
- The target is soft: mandatory context can exceed it. `context_compaction`
  telemetry records version, role, before/after serialized message bytes,
  target bytes, compacted exchanges/messages, omitted historical entries and
  protected overflow. These counts exclude tool schemas and are not billed
  tokens. Compaction adds no provider calls or task-budget allowance.
- Coder shared obligations and all three next-action Observer modes (general,
  diagnosis and continuation handoff) use the same `shared_text_v1` encoding
  when it is smaller. Adding shorter entries preserves the IDs assigned to long
  strings. Repeated strings of 64–255 bytes may share an entry when that saves
  space. A single-key `{"$context_text":"t1"}` object in `value` identifies the
  exact string in `texts`. A source tag collision disables encoding. No string is shortened
  by this encoding. The prompt instructs the model to expand references before
  copying literal commands or report requirements. These references are distinct
  from executable/citable check IDs and are never resolved in native arguments.
  Actual wire tool schemas, stored packets, authored replies and validation do
  not change. Observer payloads also omit JSON indentation.
- The Coder obligations prompt can point to the full human message by its
  opening text when exactly one user-role message matches. An ambiguous opening
  keeps the native excerpt. Both roles read pending items on individual
  requirements when their aggregate list repeats those items exactly.
- The general Observer prompt carries strategy, handoff and budget fields in
  the obligations and budget objects. Its task horizon retains the delivery-fit
  result and the bounded summaries. Diagnosis and handoff carry a standalone
  horizon. The general prompt takes report facts from
  `task_obligations.final_answer` and can omit large advisory `done` command
  enums when the native binder reproduces every choice from the displayed
  obligations. The runtime returns the full packet to validators and callers.
- A new request recomputes its view from native state, including after an edit,
  task change or iteration resume. A compacted view is never saved back into the
  transcript, so repeated compression cannot turn a stale success into proof or
  permanently erase an unfinished obligation. Full retained history can still
  grow on disk; this is a request-context policy, not a storage quota.

Provider tool continuation:

- Native and Web streaming share `src/streaming/tool_calls.rs`. Tool indices keep
  parallel fragments separate; a late Google thought signature stays attached to
  its original ID, name, and arguments. Repeating the same complete signature is
  allowed; conflicting or malformed signatures fail without printing their value.
- `src/streaming/provider_metadata.rs` owns this opaque metadata. Normal and
  governor-blocked assistant exchanges serialize it unchanged. Session save/load
  and resume repair preserve it on retained complete exchanges; assistant text
  compaction skips signed turns. Request-only history projection retains signed
  exchanges in full, including their correlated results.
- Gemini tool requests use `tool_choice: "auto"` so the model can emit the
  required plan/think/evidence text alongside a call. Other compatible providers
  retain `required`; no governor gate is waived.
- Native automatic tool rewrites skip signed calls. The ordinary plan, think,
  evidence, execution, and completion gates still apply. Unsigned legacy history
  does not acquire a fabricated signature; old sessions are not retroactively
  certified for Gemini. For Google endpoints, `src/tui/agent/provider_turn.rs`
  disables no-tool synthetic actions, while ordinary verified text completion
  remains available. Only after those completion gates decline to finalize does
  it append runtime-origin feedback requesting a native call; no tool runs and
  no proof is granted. The normal iteration cap
  still applies. Other providers retain their existing rescue behavior.
- Outgoing native and Web requests include Google metadata only for an HTTPS URL
  whose exact host is `generativelanguage.googleapis.com`. Switching providers
  strips it from the request copy, while the saved transcript remains intact.
  Custom proxy hosts do not receive it. Debug output redacts signature values;
  session files necessarily retain them for continuation and remain local data.

Native task provenance:

- `src/task_origin.rs` selects the latest nonempty human request as the current
  task contract. CLI resume, implied tool receipts, and
  goal-check feedback carry `origin: "runtime"` and do not replace that request.
- A new explicit human message starts a new task scope. Untagged legacy user
  messages and unknown origin values retain their human meaning. Text prefixes
  do not infer provenance, so historical untagged runtime messages cannot be
  retroactively distinguished from genuine human requests.
- The optional field stays inside the existing session message array; the
  session version is unchanged. Provider serialization strips local provenance
  before sending Chat Completions messages. Provider roles are unchanged.
- Root task inference, final-answer/exact-content requirements, and benchmark
  command classification share the same selector. This preserves the existing
  gates; it does not add enforcement to completion paths that lack those gates.

Unresolved edit attempts:

- `src/tui/agent/edit_failure.rs` reconstructs failed `patch_file`, `write_file`,
  and `apply_diff` attempts from correlated tool calls/results in the current
  human task. It stores no separate persistent counter.
- Diagnostic reads neither add to nor clear edit failures. A successful edit
  clears them even if its subsequent automatic test fails. A successful shell
  command classified as an action also clears the retry state, permitting a
  different repair strategy; this classification is not proof of a correct edit.
  Diagnostic and configured verification commands do not clear it. Verification recovery
  is owned separately by `RecoveryGovernor`. Rejected or blocked edits are not
  counted as attempted failures.
- Two unresolved edit failures require reflection and a bounded strategy hint.
  Identical decoded arguments are identified explicitly. The hint requests a
  minimal anchor from current contents and preservation of surrounding fields;
  it does not rewrite files or certify success. On resume, unresolved edit attempts
  restore Diagnose when the target has not been read since the failure, or Fix
  after that successful read, preserving benchmark repair ownership. A later
  failure's existing recovery stage takes precedence over the older diagnosis.
  `recovery_edit_diagnosis.rs` reconciles this seed with all correlated native
  failures during `restore_focus`. Its derived ledger keeps the latest failed
  call ID and read status per edit target, unresolved failed reads, and exact
  command ownership. Every outstanding edit target must be read, later read
  failures require their own successful retry, and the active failed check must
  be diagnosed. Only then can the final restored phase become Fix. Refusals,
  unrelated/wrong-header reads and unknown failures cannot supply this evidence.
  No new persistent fields, accepted edits or verification receipts are created.
- The failed edit's target receives one successful diagnostic reread before the
  progress gate asks for a repair, including JSON/config/docs outside `src/`.
  Unrelated commands and refused reads do not consume that allowance. The read
  state is reconstructed from native exchanges; it neither clears the edit
  failure nor creates proof. Truncated legacy tool arguments retain the existing
  Rust-source-read fallback, also bounded by one successful read.
- The latest successful reset exchange is protected during context pruning so
  retained older failures cannot reappear as unresolved after resume. The legacy
  telemetry name `file_tool_consec_failures` now reflects unresolved edit attempts.

Localized verification failures:

- `src/tui/agent/recovery_focus.rs` owns the target and cause of a localized
  verification failure. A successful edit and its first runtime automatic-test
  failure status must be correlated before an automatic-test focus is created.
  `baseline_failure.rs` also retains an explicit failed check before any edit:
  a correlated, actually executed verification must fail at the workspace root,
  and its Rust compiler/panic or innermost Python traceback location must name
  one existing file inside the canonical workspace. Ambiguous locations, outside
  symlinks, unsupported shell syntax and directory-changing commands retain
  generic recovery. Diagnostic text is evidence to inspect, not an instruction
  or permission to run a command.
- Unrelated successful diagnostics do not satisfy inspection of the failed
  target. A read of the target permits repair while retaining the failed check.
  A failed target read must permit broader diagnosis without declaring the
  original cause fixed. Initially unlocalizable failures retain generic recovery.
  When the original pending check fails again, its current diagnostic replaces
  the old cause. Without a confirmed current location, the previous path becomes
  `last_confirmed` context and exact-path inspection is no longer required.
- `recovery_obligations.rs` retains one failure per exact command. `pending` is
  the most recently failed check; `deferred` retains older unresolved checks in
  failure order. A new explicit or automatic check failure selects its own
  diagnostic location, including a supplied test different from the edited file.
  A new failure without a confirmed location suppresses the older exact-path read
  rather than borrowing that path. A read of an older failure cannot diagnose the
  new one. Both roles receive the same current read target and the list of other
  unresolved checks through `task_obligations`.
- Successful edits do not certify repair. The original automatic test or the
  exact failed explicit command must pass when launched from the workspace root before this pending
  failure is cleared. A different configured check or another working directory
  cannot discharge the original obligation.
  Unrelated verification cannot authorize automatic closeout or explicit done.
  A baseline failure records the command that actually failed, even when the
  automatic-test configuration differs (for example, by `2>&1`). A read made
  before that failure does not count as a fresh diagnosis.
  A passing result clears only its own command. When the active check passes,
  the most recent remaining failure becomes active with its existing diagnosis;
  an older unread failure restores Diagnose in the live governor. An unrelated
  repair marks previously observed deferred failures as needing verification,
  without erasing unread diagnoses. Completion remains blocked while any check
  is unresolved.
  In Verify, the governor can admit a declared integration target after a
  repair to a failed `cargo test` suite. It retains Cargo's rerun selector
  in the failure diagnostic. For an older snapshot that lacks the selector,
  it needs a recorded root Cargo manifest with default integration targets
  and a complete, correlated read of `tests/<name>.rs` or
  `tests/<name>/main.rs` that declares the reported failing test functions.
  Both roles see the exact pending command in their shared obligations. The
  Observer checks high-confidence exec advice against the recovery gate before
  forwarding it. The Coder runs the command from the workspace root using
  normal exec directory resolution. A passing target earns its own receipt and the
  full suite still requires a successful rerun. If the suite itself is a
  pending declared command, the governor directs the Coder to that rerun first.
  A failed read of a still-absent declared artifact carries
  `recovery_focus.absent_declared_artifact` so resuming the task preserves the
  Coder's ability to create it. A marked read also preserves an already
  completed diagnosis across a Coder slice and adds no source or check evidence.
  On resume, `recovery_progress.rs` excludes an older managed failure from the
  active diagnosis only when a later matching native success resolves it. For
  automatic tests, version 2 snapshot transitions bind the removed check instead
  of assuming the current configuration was also used in the past. Refusals do
  not break that correlation. A new unrelated read or check failure still takes
  precedence over older completed diagnosis.
  Context pruning retains the successful exchange and its preceding ownership
  snapshot when a native result clears a check, in addition to the latest full
  snapshot. This prevents an older failure surviving after its resolution was
  dropped. The window remains a soft cap when these complete exchanges need
  retention; this protects restoration, not additional execution authority.
- Local tool-result metadata preserves validated failure context across a
  save/resume and context pruning, including after the file has changed. This
  raw metadata stays out of provider requests and does not grant execution proof;
  bounded diagnostic hints are intentionally visible to the model.
  New human task boundaries discard the previous task's recovery focus.
- Tool messages carry `recovery_focus: {version: 2, state: {pending: ..., deferred: [...]}}`.
  A successful read that exactly matches the accepted Observer action can also
  carry `recovery_focus.accepted_observer_read: true`. Source diagnosis can use
  this receipt to return once after a read of new lines in the same file. A
  possible write ends that diagnostic cycle. The receipt grants no edit or
  verification authority.
  `recovery_snapshot.rs` validates and restores this state, accepting version 1
  single-failure snapshots as well. Empty `deferred` is omitted. Duplicate check
  identities and a deferred list without an active failure are invalid.
  Pending data contains `path`, `diagnostic`, `check`, `observation`
  (`awaiting_read`, `observed`, `repair_attempted`, `unavailable`, or `unlocalized`),
  and `location` (`current`, `last_confirmed`, or `unknown`; absent defaults to
  `current`). `unknown` has an empty path and cannot require or claim a file read.
  Reads of a last-confirmed path cannot turn it into current location evidence.
  `pending: null` records a clear, not successful execution evidence. This optional field
  does not change the session container version.
  Version 1 snapshots without `location` can refresh a stale cause from their
  correlated failed automatic-test result when the stored and configured check
  match; missing or mismatched check identity is not guessed.
- `baseline_failure.rs` shares conservative Rust/Python location extraction
  between explicit checks and automatic tests. Multiple or unsafe reported
  locations cannot fall back to the edited or previously failing file. Without
  those native locations, `recovery_location.rs` permits a diagnostic explicitly
  naming the edited or same-check previous path, or a pathless JSON parse position
  matching a bounded parse of the current edited JSON inside the workspace.
  The last edited file alone is not evidence of the failure's cause.

Autosave ordering:

- The active agent task owns transcript saves until it has joined. The CLI may
  save its initial state before spawning and the returned end state after joining.
- Cancellation waits for the aborted task to join and retains its latest autosave.
  A failed or canceled task must not be overwritten by the CLI's pre-round copy.
- JSON/graph exports after failure or cancellation use that last saved session
  and are labeled as an incomplete run. Without a readable session, these exports
  are explicitly skipped instead of publishing a stale pre-round transcript.
- Save comparison and session/progress writes share one lock. Change detection
  compares message content, root, checkpoint, cwd, observation cache, and progress
  context. Resume repair can shorten a retained transcript, so message count is
  not a revision.
- Each file is replaced atomically, but session and repo-progress files are not a
  single crash-atomic transaction. Current transcript/tool evidence remains primary.

Request context compression uses the provider projection described above. The
tests in `src/tui/agent/message_window.rs` cover the earlier in-place compaction
policy for legacy sessions.

### 3b. Project-local repo progress snapshot

Code:

- `src/progress_state.rs`

File:

- `.spiral-coder/progress.json`

Owns:

- repo-level current objective for the active task lane
- completed artifact paths that were actually created or patched
- verified commands that already succeeded for this repo
- lightweight repo-progress bridge memory that can be reused across future runs

Examples:

- `task_summary: "Fix the failing test with the smallest code change"`
- `current_objective: "fix src/lib.rs"`
- `completed_artifacts: ["src/lib.rs"]`
- `verified_commands: ["cargo test 2>&1"]`

Important rule:

- this layer is repo-local operational memory, not a replacement for the live transcript
- it should help the runtime resume work without restarting discovery
- if current tool output contradicts it, current evidence wins immediately

### 4. Project-local reflection ledger

Code:

- `src/reflection_ledger.rs`

File:

- `.spiral-coder/reflection_ledger.json`

Owns:

- recurring wrong assumptions that have already been refuted
- previously effective next minimal actions
- lightweight cross-session reflection counts

Examples:

- `"broad search was unnecessary" => "read src/tui/prefs.rs"`
- `"cargo test was necessary first" => "run targeted tests"`

This layer is intentionally bias-only memory:

- it should guide the next probe
- it should not be treated as proof
- it must yield to current tool output when contradicted

### 4b. Observer critique memory

Code:

- `src/observer/memory.rs`
- `src/observer/engine.rs`

Owns:

- per-thread Observer proposal recurrence counts
- proposal status escalation (`new`, `[UNRESOLVED]`, `[ESCALATED]`)
- analyzer-stage bias risks for findings that appear again

Examples:

- `CritiqueMemory`
- `proposal_counts`
- `Recurring unresolved Observer proposal`

This memory is intentionally narrow. It can make repeated critique louder and
convert recurrence into a risk, but current transcript/tool evidence remains the
source of truth.

### 5. In-memory orchestration state

Code:

- `src/tui/app.rs`
- `src/tui/agent/task_harness.rs`
- `src/tui/agent/meta_harness.rs`
- `src/tui/agent/evaluator_loop.rs`

Owns:

- live UI state
- transient task handles
- pending one-shot actions between panes

Examples:

- `pending_auto_fix`
- `pending_observer_hint`
- `last_observer_suggestion`
- `coder_realize_state`
- running task handles
- `TaskHarness`
- `TaskLane` (`benchmark_plan` is used for approved Observer benchmark handoffs)
- `ArtifactMode`
- `MetaHarness`
- `FailurePattern`
- `PolicyDelta`
- `EvaluatorLoop`
- `EvaluatorFinding`
- `PolicyPatch`

`ObserverAssistRequest` owns one optional action-contract repair. A malformed
JSON envelope or unusable primary tool action queues one explicit model request;
valid low-confidence and valid no-tool suggestions do not request repair. Both
answers remain visible, and only the usual action/argument and confidence checks
can queue advisory text. The request expires on cancellation,
replacement Observer work, or changed Coder transcript/intent/root/routing. New Coder
work cancels in-flight assistance; completed advice is consumed only for a
continuation of the same intent. Native stream EOF/read errors retain this request
for the bounded reconnect below; other errors stop automatic assistance for the
same context. No retry budget, active prompt, credential hash or source stamp is
persisted.

TUI replay keeps its first-response checks unchanged and additionally exports
`observer_repair_prompt.txt` and `observer_repair_prompt_path` when repair is
pending. Replay makes no API request and does not execute the proposed action.
A separately scored repair evaluation can consume this exact runtime prompt.
Failed parse/hint/contract checks also carry the actual parser or primary-action
validation issue in their detail, ahead of long output digests. This changes
diagnostics only; check success and expected values remain unchanged.

This layer should stay transient. If a field must survive restart/resume, it
likely belongs in prefs or session persistence instead.

An existing-file `write_file` can reuse a full native `read_file` retained in the
current task after continuation. `src/tui/agent/read_context.rs` compares that
exact snapshot with a fresh filesystem read before restoring the in-memory
cache entry. Changed, truncated, pruned, uncorrelated or previous-task contents
do not qualify; the Coder must read again. No new tool receipt, persistent state,
diagnosis credit or verification credit is created by this comparison.

### 5a. Observer/Coder diagnostic contract

Code:

- `src/observer/coder_diagnostic.rs`
- `src/observer/engine.rs`

Owns:

- per-run Observer diagnosis that is safe to display in TUI/GUI
- the Coder-facing mutation anchor chosen from observed edits
- required docs/replay/runtime-eval follow-up paths
- suggested verification command and final-handoff literals
- one concrete next Coder action (`read_file` or `exec`) derived from evidence
- full-proposal diagnostic input before the UI trims displayed proposal cards

Examples:

- `CoderDiagnostic`
- `MutationAnchor`
- `RequiredFollowup`
- `CoderAction`

This is a transient typed contract, not persistent memory. If a diagnostic needs
to affect later runs, promote the underlying rule through the harness evolution
queue or store resumable facts in `AgentSession`.

The detector distinguishes executed commands from successful command receipts,
successful file edits from unconfirmed display markers, and failed/passed
automatic tests from the edit outcome. These events are reconstructed per run;
no persistent session fields are added. Native follow-up evidence requires a
correlated positive result. A legacy transcript without a successful
edit receipt yields `unconfirmed_edit` with a diagnostic read, not a mutation
anchor. A passing anonymous automatic test cannot establish an exact command.

TUI next-action suggestions accept `search`, `read`, `edit`, `verify`, `done`,
`clarify`, and `abandon_path` kinds. Before automatic forwarding, the primary
kind/tool pair and argument shape must match the actual Coder tool definitions.
Invalid suggestions remain visible but queue no hint or response contract.
Both forwarded messages derive their action from that validated primary;
free-form `quickest_check` remains display text and cannot substitute a different
instruction in either forwarded message. A suggestion is advisory, not an executed
action or verification result.

`summary`, `primary_blocker`, `quickest_check`, `why_this_first`, and `fallback`
are optional display text. A non-string value is ignored instead
of discarding the independently typed primary action; it is never converted into
tool arguments. JSON syntax, suggestion kinds, argument types, confidence and
response-contract rules retain their existing validation. The prompt requests a
string explicitly. This presentation fallback grants no execution or proof.

### 5b. Observer benchmark plan contract

Code:

- `src/observer/benchmark_plan.rs`
- `src/observer/engine.rs`

Owns:

- the next smallest deterministic regression suggested by Observer output
- benchmark lane selection (`runtime_eval`, `tui_replay`, `observer_unit`, etc.)
- case id hints, target files, required checks, and success criteria
- trigger evidence such as recurring findings or missing follow-up diagnostics

Examples:

- `BenchmarkPlan`
- `case_id_hint`
- `required_checks`
- `success_criteria`

This is a planning contract, not an executable command queue by itself. When a
human approves the TUI/GUI handoff, the Coder receives
`<observer_benchmark_plan>` and `TaskHarness` classifies it as the
`benchmark_plan` lane, which focuses runtime-eval and TUI-replay plans onto the
matching `.spiral-coder/*.json` spec before mutation.

### 5c. Project-local harness evolution queue

Code:

- `src/tui/agent/harness_evolution.rs`

File:

- `.spiral-coder/policy_patch_queue.json`

Owns:

- trace-derived runtime policy overlay proposals that are not yet promoted into the source contract
- per-policy seen/applied counts and promotion readiness
- cross-session memory of which deterministic harness patches are repeatedly paying off

Examples:

- `fix_existing_files::force_mutation_after_observation_loop`
- `init_repo::advance_repo_scaffold_artifact`

Important rule:

- this layer may bias the live runtime with overlay prompts
- it must not directly rewrite `shared/governor_contract.json` during a normal run
- promotion into a source contract should stay gated by replay/eval health

The live exact-repeat check compares the last successful observation using the tool, full path or search pattern, and effective arguments. Different line ranges remain available to the Coder. The queue keeps a compact diagnostic signature for display and promotion history.

### 5d. Project-local promoted governor overlay

Code:

- `src/tui/agent/harness_evolution.rs`

File:

- `.spiral-coder/governor_contract.overlay.json`

Owns:

- harness policies that already passed replay/eval gating
- stable per-lane defaults that should load before the next live run starts drifting
- green eval case IDs that justify each promoted overlay rule

Important rule:

- this layer is stronger than the raw patch queue, but still weaker than current contradictory tool output
- it is the bridge between runtime-learned policy and eventual source-contract promotion

### 5e. Project-local contract promotion candidate

Code:

- `src/harness_promotion.rs`

File:

- `.spiral-coder/governor_contract.promotion.json`

Owns:

- the reviewable candidate artifact that maps promoted overlays onto `shared/governor_contract.json`
- UI/TUI-friendly display cards, decision states, and patch previews
- the last generated promotion snapshot for humans or future GUI/TUI approval flows

Important rule:

- this file is candidate output, not live runtime policy
- it may be regenerated at any time from the promoted overlay plus the current source contract

### 5f. Project-local contract promotion review gate

Code:

- `src/harness_gate.rs`

File:

- `.spiral-coder/governor_contract.promotion_gate.json`

Owns:

- human review decisions for source-contract promotion candidates
- the durable gate between "candidate exists" and "write `shared/governor_contract.json`"
- GUI/TUI audit state such as approved, held, and applied timestamps

Important rule:

- this file may authorize source-contract updates, but it does not replace the candidate artifact itself
- runtime overlays and promotion candidates should remain derivable even if this review gate is reset

### 5g. Runtime eval merge gate

Code:

- `src/eval_merge_gate.rs`

File:

- `.tmp/runtime_eval_*/merge_gate.json`

Owns:

- whether an eval run is merge-ready from the runtime report summary
- per-case rollback status and the checkpoint hash that would make rollback possible
- promoted overlay artifact paths produced by passing eval cases
- a compact machine-readable bridge from "eval passed" to "safe to promote/merge"

Important rules:

- this file is generated evidence, not persistent repo state
- rollback commands are advisory and human-gated; the eval runner must not run destructive restore commands by itself
- copied eval tool roots under `.tmp/` must not create checkpoint commits in the parent repo

### 5h. Project-local merge gate review state

Code:

- `src/merge_gate.rs`
- `src/tui/merge_gate.rs`
- `src/server.rs` + `web/app.js`

File:

- `.spiral-coder/runtime_eval.merge_gate_review.json`

Owns:

- human approve/hold decisions for cases in the latest runtime eval merge gate
- GUI/TUI board state derived from `.tmp/runtime_eval_*/merge_gate.json`
- rollback preview visibility without executing destructive rollback commands

Important rules:

- approvals are scoped to both case id and gate path so stale eval runs do not carry approval forward accidentally
- failed cases can be held, but only passing cases can be approved
- rollback commands stay preview/copy-only in GUI/TUI until a separate destructive rollback flow is explicitly introduced

### 6. Intent state

Code:

- `src/tui/intent.rs`

Owns:

- normalized user intent, not raw conversation text
- scope-preserving updates such as `Replace`, `Refine`, `Continue`,
  `VagueModifier`

Examples:

- `IntentAnchor`
- `IntentUpdateKind`
- normalized `constraints`
- normalized `success_criteria`
- `optimization_hints`

Important rule:

- vague modifiers may refine quality but must not widen `goal` or `target`

Web thread messages may include `origin: "user" | "runtime"`. Runtime-generated
continuations and handoffs use `runtime`, so the current human intent can be
selected without mistaking an injected continuation for a new human request.
Legacy messages without `origin` default to `user` for backward compatibility.
This field records provenance in the Web thread; it does not grant instruction
authority or change the provider message role.

### 7. Replay and eval fixtures

Code:

- `src/runtime_eval.rs`
- `src/tui_replay.rs`

Files:

- `.spiral-coder/runtime_eval.json`
- `.spiral-coder/tui_replay.json`
- `.tmp/runtime_eval_*`
- `.tmp/runtime_eval_*/merge_gate.json`
- `.tmp/tui_replay_*`

Owns:

- repeatable behavior probes
- diagnostics and artifact capture
- per-case copied worktrees for mutation-oriented eval runs
- merge-gate reports that connect pass/fail outcomes to rollback and promotion evidence
- proof checks such as `verified_command_seen` and `auto_test_passed`, which keep eval cases accountable to actual verification evidence
- quality gates for changes to agent behavior

This layer should never become a substitute for runtime state. It is the place
to measure behavior, not to drive live orchestration.

Runtime eval cases may seed `session.json` when a regression only appears after
resume. Keep those seed sessions small, typed, and reviewable.

Runtime eval merge gates are written next to `report.json`. They should be used
as closeout evidence for self-dogfood changes, but they should remain disposable
and reproducible from a fresh eval run.

### Frozen self-dogfood receipts

`scripts/self_dogfood/runner.py` owns preparation of the versioned
`predeclared.json`; `contracts.py` validates and reloads it against the external
operator pin. `assessment.py` owns the independent assessment receipt. These are
evaluation artifacts, not resumable Coder or Observer state.

`baseline_commit` identifies the original Git source, while `baseline_inventory`
binds the prepared tree after any operator `visible_fixtures` overlays.
`visible_fixture_paths` records their target paths in both the declaration and
assessment (empty when absent in older receipts). All these paths, including
test registration, enter `protected_paths`. Their source bytes/modes are bound
by the frozen spec and inputs inventory. See the [self-dogfood contract](self-dogfood.md).

`build_cache.py` owns `package-cache-reset.json` and its bounded log for each
verifier copy and the live episode. Check rows and `episode/started.json` bind
the reset receipt with `package_cache_reset_sha256`. The receipt records the
explicit package-clean command, workspace, shared cache, process result and log
digest. A failed reset prevents execution. These operational provenance receipts
do not grant model completion or repair evidence; older frozen drivers and their
receipts are preserved without retroactively adding the reset.

## Rules for adding new state

Before adding a field, answer these questions:

1. Is it user preference, resumable operational memory, or live transient state?
2. Does it need auditability or cross-session persistence?
3. Is it derived from observed tool results, or is it inferred policy?
4. Which existing struct should own it?

If the answer is not clear, document it here first.

## Immediate follow-ups

- Move more evidence-backed memory behind `ObservationCache` rather than ad hoc
  in `App`.
- Keep the reflection ledger project-local and bias-oriented; do not let it
  silently override current evidence.
- Keep `IntentAnchor` memory-first for now; only persist it after replay/eval
  proves the shape is stable.
- Keep replay/eval specs versioned and human-editable.

## Web server capabilities

`GET /api/status` owns explicit `features.harness_promotions`,
`features.merge_gate`, `features.project_scan`, and `features.meta_diagnose_artifacts` booleans. The Rust server
provides these capabilities; the Lite server reports them as unavailable.
The Web UI waits for status before polling optional endpoints and shows an
explanation for unavailable review panels rather than an HTTP error.

## Coupled run storage

`src/work_budget.rs` owns durable `AssistReceipt` values. Legacy `call_ids`,
`executed` and `succeeded` describe all actions in the ensuing Coder continuation;
they do not establish that an Observer suggestion ran. TUI projection in
`src/tui/events/assist_receipt.rs` adds nullable `suggestion_execution`, containing
the primary suggested `tool`, exact JSON `arguments`, every `matching_call_ids`
entry, and nullable `executed` / `succeeded`. Old receipts deserialize the absent
field as null. Advice without a tool also has no execution projection.

When native routing selects a different executable action, the delivered
envelope carries the authored action in `runtime_replaced_proposal`. Only the
runtime sets this field. The assist receipt matches `suggestion_execution` to
the authored action and `runtime_selected_execution` to the delivered action.
The Coder's decision refers to the delivered advice. Older receipts have no
runtime selection recorded. A substituted unittest comparison uses its
registered command and working directory, including with providers that need
explicit exec arguments.

Matching requires identical tool and complete JSON argument values; object key
order is irrelevant. Equivalent path spellings, argument subsets and implicit
defaults are deliberately not inferred. The advisory `decision` remains separate:
an `accept` can lack a matching execution, while an `override` can later execute
the same exact action. No matching call means `executed: false, succeeded: null`.
Only confirmed blocked/rejected matches mean both false. A native `Awaiting
approval` result retains `executed: false, succeeded: null`; mixing that pending
approval with a rejection also leaves success unknown. Matching calls with no
result retain both null when no execution is confirmed. Any confirmed executed
match makes `executed` true;
`succeeded` then aggregates only those executed matches: unknown native outcome
means null, all successes mean true, and any known failure means false. Thus
blocked-then-success is successful execution, while failed-then-success retains
false. All matching IDs remain available in either case.

The continuation boundary retains the existing pre-handoff call-ID exclusion.
A provider reusing a historical ID can therefore cause a conservative false
negative; it cannot establish absent execution. These receipts describe recorded
matching actions, not causal Observer benefit, current final proof or task
completion. They never bypass existing approval, verification or completion gates.

`src/tui/events/coupled_run/roles.rs` owns ephemeral role resolution and redacted
role receipts. Default Observer configuration clones the actual Coder config;
explicit Observer provider/model settings resolve their own credential source.
This does not add persisted TUI preferences or change historical same-model
benchmark selection. `report.json` and `agent_config` trace records add `roles`
with `coder` and nullable `observer` objects: `provider`, `transport`, `model`,
`endpoint_origin`, `temperature`, `max_tokens`, `timeout_seconds`. The endpoint
origin excludes user information, path, query and fragment. Credential values
and credential variable names are not part of those role receipts.
Observer sampling uses the shared next-action configuration helper: temperature
0.2 and `min(configured max_tokens, 1200)` by default. Optional
`--observer-max-tokens` (1..65536, with explicit Observer provider/model) replaces
that default independently of the Coder's cap, for initial assistance and repair.
`ResolvedRoles.observer_max_tokens` and `App.observer_assist_max_tokens` carry this
ephemeral override; the actual effective value is retained in role receipts.
It does not add persisted TUI preferences or change the shared request cap.
`same_model_both_roles` compares actual transport, model and full endpoint;
disabled Observer is false. Report `role_requests` separately counts actual
Coder and Observer wire attempts; configuration alone is not participation.

Optional `coder_chunk_requests` is recorded in the report and trace config. Its
in-memory App field limits each Coder chunk, while an ephemeral per-handle
`WorkBudget` request ceiling also counts compatibility retries. The ceiling is
not serialized and cannot replace the durable `request_limit`. The shared
remaining budget continues to drive completion gates; reaching a chunk ceiling
leaves the task incomplete and permits Observer handoff. Subsequent continuation
after an actual Observer request retains the original cap and spent ledger.
`events/coder_slice.rs` owns the repeated allowance calculation (default ceiling
eight when Observer is enabled). `WorkBudget.return_on_verification_failure`
is another transient handle property, never serialized or restored as authority.
`agent/observer_handoff.rs` projects the latest correlated failure only after the
local tool counter advances in the current slice. Its telemetry records call ID,
tool, explicit command when present, and whether the failure was an automatic
test. `agent_outcome.yield_reason=verification_failure` denotes an incomplete
handoff, not a completion, new budget or satisfied proof obligation.

`tui/coder_yield.rs::CoderYieldReason` is the typed in-memory outcome stored in
`App.coder_yield_reason`. The interactive selector consumes it independently of
display keywords and the auto-observe preference; the next send, error or root
change clears it. The Observer evidence packet includes the optional reason.
`agent/observer_handoff.rs::pending_exec_reflection` restores the immediate failed
verification exec's reflection obligation and exact `ActionIdentity` (including
cwd) from native history on continuation. It creates no durable duplicate state
or new reflection obligation for a successful edit's failed automatic test.
Restoration skips native governor/user refusals because they execute no action;
the fresh-failure yield detector does not skip those results. Thus a blocked
retry preserves reflection on another continuation without repeatedly yielding
the old failure.

`tui/suggestion/framing.rs` owns the optional `opening_brace`,
`opening_brace_and_quote`, `repeated_identical_summary`, or
`repeated_identical_primary_blocker` recovery classification. Each repeated-field
classification requires exactly one redundant top-level display string with a
byte-identical JSON literal. Both occurrences remain in the raw answer. `observer_action::Response`
exposes it as `format_recovery` for the shared Web evaluator; TUI records a
diagnostic even if the action is subsequently rejected. Accepted envelopes keep
the unmodified original in `Message.raw_content`; rejected ones retain their
original display text. The
classification describes the presentation repair. For a single read proposal,
`repeated_read_closers` records removal of one extra trailing `]}` pair after a
strictly parsed object ending in the same pair. It preserves the explicit boolean
`response_contract.required` and the original read arguments. No other recovery
is applied to that response. Separately, `read_bounds_aliases` renames the
complete `line_start` and `line_end` pair to `start_line` and `end_line` only on
one read with an explicit boolean contract and a nonempty path. It requires
valid inclusive bounds and no other argument keys. Mixed, incomplete and
unknown keys fail validation before selection. The original reply remains
available. Neither recovery grants permission or supplies native proof.
`TuiReplayCheck` also supports `suggestion_not_parsed` and `hint_not_queued`
assertions so malformed-response fixtures verify refusal, rather than merely
matching text. Existing positive checks retain their meaning.
`coder_work_returned` and `coder_work_not_returned` assert the headless coupled
driver's next work return. The optional case field `chain_round_start` marks
where the current chain round begins in `session_messages`. Both are replay
inputs only; no runtime state stores them.

`src/runtime_storage.rs` owns an ephemeral, task-local mapping from a canonical
workspace to a fresh external `coupled-run --out-dir`. The existing owners and
JSON schemas for sessions, budgets, progress, reflection and policy proposals
are unchanged. In a coupled run their generated files live in `<out-dir>/state/`:
`tui-session.json`, `tui-work.json`, `progress.json`, `reflection_ledger.json`,
and `policy_patch_queue.json`. The final `session.json`, report and trace remain
at the output root. Interrupted/error runs retain autosaves and spent requests.
An explicit `--seed-session` still starts a new bounded episode from that native
history; it does not silently refund or reuse another run's durable budget.

Request tasks explicitly inherit the mapping before spawning. It is never a
process-wide environment variable; concurrent runs keep their owners separate.
Outside that scope, ordinary TUI storage retains its project-local paths. Project
instructions, replay fixtures and promoted policy overlays remain workspace
inputs. Isolated runs start their generated reflection/progress/proposal stores
fresh rather than reading an unrelated workspace's generated state.

The output must be fresh and outside the canonical workspace, including symlink
ancestors. Existing receipts cannot be replaced. Child commands receive
`PYTHONPYCACHEPREFIX=<out-dir>/cache/python` without changing the authored command
string or Python user-site settings. They also receive
`SPIRAL_CODER_REPLAY_OUTPUT_ROOT=<out-dir>/replays`. A child `tui-replay`
without an explicit destination reserves a separate directory there for each
invocation. The report lists this root in `runtime_storage.child_tui_replays`.
An explicit `--out-dir` takes precedence. A standalone replay uses its ordinary
workspace default. Inherited roots must be absolute and resolve outside the
replay workspace. Other caches and arbitrary command writes
are not redirected or authorized by this mapping. Strict inventory still counts
every actual workspace change, including untracked and ignored files.

In coupled scope, runtime child commands also remove known provider credential
environment variables and the explicitly selected Observer credential variable.
This covers automatic tests and model-authored commands without changing their
authored strings. Provider calls retain their resolved in-process credentials.
It is environment hygiene, not an operating-system sandbox: commands can still
read files accessible to the invoking account.

## Coupled task contracts

See [One task through Coder and Observer](coupled-work-loop.md) for ownership, provenance, generations, request caps, approval feedback, and preservation rules. Browser-native work and the server wire ledger are separate: browser counts logical calls; the server also counts compatibility retries. Neither may represent an unknown usage value as zero.

Browser work's optional `persistenceRevision` starts at zero for older records
and advances on every durable write. The native-message `revision` retains its
existing advice-validation meaning. Browser caches compare the durable snapshot
on every read and before writes; replacement, removal or unavailable storage
invalidates old handles. In-flight server work is not undone by invalidation.
The HF provider uses the same `WorkBudget` scope before spawning inference, so
Observer assistance and repair consume their task's shared cap without HTTP.
Anthropic non-streaming calls also reserve through this scope before network
I/O; HTTP status, available usage, and elapsed time stay in the same ledger.
The Coder pane's completed plain-text conversation remains available to ordinary
chat independently of browser-native work. Renewing a human task resets native
evidence, not the conversation history passed to non-tool chat endpoints.

TUI rollback checkpoints belong to the current human task. New human steering
drops the previous checkpoint and requests a fresh one; runtime continuation
retains it. Both new-task startup and workspace changes clear stale UI rollback
handles before further asynchronous execution.

Optional `accepted_plan` metadata on an admitted native assistant message is
owned by `tui/agent/plan_resume.rs`. It contains the runtime-validated goal,
steps, acceptance criteria, risks and assumptions, including a plan restored by
compatibility rescue. It survives `AgentSession` JSON round trips and message
pruning, is revalidated on resume, and never crosses a new human task boundary.
`task_origin::provider_messages` strips it from provider requests. Older sessions
fall back to parsing their assistant plan text; no schema migration is required.

`plan_revision.rs` can attach an optional `accepted_plan.alignment_anchor` holding
a previously admitted complete plan. Pending-step revisions may reuse alignment
only with the exact same goal and ordered acceptance criteria, and the anchor
must still pass shape and original-task alignment validation. New steps retain
all shape, read-only, tool, evidence and completion gates. The self-contained
anchor survives pruning. A rejected drifted revision can quote the admitted goal
and ordered acceptance in its feedback; the attempted tool remains unexecuted,
and a new plan must pass the same validator. This plan-only refusal preserves
the existing recovery phase: it neither creates a failed native check nor
clears one. Other rejection types do not offer
that shortcut. Assistant prose, changed objectives, a malformed anchor
and a new human task cannot authorize this exception. It is not a claim of work
completed. Multiline numbered lists use line-start ordinals, so an in-step
`(exit 1) recorded` is data; the seven-step ceiling is unchanged.

The task contract's plan-drift check scores plan vocabulary against the task
summary, which is truncated to a single line. For a continuation-style root
(resume/bridge prompts detected by `is_continuation_request`), that summary is
meta wording like "continue the previous session", so `TaskContract.alignment_terms`
carries the earlier human request texts from `task_origin::prior_task_texts` as
additional on-topic vocabulary. Ordinary roots and genuine steering requests
populate no terms, keeping the original token-overlap rejection unchanged. The
terms are alignment vocabulary only: they admit no obligations, grant no
execution or completion authority, and never cross the wire schema.

`protocol_framing.rs` can read a leading `plan>` or standalone `>` with a full
closing `</plan>` and exactly one of each authored plan field. It rejects
quotations, duplicate/missing fields, nested tags and ambiguous closing tags.
This only recovers an opening delimiter: retained text and native calls stay
unchanged, and normal plan validation still runs. It grants no transport credit.

`report_counts.rs` owns optional `test_counts` on native `exec` result messages.
It recognizes one complete unittest/libtest summary from bounded captured output
before display truncation. Multiple suites, unsupported fields, oversized or
incomplete output retain unknown counts. Unittest `failure_events` can exceed
`tests_run` because of subtests; passed test methods are not inferred. Local
metadata survives JSON round trips and content compaction and is stripped from
provider messages. `final_answer.check_facts` projects it to both roles with the
same before/after call IDs, exact commands and statuses as the outcome rows.
Counts are optional reporting facts, never verification authority. Missing
metadata in older sessions means unknown, not zero.

The authored-report gate checks bounded English before/baseline and after/final
integer-count assertions (digits or zero through twenty) against these selected
receipts. Native field/value notation such as `tests_run 10`, `errors=0` and
`failure_events: 14` keeps its identifier and punctuation boundaries; values are
never attached to the next comma-separated field. Exact backticked commands
disambiguate multiple checks within their phase-prefixed clause. A new phase
prefix after a count starts a new clause: `Before: 14 failures, After: 0 failures`
checks each count against its own phase. Adjacent prefixes joined by `and`, `&` or `/`
share the claim: `Before and after: 0 failures` requires both phases to
support zero. Quoted Unicode command names retain their original byte offsets.
Unknown,
contradictory or ambiguous counts require correction or omission, without
invalidating passed checks. This is not a general natural-language fact checker:
unlabelled claims and arbitrary descriptions of behavior still need review.
Shared guidance requires input conditions on example outputs and separates
observed checks from claims about behavior for all inputs.

`task_scope::ArtifactScope` and `agent/task_obligations::TaskObligations` are
derived views, not persistent authorities. They are recomputed from the current
human task and correlated native exchanges. TUI and the Rust browser endpoint
share this projection; display-packet fields cannot replace native requirements.
`pending_recovery` carries the current localized verification failure and any
unresolved edit's diagnostic/repair requirement. It derives from the existing
correlated recovery snapshots and edit history, and is shared by both roles.
Reading the target advances diagnosis but does not remove the repair obligation.
For a nonunique edit anchor, the native failure and subsequent target read
derive guidance for one uniquely anchored edit from current content. This
guidance survives session restoration through the same correlated history.
On continuation, completed localized diagnosis may advance a generic restored
`Diagnose` phase only when the latest actual failure belongs to that same check
or target and is followed by the corresponding read/repair. A different newer
failure keeps diagnosis pending. A later correlated native read of the same
normalized path resolves an earlier read error for this phase calculation,
including a corrected line range. The original failed check still requires its
own current verification. Old exec failure counters cannot erase a completed
diagnosis.

`agent/current_evidence.rs` derives `ActionEvidence.result_step` and `freshness`
from correlated tool results within the current human task. Labels distinguish
current results, superseded attempts, results before a mutation, unexecuted
refusals, and pending calls. Reads are conservatively historical after any later
executed process (including a check that might write a receipt). Required exact
checks keep their existing independent proof/invalidation rules. The full audit
packet retains historical results; the Observer prompt drops those results and
duplicated UI digests, and labels the selected failure as historical context.
No additional persistent state or proof authority is introduced.

`agent/acceptance_report.rs` projects plan criterion references and currently
citable commands into `TaskObligations`. Native `done` retains the model's
completed/remaining decisions. An invalid mapping requests an authored retry
under the same request cap; it does not infer replacement criteria or assign
an unrelated observation to them. Shell command references preserve case,
redirects and full length. A known command is provenance, not a semantic proof
that an arbitrary criterion is satisfied; the independent task/verification
gates remain mandatory. Legacy automatic summaries are separate from authored
`done` and cannot satisfy an explicit authored-report requirement.

`TaskObligations.citable_checks` contains the current task's declared check IDs
whose latest native execution is a current success at `tool_root`. The runtime
keeps the execution directory in the receipt header when shortening its
display, including in the Web tool window. Direct and approved Web executions
record the resolved directory returned by the command runner. The runner
validates the supplied path before resolving it and preserves spaces in
directory names. Web working-directory markers preserve the command's exit
status. When either receipt lacks a directory, a later execution of the same
command supersedes the earlier receipt. Check IDs require a new root-scoped
success after a rerun in a different or unknown directory.
An evidence row may use an ID prefixed by `@` to select its command only while
the ID is citable. Report guidance and repair hints use the same live list.
When it is empty, both explicitly state that no ID can be cited. Each
criterion belongs to exactly one of the two acceptance lists. If every
criterion remains, the completed and evidence arrays must both be empty.
Coder, Observer and blocked-report validation resolve the same table while retaining
the authored arguments and criterion mapping. A failed rerun, later mutation
or new human task changes which checks are citable. A literal successful
command beginning with `@` keeps its literal meaning. Requested command names
in the summary still require their full text.

`agent/acceptance_schema.rs` binds the same criterion references, current exact
commands and final-summary guidance to both the Coder function schema and the
Observer's `tool_argument_schemas`, including Google's flat evidence rows.
TUI and the browser endpoint derive these choices from native history, replacing
caller-supplied vocabulary. Choices guide authorship; returned arguments are
never filled, mapped to a different criterion or accepted without validation.

Protocol list fields preserve line boundaries. Bulleted acceptance items and
their continuation lines remain separate criteria, avoiding implicit merging
and truncation before criterion references are assigned.

### Bounded file-read observations

`src/file_tools/read_range.rs` owns optional one-based `start_line`/`end_line`
validation and bounded rendering. Range reads remain correlated native tool
observations; only an untruncated line-1-through-EOF rendering can populate the
full-file overwrite cache, using the canonical full-read response. Web exposes
`complete_read` on `/api/read_file` responses for its matching guard. No new
persistent state is added. See [file-read ranges](file-read-ranges.md).

`TaskObligations.work_progress` is a derived advisory view owned by
`agent/work_progress.rs`, shared by Coder and both Observer consumers. It keeps
the original human task, native edit/command counts, repeated observations and
authored done claims distinct from completion proof. It adds no persistent
store; see [Observer work progress](observer-work-progress.md).

When the original task says `<path> is append-only` for an existing workspace
document, the first budget binding stores its byte length and SHA-256 in
`append_only_documents`. Native edits check the proposed prefix before writing.
Completion and iteration handoff also check the file on disk, including edits
made by commands. The original fingerprint carries across restarts and later
iterations. A run that already started on an older runtime keeps its original
protections. New text after the protected prefix remains editable.

For a task with declared test artifacts, `task_requirements.authored_tests`
links each path to its original requirement IDs and latest recorded native
edit. It retains complete descriptions of test-only requirements first, then
requirements shared with other artifacts, within one 4 KiB description budget.
Both roles can use the shared rules to compare source decisions with public
test assertions after the structural obligations pass. The view adds no
persisted state or coverage receipt.
When a linked requirement explicitly names record or array order, the view
includes its ID in `ordered_record_requirement`. Both roles can use it to
exercise the public output with two distinguishable records.

While a named test is still unwritten, `authored_tests.fixture_input` can
link it to a Python fixture helper explicitly referenced by its test-only
requirement. Both roles receive the native read ID and the line of a single
literal sibling JSON load. A complete read of that JSON adds its own receipt
ID. The fixture contents stay in the original tool result. The hint becomes
available once any required failing baselines have been reproduced. A
successful test edit retires it, and edits to the producer or an executable
workspace action invalidate the recorded observation.

When a declared test file is linked to two or more requirements, the first
completion claim of a task that passes every other gate receives one
`[Authored-test closeout]` review instead of acceptance. It lists each linked
requirement ID with its whole description (up to 1,200 characters) beside the
test functions recognized in the current file (Rust `#[test]`/`#[tokio::test]`,
Python `def test…`, JavaScript `test(`/`it(`). S28's review clipped each
description at 160 characters, which cut the sentence naming the fault families
the tests had to cover. The review asks the Coder to map every case each
requirement names to a test function or `none`, add focused tests for the
`none` cases (first those a requirement explicitly asks tests to cover), rerun
every declared check, and report the final map in
`done.summary` under a `Test coverage:` line, one `- <id>: ...` line per linked
requirement with test functions in backticks. The review requires Coder
allowance for one edit, every declared check and the report; otherwise `done`
proceeds unreviewed. A report-only closeout counts as no further allowance: it
offers only `done` within one wire attempt, so its report is never traded for a
review. It is a governor block without a recovery stage, and its marker in the
current task's tool results is the only state.

The same request can come earlier. Once a linked test file has a successful
native change in the current task, the first successful file change whose
automatic test did not fail (the test write itself, or a later change after a
failing one) carries one `[Test coverage plan]`. It is appended to that change's
tool result after the history digest, so failure parsing never reads it as test
output. The plan lists the linked requirements in full beside the current test
functions, asks for the same case-to-test map and focused tests, and asks for
the final map in `done.summary`. It needs the same allowance as the review and
is skipped once the review has been shown. S30 wrote its test file with 11 Coder
requests left in the iteration, but its first completion claim came with 5 left,
below the review's floor of 8, so its tests were never compared with the fault
families the task names. The plan is advisory: it blocks nothing, and the
completion review still follows when there is room.

A funded plan records its review intent in the native tool result's
`recovery_focus.test_review`. The Coder still receives the plan on the edit.
A required diagnosis, recheck, failing authored test, baseline or report repair
keeps the optional review pending across slices. On the first eligible work
turn, the runtime checks the remaining edit, verification and report budget,
records the triggering tool call in `dispatched_on`, and yields once. Earlier
sessions without this local field keep their original scheduling.

When the plan yields to the Observer with a single authored test file, the
Observer can review the current source alongside all of its linked requirements
and the requested cases. The handoff asks for a fixture, an assertion and its
expected public result. A read can supply a specific fact that changes that
assertion. The focused view needs a recorded edit, a current source snapshot
and room for an edit, the exact checks and a report. Pending diagnosis,
rechecks, baselines and report repairs keep their usual priority. A request
about record order brings a two-record control to both roles. A requested
symbolic link case also compares a regular component with a link to the same
valid contents. The existing Observer response and native verification rules
apply to these suggestions.

If the full review no longer fits but an ordinary Coder reply remains, a
previous coverage plan with explicitly enumerated cases can ask once for just
those case-to-test mappings. The report uses the current verification receipts.
An uncovered mandatory case belongs in an incomplete report and can carry into
the next iteration.

After the review, the first completion claim whose map is absent, lacks a line
for a linked requirement, has a line that names no test and does not say `none`,
or names a function that is not a current test receives one
`[Test coverage map]` return listing those problems and the current test
functions. It is skipped when the Coder has no allowance left to answer,
including a report-only closeout. The map records the Coder's claim and the
names of existing tests. Independent verification measures their sensitivity.
A cited name may be qualified (`tests::name`, `Class.name`, `file.py::name`) and
matches by its last segment. Test functions are listed for Rust, Python and
JavaScript/TypeScript files. A name cited for a linked file of another type is
not checked. The same holds for the tests that a later claim cites for a case
reported missing (see [the coupled work loop](coupled-work-loop.md)).
For a test-only requirement with an explicit list such as “Cover A, B and C”,
both roles also receive the individual case names. The same one-time map
reminder includes a line for each case, keyed by `requirement ID / case`.
One parameterized test may exercise several cases. A successful report that
explicitly labels a requested case `none` returns to the Coder. An incomplete
report can record that case and the next repair in the same iteration.

For one declared test file, `authored_tests.review_source` carries up to
8 KiB of quoted source from a correlated complete native read or successful
full write. A successful native patch or diff can carry a reconstructed revision
when the full prior revision is known and the replay matches both edit
fingerprints. The origin is `reconstructed_edit`. These existing fingerprints
exclude trailing whitespace and serve as review context. An unconfirmed edit, an
incomplete read of that file, or an executed workspace action clears the
view. Recognized verification runs retain the recorded revision. The
projection opens no files and supplies no test coverage or edit authority.
The local Coder and TUI Observer can also refresh this view when history lacks
a complete revision. They read at most 8 KiB from the latest successfully
edited declared test path, resolved inside the workspace. The
`workspace_readback` origin identifies this source, and `call_id` points to
the edit that selected its path. The readback creates no native read or check
receipt. Browser advisory packets continue to derive source from history.
For an edited Rust test linked to an explicit symbolic-link case, the revision
may include `link_fixture.function` and `link_fixture.literal_target`. These
locate a single direct call spelled `symlink`, `symlink_file`, or `symlink_dir`
with a string-literal first argument. Both roles can use that location to
check whether missing data could explain the same result. The test author
can compare a passing original with the same reachable data behind a link.
Multiple direct calls, dynamic targets, and unparseable revisions omit the
hint. Aliases and macro-generated calls can escape this syntactic observation.
Only a test's execution establishes how its target resolves. The observation
follows the current revision and carries no coverage, budget, or edit authority.
A focused Observer clarification that calls for an explicit decision and cites
a linked requirement can attach a bounded `test_review_offer` to the native
runtime continuation, under `recovery_focus`. The offer records the single
test path, its edit receipt and the primary reason. After an explicit Coder
acceptance in that continuation, both roles see `authored_tests.accepted_review`
until another native change to that test path or a new human task. A matching
failed and then successful declared check in the same workspace can supply
`resumed_after` with both receipt IDs. Diagnostic and report-only obligations
retain precedence. The reminder grants no edit permission or proof.
On the native TUI/agent path, identical labeled assertions around a single
landed Rust source patch or diff can add `unchanged_after_patch.caller`.
The bounded workspace readback must match the edit receipt fingerprint. A
unique guarded error arm in the same file can name a direct caller or one
intervening free function that propagates the edited function's result with
`?`. The quoted arm, line numbers and bounded read arguments locate a possible
consumer. They establish neither name resolution nor runtime reachability.
Test design guidance asks both roles to preserve declared path names when
exercising filesystem type validation, so a naming rule cannot mask the fault.
While a declared Rust integration test is unwritten and the baseline is
ready, `authored_tests.observed_cli` can carry the Cargo environment key from
a sibling integration test. The projection uses a complete native read of
up to 16 KiB, records the path, call ID and line of `Command::new(env!(...))`,
and omits the hint when different launch keys are observed. A later attempted
read or successful edit of the same file supersedes the example.

After the baseline, `authored_tests.absent_test` can carry the path and read
call ID of a pending test. It requires a correlated native read error with
the runtime's `absent_declared_artifact` marker. The runtime checks for
`NotFound` using symlink metadata, so a dangling link or a non-directory
parent still requires diagnosis. A later attempted read or successful edit
of that path replaces the observation. An approval barrier or an explicit
edit scope excluding the path suppresses this creation hint for both roles.
During ordinary work, both roles can use it to plan creation before a check
that depends on the file. The Observer receives it in the decision brief.
The Coder's shared task JSON occupies a separate line from follow-up guidance.

An action command clears both observations. Refused tool calls and pending
approvals provide no new observation. These hints grant no approval, edit or
verification credit. Required diagnosis, rechecks and reporting retain priority.

During ordinary work, the native prompt builder can derive
`task_requirements.cargo_test_setup` for a single declared integration test
selected by name in a non-baseline Cargo check. It checks metadata for a
plain `tests/<name>.rs` path under a real tests directory in the runtime workspace.
The advisory evaluator never opens a workspace supplied by an Observer packet.
The hint identifies a missing test before the dependent check. For a requested
guide with observed examples, it also suggests capturing actual command output
from the authored test before the final edit. Once that test has a native edit
and exists as a regular file, `output_probe` can name a single-target offline
Cargo command with `-- --nocapture`. Its `current_success` comes from the same
current command receipts as the acceptance report. A successful process may
have printed no examples. The probe never substitutes for the exact commands.
The hint retires once the relevant
artifacts have native edits. No read, write, verification or approval is granted.

For oversized single Coder reads, `read_window_selected` records the call ID,
start, requested end and selected end before admission. The selected interval
is the one retained in native call arguments. Only a correlated successful
result supplies observation evidence. See [paging rules](file-tools.md).

An Observer reply with a path-only edit for a declared test can be projected
to `clarify` when the Coder has an eligible work turn. The same applies to
a whole-file Rust test proposal whose literal content fails to parse as a
Rust file with at least one item. The response marks `test_recipe_retained`
and the TUI keeps the raw envelope. The delivered advice carries the original
reason and confidence with empty tool arguments, no response contract and
no dispatchable edit. A subsequent Coder edit passes the usual native gates.
Parsing an item establishes neither test registration nor test success.

A native Observer observation is scoped to the first Coder response after
delivery. It binds the accepted tool and exact arguments in memory. A plan
revision can preserve the admitted goal only with matching acceptance
criteria and ordinary plan validation. The accepted plan is retained in the
existing `accepted_plan` history. The raw Coder text and the
`observer_plan_goal_retained` event preserve the disposition separately from
the subsequent native tool result.

An unguided plan revision rejected only as drift resumes the admitted goal and
criteria when its acceptance equals the admitted acceptance: verbatim, or the
same items enumerated on one line in sequence (`1) …` or `1. …`) when every
item matches in order. Its own steps, risks and assumptions are kept, and the
restored plan must pass ordinary plan validation. A changed, reordered or
missing criterion is still rejected. The `plan_goal_retained` event records the
disposition; nothing new is persisted beyond the existing `accepted_plan`.

`agent/observation_stall.rs` derives bounded duplicate-read pressure from the
current task's native exchanges. Its counters are reconstructed across runtime
handoffs and reset at a new human task or an actual command/edit attempt. They
do not grant repair, mutation or verification evidence; see
[observation progress](observation-progress.md).


### Frozen role allocation and transport repair accounting

`WorkState.policy` (`src/work_budget/allocation.rs`) owns
`observer_reserved_requests` and `transport_repair_limit`. Both default to zero
for historical ledgers and are frozen before the first request. The coupled CLI
opts in with `--observer-reserved-requests` and `--transport-repair-requests`.
The latter accepts 0..8; reservation must leave a Coder request.

Every wire attempt retains its monotonic `RequestReceipt.id`, role, duration,
usage and status. Its `charge` defaults to `task`. A completed response rejected
before **any** execution for invalid native argument JSON, invalid Observer
JSON/typed envelope, or a governor-blocked tool call may be reclassified as
`transport`, with a typed `transport_rejection` reason. This consumes the
separate pool; no receipt is
removed. The cursor captured before the request must identify exactly one wire
attempt for that role. EOF without a terminal frame, interrupted streams, compatibility retry sequences,
semantic/action/evidence rejection and actual failed checks remain task
requests. Deterministic opening-brace repair makes no extra request and uses no
transport credit. The hard wire ceiling is `request_limit + transport_repair_limit`;
productive/task charges cannot exceed `request_limit`.

Native streaming sends that fail before HTTP response headers record
`status: send_failed`. reqwest request-stage connection closures, connect errors
and timeouts can use the existing bounded provider retry loop. Each retry obtains
a new ordinary task reservation; failed requests retain their IDs, durations and
charges. This does not grant framing-repair credit or replay a partially received
response. Builder errors and HTTP authentication/quota responses retain their
separate failure policy.

Independently of any shared budget, the Coder loop also grants bounded
iteration relief for governor-blocked turns (`governor_signals.rs`). A
`GOVERNOR BLOCKED` tool message earns back one iteration once any later
non-blocking tool result shows the agent moved past the block, and identical
gate reasons earn only once, capped at `GOVERNOR_BLOCK_ITER_RELIEF` (4). A
block that is still the run's latest tool outcome earns nothing: the model
must act again before relief applies. The allowance recomputes from retained
message history each iteration and counts only blocks inside the current task
window.

Coder may consume at most `request_limit - observer_reserved_requests` task
requests. Slices distribute remaining Coder allowance over still-reserved
Observer opportunities (24/8 gives three Coder requests per Observer initially).
Early verification failure still yields immediately. Successful completion may
stop early; reservation does not promise a minimum number of useless requests.
The derived next-action contract exposes `coder_requests_remaining`, excluding
Observer-only slots. `max_native_tool_calls_per_response=1` limits one response,
not the task allowance. Every contract renders the current allowance explicitly;
historical budget claims must not replace it. This projection spends no requests
and does not change phase/tool, report or approval gates. Coder slices do not force a premature terminal report merely
because their local ceiling is close. Transport credits do not increase task
allowance, clear obligations or bypass a gate.

### Blocked terminal reports and interrupted episodes

`src/tui/agent/blocked_report.rs` owns native incomplete-report validation. A
`done` call with nonempty `remaining_acceptance` and a blocker `summary` may end the slice
(`next_steps` is requested but remains optional for protocol compatibility) even during diagnosis/reflection. It must cover the
accepted plan and cite current native evidence for any claimed completed item.
It cannot clear pending checks, recovery state or task requirements. The correlated
tool result is **`OK: blocked`**, with local `blocked_report` metadata; it is never
`OK: done`. `agent_outcome.completed` stays false and its typed yield reason is
`blocked`. Neither successful-finalizer authority nor qualification is granted.
`acceptance_report::current_commands` excludes every native `done` call, including
historical `OK: done` and `OK: blocked` results after resume. Terminal narration
cannot become evidence for a later completed acceptance item.

On a native report turn, if a declared task has exact checks, all of them
are pending and there is no citable check, the prompt can display the
accepted plan's references under `remaining_acceptance`. The example leaves
`completed_acceptance` and `acceptance_evidence` empty. The Coder still writes
the report. The runtime validates the returned fields as supplied, including
when a pre-edit success is cited by command or by ID.

The coupled driver requests one terminal Observer diagnosis (plus the existing
single schema-repair attempt if needed and budgeted), then stops. No automatic
Coder continuation follows that report. A human may explicitly resume the same
native session with its remaining ledger and obligations. Both the interactive
TUI and coupled driver can start that terminal diagnosis with one remaining task
request; ordinary automatic TUI assistance still needs two for Observer and
Coder. No new request starts with an exhausted allowance. `report.termination`
distinguishes `completed`, `blocked`, `budget_exhausted`, `observer_unavailable`
and `interrupted`; provider errors from either pane reach `report.error` and a
nonzero driver exit. A body interrupted after HTTP 200 is recorded as
`stream_interrupted`, not a completed response. Unused budgets remain unused.

For an unfinished declared task, the headless driver can give Coder one
ordinary work slice per iteration after a completed Observer repair is
rejected, whether its envelope is malformed or parses with an action that fails
the native action contract (for example `suggested_tool: exec` with
`kind: edit`). Only malformed envelopes are charged as transport; no rejected
action is adopted. The current request and wire receipt must match, Coder must have a
work allowance, and native work must be outstanding. Preservation, approval
and terminal barriers still apply. `observer_repair_returned_work` links the
return to the rejected Observer request. The raw reply remains in the Observer
transcript, and the Coder slice uses the ordinary request ledger and gates.

A valid current Observer answer whose primary action is below the 0.75
forwarding threshold gets the same kind of return while native work remains on a
Coder work turn. Its advice is still not delivered, and a high-confidence
secondary action does not change that. `observer_low_confidence_returned_work`
links the return to that Observer request. Each such slice spends the Coder's own
allowance and ends at the next Observer opportunity, so the ordinary caps bound
it. The low-confidence report-only request is kept for the report turn or for a
task with no native work left; before this rule it closed the iteration with
unused allowance (S28 round 3 ended after 9 of 32 task requests).

`self_dogfood/measurement.py` derives development-only milestones from sealed
native receipts and independent test summaries. Missing measurements are
`not_evaluated`, unsuccessful ones `not_observed`. Reproduction requires the exact pre-edit command plus the frozen failing-test identity
and failed-test count; dependency/build failure is not reproduction. Behavioral change requires an
observed improvement against the frozen baseline counts, not merely a source diff.
Qualification is still the conjunction of all existing gates; the budget gate now
checks the separately frozen pools, role reservation and exact ledger charges.

### Edit outcomes and declared check selections

`execution_evidence::FileEditOutcome` distinguishes `changed`, `unchanged` and
`failed` native file operations; unrecognized/refused/pending results remain
unknown. Direct writes, text/JSON patches, diffs and approved pending edits
compare content before writing. Creating a previously absent empty file is a
change. `OK: unchanged` never writes the file, runs a post-edit test, resets
failed-edit memory, advances recovery, completes a working-memory step, supplies
acceptance evidence, invalidates current proof or requests a mutation impact.
The approval store still rejects stale previews; its result records `changed`
and zero `bytes_written` for an unchanged operation.

`evidence_packet::ActionEvidence.edit_outcome` and
`work_progress.native_file_edits.unchanged` expose this distinction to both panes.
An unchanged operation can succeed as an operation without being an edit.
Historic `OK: wrote/patched/applied` receipts retain their legacy interpretation;
without before/after content, older no-op receipts cannot be repaired retroactively.
The coupled and self-dogfood evaluators count only `edit_outcome: changed` as a
native edit. Missing fields retain the legacy interpretation; explicit unknown
or unchanged outcomes do not supply edit credit. Unchanged operations also
preserve repeated-observation pressure.

`agent/check_catalog.rs` derives `available_checks` from the current human task.
Existing exact required commands receive `required-1`, `required-2`, etc. A
standalone optional `<task_checks>` JSON block (`version: 1`, `checks` array of
`id`/`command`) can name recognized verification commands such as a reproducer.
It neither adds nor satisfies a completion obligation. Quoted/fenced examples
and runtime/Observer messages cannot create a catalog. Invalid or duplicate
catalog declarations disable selections while preserving original requirements.

A Coder selects `exec({"check_id":"reproduce"})` alone. The runtime resolves
it before action/recovery gates, pins `cwd` to the normalized task root, and
records the ID, full command and directory in `check_selected` telemetry and
the correlated native exec arguments. Those expanded arguments are runtime
resolution of the authored ID, not a model-authored command. Unknown IDs,
command/directory overrides and missing roots execute nothing and consume the
ordinary task allowance. Approval, action classification, exact proof, failure
routing and post-mutation freshness stay on the ordinary exec path. Output is
bounded by that path; shell output filters are unnecessary and are never
silently removed or accepted as the required command.
Current-evidence identity uses the exact command and runtime execution directory,
so a newer failed direct call or another ID for that command supersedes an older
success. Observer assist receipts correlate the selected ID with the resolved
call even when approval is refused or pending; correlation never grants execution.

The next-action contract can expose a `preferred_verification` for a pending
`cargo fmt --all -- --check` or `cargo fmt -- --check`. It is offered after
baseline reproduction and artifact edits, ahead of expensive final checks.
Diagnosis, an exact recovery recheck and reporting take priority. This ordering
is advisory, and every declared check retains its own proof requirement.

Catalogs are derived state, not a new persisted authority. Provider-signed
arguments cannot be rewritten: Google endpoints keep the existing full-command
schema, and any signed ID selection is rejected without modifying the call.
Unsigned OpenAI-compatible/Mistral calls can use ID selections. Full commands
remain available on every supported Coder provider.

### Provider termination and Observer range repair

After an invalid Observer `done` proposal, its single explicit repair can reach
the provider output limit or produce a malformed envelope with a recorded
transport rejection. `events/report_closeout.rs` then admits **one Coder
report-only wire attempt** only when the source context is still current, a
declared task has no pending artifacts/checks/baselines/recovery, accepted plan
references and current commands exist, and Coder has remaining allowance.
A second admission applies when the Coder has exactly one remaining request
and the declared task assigns it a report-only turn. A completed, structurally
rejected Observer repair may then hand that request back for an authored
blocked report, even with outstanding proof. An unresolved approval or user
refusal blocks this route. Each mode is rechecked at consumption.
The current repair must have exactly one matching Observer receipt. A completed
repair that is rejected semantically (a parsed action the native gates refuse,
such as a `done` whose report fails the standalone outcome lines) admits the
same verified report-only attempt: when every native obligation is current,
only the authored report remains, and the rejected text supplies no advice or
proof. The last-request blocked handoff still requires a structurally rejected
repair. An unclassified response, stale context, blocked terminal diagnosis,
missing evidence or a provider error ends this path.

`ObserverAssistRequest` owns the transient pending handoff. Consumption rechecks
native obligations and clears the request. `App.report_closeout_attempted`
suppresses further automatic Observer/Coder cycles until a new explicit Coder
input or workspace reset. `WorkBudget::with_report_closeout` owns the transient
one-wire ceiling, including transport and API retries, without changing shared
limits or the Observer reservation. Its durable request receipt adds optional
`purpose: "report_closeout"`; older receipts omit it. Coupled reports expose
`report_closeout_attempted`. The restriction is also enforced on actual returned
tool calls, so an out-of-schema edit cannot execute.

Observer raw responses and rejections stay intact. This does not manufacture
valid advice, evidence rows or a final answer. Only a fresh model-authored `done`
passing every existing gate completes the task. A rejected/empty report records
`termination: "report_incomplete"` and a provider failure remains interrupted; no automatic second
closeout is started within the iteration. In a predeclared chain, that iteration
can advance under the same progress rule as an accepted blocked report: the
closeout was its final Coder turn, although the rejected attempt is charged as
transport and the ledger can still show Coder allowance. Resume requires explicit
continuation and does not restore an in-flight closeout or grant new budget.

OpenAI-compatible streams (including Mistral and Gemini) retain provider output
termination in the existing request `status`: `output_limited` for `length`,
`output_filtered` for filtering, `empty_response` for a normal empty answer, and
`provider_stopped` for an unrecognized terminal reason. These terminal streams
still deliver `Done` to end UI streaming; that signal does not mean a complete
authored envelope. Only `completed` responses can receive transport repair credit,
so truncated/empty/filtered output remains task work even when it also fails JSON
validation. Visible provider notes are diagnostics, never authored proof. Existing
receipts retain their recorded status; no historical ledger is rewritten.

A fully framed Observer object with an explicit optional response contract can
express one no-tool clarification as a single `suggestions` object. The parser
wraps it in a singleton array when it has a reason, an explicit null tool,
empty arguments and a string-array `based_on`. The raw response and
`single_handoff_suggestion` recovery marker remain available, and the normal
action validator checks the recovered envelope.

Observer read-range validation uses `ReadRequest::bounds`, as native reads do.
Its specific failure (one-based ordering or the 200-line ceiling) is retained in
the UI and explicit repair prompt rather than replaced by a generic schema error.
Invalid ranges still cannot be forwarded, and only a newly valid suggestion can
be queued. No bounds are silently clamped.

Structured account-exhaustion errors on the OpenAI-compatible chat/completions
routes stop retries without changing the receipt schema: the request remains
`status=http_429`, `charge=task`, and the task remains interrupted/incomplete.
Only exact `error.code` / `error.type` values `insufficient_quota` and
`credit_balance_exhausted` trigger this policy. Temporary/unknown 429 responses
keep bounded retry behavior. A retry denied by the request allocator retains
the previous provider error as context while preserving the underlying typed
budget error. This transient error context is owned by the streaming call; it
adds no persisted authority or completion evidence.

### Reviewing a rejected edit

The TUI and coupled runner choose the Observer's perspective when they
assemble a next-action request. A general review with a current, executed,
failed edit receipt tells the Observer to look at the Coder's attempt from
outside, including when that attempt followed the Observer's own advice.
Diagnostic reads, test reviews, terminal diagnoses and budget handoffs
keep their existing system message. The selection stays with the request
through repair and reconnection. It grants no tool access or proof.

The Observer's prompt copy of a failed `apply_diff` keeps the target,
call ID and failure but omits the proposed diff. On older receipts the
prompt can also omit numbered excerpts from a temporary buffer after
the tool reported that no hunks applied. The original packet and stored
tool result remain available for audit. When a trailing patch marker
requires an all-or-nothing repair, new failure diagnostics use the
original file for context. A partial write from an ordinary diff still
shows the skipped hunk's input, including previously accepted changes.

### Bounded Observer stream reconnection

`events/observer_request/reconnect.rs` owns one optional reconnect per native
next-action assist, shared by interactive TUI ticks and `coupled-run`. The
streaming adapters assign optional `RequestReceipt.stream_interruption` only for
`missing_terminal_frame` (EOF before a terminal response) or `read_failed`
(response-body read failure). The receipt must be from the current Observer
request cursor. Error text, a broad `stream_interrupted` status in old receipts,
HTTP errors, provider error frames and tool-call protocol errors cannot authorize
reconnection. Empty, filtered or output-limited terminal responses retain their
existing action-repair handling.

A reconnect repeats the active native prompt and any existing schema-validation
feedback, excluding the interrupted output. It appends current remaining-budget
accounting; the original evidence and task obligations stay unchanged. The
interrupted text and original error remain visible and in the trace. Even valid
JSON received without terminal delivery is never parsed or forwarded as advice.
The recovered response must pass the ordinary action, argument, confidence and
native-evidence gates.

Consumption rechecks the Coder transcript/intent/root, both routes and credentials
(in-memory hash only), sampling limits, UI language and project check command.
New work, manual replacement or cancellation invalidates the pending reconnect.
It requires at least two remaining task requests and positive Coder allowance;
blocked-terminal diagnosis never reconnects. The interrupted attempt stays spent.
`WorkBudget::with_observer_reconnect` bounds the fresh delivery to **one wire
attempt**, including HTTP compatibility/retry paths. Its durable receipt has
`purpose: "observer_reconnect"` and `retry_of: <original request id>`. No budget
cap or reserved role share increases. Only a separate, complete response rejected
for pure schema reasons can receive existing transport credit; that credit does
not expand the reconnect wire ceiling.

One reconnect and one action-contract repair can occur in either order. Repeated
stream failure never grants a second reconnect. A failed request owner suppresses
ordinary automatic Observer assistance for the same context, avoiding a next-tick
retry loop. The headless driver retains recovered errors in `trace.jsonl` but
uses the terminal outcome for `report.error`; `completed` still requires a valid
Coder `done`. Failed/exhausted reconnects end interrupted, with unknown usage left
unknown. Pending reconnect state is transient and is not rearmed from a saved
receipt; resume remains an explicit continuation within the spent ledger.

## Cargo source observations

The current human task message can carry `new_rust_sources`, a bounded list of
workspace-relative source paths created by successful native writes. A new
human request starts its own list. The producing tool result can carry
`cargo_inputs` with a target label and per-file status. Missing fields in an
older session mean no observation. Provider serialization removes the local
fields and renders the advisory receipt in the Coder's message. The Observer
reads it from the correlated native action with the usual freshness filter.
An implied write or shell action has no native call ID. Its latest observation
can instead appear in `execution_evidence.cargo_input_handoff` with a null
`tool_call_id`. A later executed edit or shell action supersedes that observation.
Neither field participates in verification proof. [File and target semantics](cargo-inputs.md)

`task_obligations.deferred_edit` is an optional advisory derived from correlated
calls in the current human task. It carries the original proposal call ID, the
verification call ID and command, and the original single-file arguments.
System context, assistant prose and explicit runtime continuations preserve the
native sequence. A new human request, an implied action, another operation,
missing or partial source, user refusal, mixed diff or stale target withhold it.
The preview is bounded to a 4 KiB one-hunk diff and a complete recorded read of
at most 32 KiB. Both the normal governor and the ordinary file tool judge any
fresh submission. The field creates no persistent queue, receipt or edit.

`task_obligations.explicit_edit_paths` carries the current human task's literal
file list when a standalone `Allowed paths only:` line is followed by Markdown
dash bullets. Entries are bounded to 64 workspace-relative file names of up to
240 bytes each. Quoted examples, fenced code, glob patterns and an ambiguous
list do not establish this field. A new human task supplies its own scope.
The native `write_file`, `patch_file` and `apply_diff` tools check the target,
and the Observer validates suggestions for those tools against the same list.
Read operations can inspect files outside the list. Shell commands and the
independent post-run scope check retain their own policies.

During a fix, one scoped native symbol lookup can pass the observation limit.
It needs a literal identifier and a listed file or its immediate directory. A
correlated search result (including no match or a search error) spends the
opportunity in the current mutation window. A pre-execution refusal does not.
The result supplies locations for inspection. Acceptance still requires the
original native checks and independent assessment.

For hosted OpenAI Chat Completions, native and Web tool requests set
`parallel_tool_calls` to false. Native `request_started` telemetry records
the boolean when sent. A named unsupported tool option can be removed once
per request option and endpoint. The runtime checks the actual number of
returned tool calls before execution.

When the Observer proposes invalid `read_file` arguments during a required
diagnostic read, its one repair prompt carries both the validation error and
the current path from the native recovery state. The Observer supplies the
replacement action and it goes through the ordinary validation again.
Native next-action Observer requests to hosted OpenAI ask for a JSON object.
The response-format request shapes provider output. Only the existing native
validator can accept an action or make a hint eligible for forwarding.

In a bounded Web task each buffered provider send reserves its own ledger
entry, including a compatibility retry or a switch to the completions endpoint.
Text-only named file blocks use the same explicit edit list before their batch
can execute. The first full reread to confirm a deferred proposal bypasses the
in-process file cache and compares the returned bytes with the original read.
The bounded Web tool client reports upstream redirects directly, so a 307 or
308 cannot trigger another provider POST inside a single ledger entry. Named
Markdown fences supply file contents even when their language is a shell.
Scope validation checks every named target before the six-file write limit.

A direct repair or revision can describe a read-only subject while requesting
a change to a named artifact. The native task classifier recognizes that
bounded case when the opening imperative names a file present in both the
human allowlist and the structured requirements. An explicit read-only
instruction elsewhere keeps its authority. The classification changes neither
the file allowlist nor the native edit and verification evidence required.


### Task-local strategy recall

Before compacting assistant turns, the native loop can store a version-1
`strategy_recall` object on the current human request in the saved message
array. It retains at most one earlier reflected approach, its matched native
action and one repeated observation. Ranged reads keep their requested line
window, so inspecting a declaration and its dispatch are distinct. A repeated
observation can still be necessary after a source change. Each text field is bounded to 160
characters. The local field is stripped from provider messages. The
deliberately projected `strategy_memory` combines these historical cues
with the current task's admitted plan. A new human message starts its own
scope, even when the task text repeats. Older sessions rebuild cues from
retained messages. These fields carry no edit, check or approval authority.

An outstanding literal patch remains in its original correlated tool exchange.
The newest barrier and a bounded confirming read are protected during
compaction. The native runtime derives the current advice from that history
and the actual workspace each time it is needed.

The nearest state-changing exchanges also delimit a saved proposal after
compaction. Consecutive diagnosis refusals of the same literal patch in the
same workspace keep the original proposal ID. The confirming read must
follow the most recent refusal. An earlier failed or refused command cannot
supply an accepted strategy through exit text printed in its output.

The Observer horizon includes the shared and Coder request counts. On a
pre-send snapshot, `next_coder_requests` also accounts for the Observer's
pending task charge. Reply validation uses the current native ledger when
available. `next_coder_turn` follows the Coder's own declared report
reservation. With no Coder capacity, a validated no-tool handoff stays
visible and queues nothing. Its explanation can name the first action
on a future continuation.

For an ordinary task with no declared acceptance contract, a retained historical
action can be rendered as a short Coder recall. A file strategy is matched by a
named target and compatible read or edit intent. Other operations need their
recorded invocation in the reflection. Missing grounding leaves the strategy
unmatched. A legacy session bridge with multiple human tasks is rederived from
the current task before it can enter the Coder prompt.

When a confirming range covers an entire JSON file, the native read may
append an array-edit recipe. A deferred proposal compares the declared
source bytes with the current file and accepts only the canonical diagnostic
appendix for those bytes. Unexpected trailing text leaves the reread due.

### Bounded coupled iterations

Each chain owns its top-level `iterations.json` and task copy. Each child
output owns its session, work ledger and report. `src/coupled_status.rs` is
the read-only inspector over this layout: `spiral coupled-status --run-dir`
reconciles the manifest with each round's ledger without calling providers
or modifying records, reports missing-ledger usage as `null` rather than
zero, counts in-flight and transport attempts once each in the wire total,
and keeps the recorded completion claim separate from independent receipt
qualification. See [coupled-status](coupled-status.md). The manifest attributes
task and transport usage to the original child task ID. The child's
`iteration_progress` uses fresh correlated native call IDs. Previously
recorded edits and checks do not count as new progress on a resumed budget.
The optional `newly_reproduced_baselines` field records a declared pre-edit
failure once, when the executed command at the task root has a failing
unittest or libtest count. An ordinary nonzero exit or a repeated failure
does not earn another iteration.
A run with positive progress can still fail its acceptance checks.
An accepted `blocked` termination with this fresh progress can advance even
with unused Coder requests. It does not increase the declared number of
iterations or transfer unused credit. When the last task request is an
ordinary Coder delivery and its stream ends early, a chain with fresh progress,
a saved session, and another declared iteration can carry that work forward.
The interrupted row keeps its error in the child report and names the charged
request in `continued_after_coder_stream_request`. The next child gets its
own ledger. Approval barriers, refusals and other provider failures still
stop the chain. Within a round, the first accepted blocked report without
progress can be returned once as work when the Coder has capacity. The
child trace then records `blocked_report_returned_work`, and the session keeps
the accepted report followed by a runtime-origin `[Blocked report returned]`
message.

Once per chain, a blocked round with zero Coder requests left can also open
the next predeclared round after a confirmed diagnostic read. In the same
round, an `apply_diff` hunk failed, the governor held a literal `patch_file`
on that target, and the Coder read the exact line window the governor named.
The bytes must still match uniquely and native recovery must allow a repair.
The accepted blocked report must quote the proposed replacement in its next
steps. The child records the read call ID in `iteration_progress.confirmed_patch_read`.
If the driver opens the next round on this evidence, the manifest row records
that ID in `continued_after_confirmed_patch_read`. The new round requires an
ordinary governed edit and the original verification receipts for completion.
If its first retry of the same patch has malformed evidence, the evidence
gate rejects it. Recovery can retain the repair phase while the Coder
corrects the evidence fields against that confirmed read. It rechecks the
proposal, the current source window and the pending failure at the handoff.

A version-1 `iteration_handoff` on the original human message stores the
source task ID, up to 600 characters of an accepted terminal Observer
summary, and up to 800 characters of its clarification reason. It requires
one no-tool clarification with empty arguments and no acknowledgement.
It is stripped from provider messages and projected as historical context
for the same task. The latest accepted Coder blocked report may also expose
its next steps. File writes, approvals and check receipts retain their native
authority.

After an unaffordable or already-spent Observer repair, a rejected oversized
primary read can yield to the Coder. The runtime can describe the first
legal window at the same starting line only for a declared missing artifact
or mandatory diagnostic target and only after validating the bounded
action against current obligations. Secondary suggestions and response
contracts are discarded. The original Observer reply stays rejected. An
`observer_return_for_delivery` trace names the derived window, and only a
new Coder tool call can execute it.

### Restoring a formatting diagnosis

A failed `cargo fmt --all -- --check` can report several independent
differences. A valid `Diff in <path>:<line>:` section with added or removed
lines identifies a Rust file to inspect. Every reported path must resolve to
a file inside the current workspace. Only the first changed section guides
the read. A read can advance diagnosis to repair. The exact failed formatting
check must succeed at the task root to clear that obligation.

When an older session has an empty version-2 recovery snapshot beside that
failed check, the runtime can reconstruct the formatting diagnosis from its
correlated native output and subsequent recorded actions. Later checks
and nonempty recovery snapshots retain their normal precedence.

A single terminal Observer clarification with a reason, explicit null tool,
empty arguments and `response_contract.required=false` may supply its one
`based_on` reference as a string of up to 800 characters. The native parser
preserves that text as the sole list member and records the wire recovery.
The original response remains available. Evidence maps, multiple suggestions,
required acknowledgements and executable suggestions retain their normal
type checks.

A coupled child iteration projects its newly created WorkState allowance into
the runtime continuation message. It is not new persisted state or a human task;
old blocked reports and parent-ledger protections remain unchanged.

Low-confidence Observer handoff reuses the transient request's
`pending_report_closeout` with reason `LowConfidence`; no new durable owner is
introduced. Raw advice remains in the Observer report, while the Coder receives
only a native report instruction. An authored, validated `blocked_report` remains
the same-task continuation record. Native completion evidence, terminal status,
iteration progress and approval barriers keep their existing authority.

## Resuming after an incomplete closeout

An accepted native `done` call with an `OK: blocked` result and nonempty
`blocked_report.remaining_acceptance` is retained as historical reporting.
Its assistant turn does not replace the resumable work plan, last work
reflection, working-memory strategy or shared strategy summary for either role. These projections require the matching
call ID and adjacent native result; rejected, unmatched and text-only reports
do not qualify. Earlier work strategies, failed-check recovery, approval
barriers, outstanding obligations and the full terminal transcript remain.
Compaction protects the admitted plan associated with a closeout. When no
validated work plan survives, the runtime can revalidate that admitted plan
for tool admission and retain its acceptance references for both roles. This
plan stays tied to the original closeout even after a successful resumed read.
No new persisted state, budget, progress credit or completion exception is added.

## Observer contrast and cue strength

`src/observer_action/contrast.rs` projects a testable alternative on
eligible next-action work turns. The existing diagnostic read remains first.
Terminal diagnosis, handoff, report repair, required recheck, verification
handoff and dedicated test review retain their own instructions.

The projection uses a current failed check with a unique matching call ID,
command and an authored assertion, or a current source-bound output comparison
in role history. The assertion can carry `repeated_input` with
`row_lines`, `field`, `value` and `held_fields`. The source must still
match the Coder's observed test. The Rust extractor recognizes two identical
literal calls to one local JSON helper, a single boolean argument copied
directly to one key, and fixed remaining fields. The line numbers describe
the fixture. They cannot establish that the consumer used either row or
that the alternative is a legal producer state. The omission check keeps
the original input intact. It asks for two predictions if only the omitted
values were filled in on a copy. For example, with two explicit and one
omitted tier, setting `tier=free` predicts `3->3` under that default or
`2->3` for an explicit-only count. Both are hypotheses.

An `input_omissions.next_lookup_to_check` can describe the next direct count
assertion on the same JSON object in that test. A current post-failure read
must show the original field and omit the next key in one unambiguous object.
The projection includes `test_line`, `asserted_path`, `visible_keys` and the
source read location and ID. This is an unmeasured follow-up. It provides
no assertion operands, new obligation, product requirement or check credit.

`src/work_budget/observer_signal.rs` owns optional
`requests[].observer_signal` in the native work ledger. Only a single,
completed task-charged Observer request for the captured task and cursor can
receive a sample. Interrupted, malformed, rejected and explicit repair turns,
no-tool replies and unavailable comparisons carry no score. A successful
reconnect uses its own receipt. A skipped sample leaves the cue unchanged.
The signal stores small enums and a boolean. It contains no source, generated
prose or model score.

The signal measures the Observer's reply. An otherwise eligible answer below
the 0.75 delivery threshold can affect the next cue even when the Coder gets
no advice. Count delivery from the Coder request, acceptance from the
decision receipt and execution from the matching tool result separately.

| Field | Observation |
| --- | --- |
| `cue` | Strength used for this request, one of `normal`, `remind`, `refocus` |
| `count_operands` | Both counts near the field or a label, irrespective of order |
| `omitted_count` | Named field and the explicit plus omitted sum |
| `omission_control` | Assignment of the named field and both conditional count transitions nearby |
| `repeated_flag` | Both true and false bound to the same repeated field |
| `output_pair` | A current named output leaf with observed and target values in order |
| `patch_preview` | `changes`, `unchanged` or `mismatch` from a complete retained source preview |
| `supplemented` | A separate untested native question accompanied an already eligible hint |

The five text fields use `primary`, `summary_only` or `missing` for
literal matches in the original primary reason and summary. An absent field
means there was no corresponding measurement. One primary control, flag
comparison or output pair lowers the next cue by one step. Missing all
of these and the quantities raises it by one. A primary sum or both counts
alone set the next level to `remind`, even if the answer used prose.
Receipts predating `omission_control` retain the original sum-based rule.
A complete preview that fails or changes nothing raises the cue even if
the text matched. When no contrast was offered, a changing preview lowers
it. Partial, whitespace-only and runtime-substituted previews are unscored.
The range saturates in both directions. The original role cue on a rejected
edit remains a floor. A new task starts at normal. A verified coupled
continuation can inherit only the prior level as `initial_observer_cue`,
omitted at normal. Old receipts remain neutral on reload.

Native TUI and coupled requests apply the cue to the Observer system message
and retain it on reconnect. A Coder hint can include a separate native
contrast after the paired advisory. Model-authored arguments, acceptance,
checks, request charges and completion criteria are unchanged. Browser
projection can reuse the prompt guidance with native evidence. Browser
display state does not set native cue history.

TUI replay reports a standalone sample as `metrics.observer_signal` without
creating wire receipts. `python3 scripts/measure_coupled_run.py RUN_DIR`
reports `observer_signals` per round and overall. `primary_fraction` counts
one success per reply containing at least one primary contrast, divided by
replies with a contrast opportunity. `operand_fraction`, `sum_fraction`
and `omission_control_fraction` each count primary mentions among replies
where that particular field was measured. Patch-only turns have their own counts.
`sample_wire_indices` locates each entry of `cue_sequence` in the same scope's
zero-based request order, including transport wires. `cue_changes` counts
stronger, steady and weaker transitions between consecutive samples. Fewer
than two observations give a null change count.
Missing measurements or incomplete ledgers leave the corresponding aggregate
null. Free paraphrases can miss and exact quotes can still be wrong. These
are communication and source-fit measurements, never an estimate of a
model's mental state or of the correctness of a proposed fix.

## Observer intervention decision brief

`observer_action/work_route.rs` derives the version-1 whole-task route from
native `task_obligations` and the projected request allowance before prompt
compaction. General, diagnostic and terminal handoff prompts receive it. The
route lists up to 16 deduplicated artifact paths with their kinds, requirement
IDs and native edit-receipt status. A written artifact is not marked as
semantically complete. Dedicated test cases and shared behavioral rules stay
visible after checks pass, with up to 12 entries per list and descriptions
bounded to 1,200 Unicode characters. Lists report totals and excerpts identify
truncation.

The verification view deduplicates pending and required exact commands. It
shows checks due now, checks due after another edit, and how many current
receipts that edit would invalidate. The edit-then-finish lower bound reserves
at least one edit, every missing artifact edit when known, outstanding baseline
reproductions, the full exact-check set and one report. Capacity subtracts that check/report reserve from the next
Coder allowance. It excludes unknown reads, diagnosis and repairs; unavailable
accounting remains null. These are planning facts, not new gates or allowances.

The Observer's existing `why_this_first` and `fallback` strings are forwarded
in the validated soft hint as quoted advisory data, capped at 700 characters
each with explicit truncation. They share the primary suggestion's confidence,
validation and stale-context checks. No new envelope field or persistence
owner is introduced: the current system message carries the advice through
session saves and context compression, and the next continuation refreshes it.
Native evidence, approval and
completion gates never consume these strings as proof.

The Observer prompt derives a bounded brief from native execution receipts before
compaction: the last six proposed actions retain executed/succeeded/freshness
separately, with an explicit omission count. Only the latest unexecuted native
governor rejection can identify a current admission barrier. Complete goal and
acceptance fields quoted by a native Plan Gate rejection can be copied verbatim;
truncated or malformed fields stay unknown. Historical gate messages or strings
printed by executed commands do not become current admission instructions.

The TUI and headless path project `previous_assist_outcome` from the latest
assist in the current work ledger. This prompt-only view retains the decision,
bounded target, read range, counts and suggested-action outcome. The most
recent retained matching call is selected by native result order and retains its
execution disposition and freshness. Correlation uses exact tool arguments
or the native check-ID expansion. Missing and ambiguous matches remain
unknown. The current task owns the work ledger. The same receipt format covers
consumed soft advice and advice that asks for an explicit response.

The Observer brief includes `execution_evidence.last_observed_read` when a
retained native read has an unambiguous call ID and recognizable result.
`complete_lines` is the inclusive interval the Coder received, clamped to EOF.
An 8,000-character prefix counts only newline-terminated lines. A null interval
can accompany a clipped first line or an empty file. `file_lines`,
`truncated` and `freshness` distinguish those cases and subsequent changes.
The Observer's own source excerpt can be shorter. For a clipped artifact read,
the task route binds both intervals to the same call. The task outlook can
quote one continuation from the most recent eligible result for a pending
artifact or human target. With no named targets it uses the most recent
eligible result. This quote begins at the first incomplete or omitted line
and contains up to 16 complete Coder-delivered lines and 1,024 UTF-8 bytes.
The quote comes from the saved response under the same freshness and unique
call checks. The outlook pairs the remaining Coder requests with the minimum
delivery requests when both are known, so an Observer can identify which
outstanding obligation to carry past an additional probe.

A new assist receipt can record `first_native_action` when the first observed
native call in the continuation matches a unique call ID, tool and arguments.
A selected call refused by a governor can be identified from its stamped
assistant row and correlated refusal. A missing or ambiguous first attempt leaves
its outcome unknown even if a later call reached dispatch.
It records the target, disposition, known success and any file edit outcome at
that time. Runtime selection can determine that call. The Observer's authored
advice, the Coder's decision and the resulting native action have separate
records. Older receipts and ambiguous first calls leave this field unknown.

The optional `task_obligations.diagnostic_followup` view derives from
correlated version 2 recovery snapshots and their native results. It links an
exact check at the workspace root to a completed read of the diagnosed file.
Location selection ignores the compiler location immediately attached to a
Rust warning. A clipped unittest assertion can supply a focused comparison on
the first failure after that read. Other cases need two matching failures and
reads. In that case the view also names the earlier failure. Matching normalizes
unittest timing and padding before the clipped assertion operator. Executed
processes, edits, changed output and unresolved reads delimit these sequences.

The view can include `unittest_comparison.case` and
`unittest_comparison.arguments` for a single localized method in clipped
unittest output. The arguments use the existing `exec` schema and workspace
root. When up to eight named subtests of that method fail, the view includes
`subtest_failures`. The runner samples the first observed failure and binds
the reported count to the receipt. Both live dispatch and resume require the
correlated failure, diagnostic read and exact comparison arguments. For an
observed difference, the native
`recovery_focus.comparison.frame` receipt retains the final output frame
from dispatch for resume. The optional
`checks_to_refresh` list describes current exact checks that the existing
ledger would reopen after this execution. The comparison remains an
observation of the unresolved check. The assumption ledger treats a command
as this observation when its exact arguments match the current native
failure and read projection. Dispatch applies the usual tool admission and
records the actual outcome.

General, diagnostic and handoff prompts all ask for a concise decision rationale
using existing fields: missing fact, consequence of the next observation, a
plausible alternative and remaining capacity. Explanatory placeholders must not
be offered as executable patch bytes. This is advisory guidance, not a semantic
validator or permission expansion. Existing diagnosis, recheck, approval,
confidence and completion gates remain unchanged. No new persisted state or
provider request is introduced.

When a check stops inside a declared Rust test, the advisory
`task_obligations.authored_test_failure` view carries the current check,
diagnostic and reported source locations. Each site records the line and the
kind of diagnostic (a Rust diagnostic arrow or a test panic). An available
test revision supplies the corresponding source line, bounded to 300
characters plus an omission marker. Coder and Observer use the operation on
that line to identify what the test reached and which fixture precondition or
public behavior still needs checking. A repair attempt or a historical location
suppresses the view. This projection creates no persistent state or proof.

A native site can also carry `assertion` with `check_call_id`, `left` and
`right` in the order printed by Rust. The latest correlated failed check
must contain one complete equality panic for that test name, path and line.
The comparison only quotes null, boolean and short integer representations.
For a printed `Null` on the left of a two-key lookup, `assertion.key_difference`
can name the `asserted_path`, `visible_keys`, `source`, `line` and `read_call_id`.
It requires a later read of a declared Rust source file and a complete
`json!` object in the observed lines. Native assembly checks the read body,
line count and byte count against the workspace and parses at most 64 KiB of
source. It omits ambiguous matches and never supplies a replacement key.

For differing unsigned integer operands, `assertion.input_omissions` can
name one `field`, its `absent_at` line numbers and an `explicit_at` map
from string labels to line numbers. Native projection requires a successful
test edit, an exact workspace match to the bounded review source (8 KiB),
and a matching `assert_eq!` with an integer literal on the printed side
in the named top-level Rust test. It compares two to eight distinct object
lines from preceding `json!` array literals in direct setup expressions.
Objects must share keys with just one variation in field presence. The key
and explicit string labels must be short identifiers in the human task.
A present null, dynamic value or unrecognized label suppresses the hint.
The optional `if_default` comparison requires exactly one explicit value
as a whole underscore-delimited word in the counted lookup. The smaller
operand must equal its explicit row count and the larger must also include
all absent rows. The comparison records that `value`, the addition in
`explicit_plus_absent` and which printed side it fits in `matches_operand`.
It does not infer a default from the task or decide which side is correct.
These lines describe source inputs. They confer no knowledge of runtime
data flow, expected count, edit authority or check credit.

For a required diagnostic read with an `if_default` comparison, the
Observer can receive an additional `human_task_line` inside the quoted
obligation. It comes from the untruncated original human task before
`<task_requirements>`. The field must be unambiguous and occur as a whole
identifier on exactly one line of at most 384 characters. The prompt
skips a line already present in the objective excerpt. Selection ignores
the proposed default value, so a contrary rule can surface too. The
Observer is asked to put the conditional calculation in the primary
reason that accompanies the action. The summary remains separate.

For multiple panics in a declared Rust test, the failed native tool message
can include local `rust_assertion_rows`. At the workspace root, the executor
matches at most four digest sites in source line order against separate
stdout and stderr streams before display clipping, with a combined input
limit of 128 KiB. A row holds the test name, line and two scalar strings.
The projection matches each row back to the same current check, digest
location and name. Older sessions can supply intact displayed comparisons.
The provider message adapter removes the local rows. Only the derived
advisory comparison reaches the prompt. Recovery, edit and completion
authority are unchanged.

For a localized panic in a declared Rust test, native prompt assembly can attach
`authored_test_failure.fixture_context`. It quotes the setup through the panic
line, the local fixture helper and the matching branch of the Python generator
called with a literal argument. Each excerpt cites its workspace path and
one-based source lines. Projection requires a matching current test name and
location. Reads use bounded UTF-8 workspace files. Ambiguous helpers, dynamic
arguments and generators outside the workspace yield no context. The browser's
advisory projection derives from receipts alone.

The Observer's primary reason can cite the inherited input and the test's
changes, then propose a coherent control and a single-change negative case.
The Coder sees the same setup in the task view. The existing diagnostic read,
edit admission, request accounting and verification rules continue to apply.

The first native read that resolves diagnosis for a recognized fixture case
can yield the Coder slice to Observer with `observer_diagnostic_followup.kind`
set to `authored_fixture_read`. Both the failed check and the read must be
bound to current recovery snapshots. The handoff names the test and read call.
Another read of that case in the current task does not schedule the same
fixture handoff. Existing comparison handoffs keep precedence. The return
uses the current work ledger and requires at least three Observer requests
and two Coder requests available. The subsequent edit still needs its
structured evidence and usual admission.

### Observed fixture inputs

A task can opt into one sampled fixture with a standalone
`<fixture_observation>` JSON block in its original request. Version 1 names
the exact `check`, authored `test_path`, and test `case` as reported by the
test runner. Use the complete name for a nested Rust test, such as
`module::case`. The check and test artifact must belong to the same declared
task requirement.

The native executor can retain a final `Fixture observation v1: ` JSON line
from that check's stdout after an actual failed execution in the workspace
root. The frame names the case and contains bounded scalar snapshots at
`generated` or `validator_input` stages, and field comparisons with observed
and expected values. The check itself owns the sampling. The runtime runs it
through the normal explicit tool call, scope and approval. It performs no
implicit fixture execution.

The bounded JSON is local tool-result metadata under
`recovery_focus.fixture_observation`. While the same authored failure is
current, Coder and Observer see the sampled values, the native call ID and
the fields whose operands differ. A subsequent mutation or newer execution
of the check retires the sample. Fixture snapshots are diagnostic data.
Failed checks, evidence, approvals and completion keep their ordinary rules.

When the current sample has mismatches, both prompts lead with the approved
check's expected inputs for the authored test. The repair guidance uses those
inputs as the destination and cites the sampled values separately. It keeps
the mandatory diagnostic read and exact recheck in force. When the task
leaves check order open, declared formatting checks can run early in the
final sweep to preserve freshness across the later checks.
The first Observer handoff after diagnosis uses a native read that includes
the panic line. A possible mutation retires the quoted source context until
a fresh native failure locates it again.


### Interrupted Coder delivery

A budgeted Coder turn can retry one interrupted stream when its own slice has
another request. The failed delivery stays in the ledger. The retry's wire
receipt carries `purpose: "coder_reconnect"` and `retry_of` points to the
interrupted request. The retry keeps the advisory evidence and adds a recovery
instruction. The first delivery owns the decision request and its exact-call
instructions, including optional read and verification offers. Both expire
on reconnect or the next Coder call. Saved history and quoted text remain
intact. Only a complete response can issue tool calls. An exhausted slice,
a final-report turn, an HTTP or protocol error, and a second failed delivery
keep their terminal outcomes. Canceling the Coder task cancels its provider call.

A rejected Observer re-read of unchanged production source can carry an optional
`reread_handoff` in the shared action response. The runtime joins a uniquely
identified source read still visible to the Coder with the current comparison
for a declared source and its failing baseline. It includes the input label
when available, observed and expected numeric fields, the exact check, and
bounded line-numbered excerpts around matching assignments. These matches
locate code for inspection. A new execution measures the effect of an edit.
Caller-supplied handoffs are discarded. A stale comparison, ambiguous receipt
or absent source match yields ordinary re-read feedback.

The Observer's existing repair prompt includes this evidence. When its repair
again requests the same read, the coupled runner may return the native
evidence to one Coder work slice per iteration, including after an earlier
generic repair return. This consumes the existing Coder allowance. The trace
records `observer_reread_returned_work` with the source-read, comparison and
Observer request IDs. The rejected advice stays in the transcript. Coder
edits, approvals, rechecks and the final report use their normal gates.
