# Shared work progress for Coder and Observer

`agent/work_progress.rs` derives `task_obligations.work_progress` from the current
human task and correlated native execution. The same projection reaches the
Coder obligation prompt, TUI Observer and browser Observer. Browser-supplied
progress fields are replaced by native projection. The Coder's existing
obligation prompt also opens for an ordinary repair task once native
observations repeat the same arguments, even without a typed proof contract. This uses the existing
repair/read-only lane classification; empty tasks, idle repairs, a single read
and read-only inspection do not gain an extra obligation prompt from this rule.
No new persistent state, requirement, completion authority or automatic action
is introduced.

The projection keeps these surfaces distinct:

- `original_human_task` preserves up to 8,192 Unicode characters from the current
  root request, with its total character count and an explicit truncation flag.
  Runtime continuation does not replace that root. New human steering starts a
  new task, so prior edits, reads and completion claims cannot satisfy it.
- `task_requirements` remains the declared machine-checkable proof contract.
  It is not necessarily a complete semantic description of the task. A required
  documentation edit plus test does not erase a source repair requested in prose.
- `native_file_edits` counts successful, failed, blocked and unconfirmed native
  file-tool attempts, and lists up to 32 successful paths with an omission count.
  A successful write with a later failed automatic test still counts as a write.
  Unmatched results and assistant assertions do not count. These are write
  receipts, not a current filesystem diff or proof that a repair is correct;
  shell execution can also change files.
- `observations_since_last_edit_or_exec` summarizes returned native read/search
  actions, groups identical tool/argument pairs and retains up to eight repeated
  groups with an omission count. Any executed process or successful file edit
  starts a new observation window. A failed or refused file edit does not.
  Returned reads can themselves fail; their count proves neither diagnosis nor
  complete coverage. Current native results retain the content and freshness.
- `last_done_claims` preserves acceptance lists from the last accepted `done`
  action as Coder-authored claims. An accepted incomplete report does not mean
  the task was completed. Pending exact checks remain separate native facts.

Before recommending documentation, a check or a final report, both roles compare
these facts with the original task and its acceptance criteria. If source work
has no recorded edit, the Observer must not silently collapse the task into its
explicit documentation proof obligation. Repeated observation should identify a
specific missing fact and a bounded next action. A local patch still requires
adequate current content; uncertainty permits clarification, not an invented
edit or forced adoption of a suggestion.

This view intentionally does not infer semantic completion from a filename,
amount of activity, passing old tests, an Observer claim or a `done` receipt.
Independent behavioral checks and the existing native completion gates retain
their authority.

When a native failure requires an exact diagnostic read, the next-action prompt
asks for a single response contract and one read or no-tool clarification. It
quotes the failed check and its source path. The first prompt specifies the
boolean `response_contract.required`, the explanatory string `response_contract.note`
and the string arrays `focus_axes` and `based_on`. The required suggestion
keys come from the same schema as the hosted request. A missing tool or
argument object can prompt a repair showing the current required read.
Prose and review scores supply no tool arguments or confidence. This covers endpoints
that receive the prompt without a response schema. On the hosted OpenAI native route,
the request uses a strict schema for these two alternatives; the Observer still
authors the path and confidence. Ordinary assistance, including terminal
diagnosis, keeps its existing format. Unsupported request options use the
existing metered compatibility fallback. Malformed or duplicate contracts,
invalid paths and insufficient confidence do not acquire forwarding authority.

In declared repairs both roles are prompted to check a proposed import in its
owner and inspect a caller. A file-scoped Rust identifier search can show
same-line lexical declaration and call locations separately from literal match
counts. These leads do not resolve symbols: inline or generated implementations
can still be valid, and code should be read before an edit.

After an edit addresses a diagnosed failure, the next request exposes the
original failed command as `required_recheck` only when it is still a declared,
pending exact check. During verification the Coder's exec menu offers that
command (or its own check ID on compatible routes). Read tools and truthful
blocked reports remain available. This is a request-time hint and schema:
the original approval, working-directory, validation and proof checks still
decide what can actually execute and what counts as passing.

All intervention modes also receive a whole-task route. It groups declared
artifacts by path and requirement, keeps dedicated test cases alongside shared
behavior rules, and shows the exact checks a further edit would refresh. Edit
receipts and current checks describe native activity; semantic coverage still
requires examining the implementation, controls and assertions.

The route estimates the requests left after reserving a full check sweep and
one report. The estimate is an optimistic lower bound, excluding unknown
diagnosis, reads, retries and test gaps. The Observer uses it to choose a useful
milestone, compare a feasible alternative and explain what must continue in a
later iteration. Mandatory diagnosis, rechecks and report-only turns keep their
existing precedence.

The browser derives the current turn from its native request ledger before
running diagnostics or asking the provider. A pending exact verification runs
at the task root even if earlier commands changed the working directory. On a
reserved report turn the browser accepts one native `done` call. Text replies
and other tool calls on that turn leave the task incomplete. Resuming a session
rebuilds the prompt from its retained tool receipts and the current budget.

The review also asks where each identity or counter is owned and reset, using
the declared contract and observed producer or schema. Negative rejection
tests are paired with a question about valid composition across those
boundaries. This can expose an overbroad validator that rejects normal combined
inputs. It remains source-grounded advisory reasoning, not an inferred defect,
an additional mandatory test or a new acceptance criterion.

The existing `why_this_first` and `fallback` fields now reach the Coder with the
validated primary suggestion. Each is bounded to 700 Unicode characters and
marked when truncated. They describe the route and an observation that would
justify changing it. They remain quoted advice in the existing soft hint, with
the same confidence threshold and no additional scheduled action. The native
transcript saves the current system hint and retains it through context
compression. Starting the next continuation refreshes the system context;
historical Observer replies remain in the run's display record.

When a declared public test covers identifier uniqueness, the native Observer
can follow a partial source read to the issuer. It considers up to four Rust
reference paths named in the human task, excludes declared output files and
requires a correlated native read of the same path. For files up to 64 KiB it
quotes current assignment lines, the following collection push when present
and possible initializers of that field. Each quote carries its line number.
The call ID identifies the earlier read that selected the file. The Observer
checks ownership and lifetime, then gives the Coder a public control with two
valid owners and a single invalid duplicate within one owner when the source
supports local IDs. Shared or unresolved lifetimes call for different evidence.
This readback is transient advice and carries no completion credit.

When the pending exact checks and one authored report would use all remaining
Coder turns or more, the Observer sees the first pending command, the available
work slots and the shortfall. The same calculation accompanies admissible
Observer advice to the Coder using the budget at delivery. Required diagnosis,
outstanding artifact edits, baseline reproduction, approval and report repair
take precedence. Both roles can identify a concrete semantic gap that needs
work before verification. Only an executed check can supply its result.

## Reading a local result in the context of the task

The Observer connects each declared artifact with its current read and edit receipts. The task outlook compares the minimum remaining Coder requests for delivery with the budget for the next turn. A shortfall identifies work to carry into another iteration. Even when the minimum fits, an edit or a passing check can leave another deliverable open. For a task described in prose, the outlook identifies the available human scope or admitted plan criteria. A missing task history leaves the scope unknown.

A long read can give the Coder more source than the Observer's action excerpt contains. The native receipt records differing complete-line ranges. When both the native read and its shorter excerpt end inside a single long line, each interval is null because neither result contains a complete line. For example, the Coder might have received lines 1–147 while the Observer can quote only lines 1–60 from that excerpt. The Observer can use the receipt to identify the specific missing fact and choose a narrower read. The line range alone cannot locate a faulty branch. The [checkpoint comparison](evals/2026-12-04-observer-task-outlook/README.md) shows the source bounds and remaining delivery budget for three tasks.

Before accepting a read, the Coder can compare the proposed interval with the union of the complete lines returned by current native reads of that file. The Observer sees the gaps alongside the retained source window. An already issued edit can be compared with those bytes. A complete file read supports an in-memory preview, while a partial read can establish that the old text of a search or first diff hunk was seen. File-wide uniqueness and later hunks still need verification. The comparison leaves the actual file and action gates in charge of execution.

When edits are pending, both roles see the exact checks that would be deferred under an edit-first schedule, allowing one tool per request and one authored report. A separate probe may displace one additional check. A deferred check remains unverified until its own execution receipt arrives.

With a retained source window, the Observer can compare a current failed exact check's digest with the quoted source before requesting another read. The Coder also sees how much of the proposed interval was already read and how many artifact edits a read would defer after reserving the report. A structured append to `tui_replay.json` can be checked against the replay runner's case and target-selection rules before acceptance, even from a partial file read. The preflight covers the proposed case input. The exact replay command still supplies the verification receipt.

When a later native read extends the earlier source window, the Observer sees both excerpts and the remaining coverage gaps. Complete lines from compatible receipts can supply an in-memory edit preview when their ranges cover the file, overlapping lines agree, and their joined byte count matches the native headers. The edit tool checks the actual file at execution time.

After a current native source or fixture write, a remaining declared documentation artifact can get its own closeout view. It names the guide, its current read evidence, any mandatory diagnosis or recheck, and the exact commands to run after the guide edit. The view counts those prerequisites and the report when estimating what must carry forward.

When the last declared artifact is an existing Markdown guide, a high-confidence patch proposed without retained native read or search support is presented as a same-path read. The original proposal stays in the assist receipt, and the response contract identifies the read as runtime-selected. Coder acceptance uses the selected action. Native mutation evidence, verification and approval gates still apply to the later edit.

The Coder evidence gate accepts its normal path list. When an authored `target_files` entry joins exactly two different paths with `and`, the runtime can also recover the list if both names are declared by the original task and one is the exact mutation target. A declared filename that contains the conjunction stays literal. The normal evidence check still requires a prior observation supporting the mutation target.

On an open work turn after a declared source read, the Coder also sees the
existing evidence field names before its first edit. The runtime leaves the
values to the Coder. During diagnosis the Observer can retain the same bounded
prefix that overlapped the first complete source window when an accepted
second window continues directly after it. Both headers must agree on line
and byte counts. A gap or a different size drops the prefix. The Coder already
has the source in tool messages.

For a short prose list in the human task, `repair_brief.list_review` can
quote items whose distinct words have no match in the additions or replacements
of changed source patches. It compares English words of 4 to 48 letters, ignoring
case and words shared by several items. It appears only when some items have a
match and others lack one. Different terminology can describe the same logic,
and matching words can occur in broken code. Use this cue to inspect branches
and choose tests. It has no effect on acceptance, proof, or the task budget.

For a failing Rust assertion, both roles can see the two scalar values in
printed order beside the failing test line. Identify which expression
produced the measured value. For a count, account for each fixture entry,
including defaults. A null result can come from a lookup of a missing key.
When the observed source constructs a corresponding JSON object, the Observer
can compare its visible keys with the test lookup and explain which side to
check against the task. Confirm the result by running the real command.

When a count fails in a Rust test that Coder edited, both roles may also see
which literal JSON rows omit a field and where the test sets it explicitly.
First check that the rows reach the assertion. For example, if the task says
an omitted tier means free, add those rows to the explicit free rows before
comparing the two operands. A name in a different column can be misleading.
Even when a diagnostic read must come first, Observer should pass the field,
line, rule, arithmetic and proposed correction in its primary reason. Keep the
control that exercises omission and investigate other failures separately.
When both numbers fit the same omission, the conditional calculation shows
the sum and its matching operand. Check its premise against the original
request. An expectation introduced in a new test cannot by itself establish
that a public field must exist.

Several Rust tests can panic in a different order each run. For up to four
reported sites in one declared test file, the native runner pairs each
short comparison with its own location before shortening console output.
This keeps a clipped middle failure available at the first handoff. The
same failed command still needs diagnosis and a successful recheck.

On a report turn with every exact check pending and no current check to cite,
the Coder can see how to carry all plan criteria forward. A pass before the
last edit belongs in the history. Citing it as current proof still fails.

If the primary Observer proposal appends a replay case and its nested JSON ends with one extra closing brace, framing recovery can remove that byte once. The preceding bytes must be one object with unique keys, and the case must satisfy the native input and target-selection rules. The runtime records the recovery. The original response remains available, and the Coder still decides whether to accept the corrected arguments.

## Acting on an accepted suggestion

When the Coder explicitly accepts a delivered edit, read, search or verification on its first reply, the runtime selects that tool and its exact arguments once. The TUI, headless coupled runs and the browser send it through their ordinary plan, evidence, scope and approval checks. The Coder can override the suggestion or defer it when it needs more evidence. A final report still requires the Coder's own completion call.

The session records which tool the provider proposed first, whether its arguments matched the delivered suggestion, and which call the runtime selected. The subsequent tool result records execution. An accepted suggestion can therefore have a blocked or pending outcome. Google tool calls that require signing must match the provider's own call. In the browser, the one-use offer and its retries reserve their expected position in the task's request ledger. Intervening task requests expire the offer and require a fresh Observer handoff.

Browser verification suggestions use an exact command and can name the locked workspace root as their working directory. The TUI also resolves native check IDs. The report reads Before and After test counts from each selected result in execution order, including when a provider reuses a call ID.

For a task with checks in `task_requirements`, native edits run an inferred project test automatically only when it matches one of those commands. An explicit project test override takes precedence for automatic testing. The Coder still owes the exact verification receipts after its final edit.

The Coder can begin with a single `decision: accept` line or place its decision in the labeled `[Observer response]` block. A closed `<observer_response>` block and a closed, attribute-free `<observer_response_contract>` reply carry the same decision. The first completed provider reply supplies the explicit decision for both selection and the assist record. Quotes, the input template and conflicting decisions are ignored. If the Coder gives no explicit decision, the assist can still infer its response from the first tool call. The decision and the literal action travel together on the first Coder request. The response contract refers to the paired advisory, so verbatim patch arguments appear once across those two messages.

For a paired tool proposal, the response contract names the tool to use in the Coder's planning block. Another tool or different arguments require an override. The TUI and coupled runner send the decision request once per handoff. Later calls and a stream reconnect keep the soft advice and omit the expired decision request. This affects the outbound prompt only, so the saved transcript still contains the original contract.

The [three-checkpoint handoff study](evals/2026-12-04-observer-handoff/README.md) records the Coder's original choice, the selected call and what the tool actually executed. The [fresh Luna checkpoint comparison](evals/2026-12-04-observer-action-evidence/README.md) follows the selected operation through the ordinary gates and measures how the Observer used source ranges and the remaining requests.

The [pre-acceptance comparison](evals/2026-12-04-observer-preaccept/README.md) measures which lines a reread added, which proposed edits actually ran, and which deferred checks reached the Coder.

The [next checkpoint comparison](evals/2026-12-04-observer-final-stretch/README.md) records a narrower live read and replays the exact archived proposal through the replay append framing recovery.

The [post-action continuation study](evals/2026-12-04-observer-native-continuation/README.md) starts from the saved follow-up reads and writes. It measures the guide closeout route and replays the Coder's exact blocked CLI patch through evidence path normalization.

Final reporting keeps the measured TUI replay passed and total counts from the completed native command, including when its stderr is omitted from the tool display. Successful single-suite Python unittest runs can report the number passed after accounting for skips. Unsuccessful runs keep failure events separate from passed methods. A phased report citing a passed/total fraction checks both numbers against that command's recorded counts.

The [replay closeout study](evals/2026-12-04-replay-json-closeout/README.md) records the Luna pair completing the saved guide repair, both exact checks and an audited native report in one live continuation.

The [env-bool closeout study](evals/2026-12-04-env-bool-closeout/README.md) records recovery from an unobserved guide patch, an exact post-edit Python check and the native report's separate historical and final counts.

The [pilot CLI closeout study](evals/2026-12-04-pilot-cli-closeout/README.md) records the Luna pair continuing from the saved source repair through the guide read, edit, 7/7 check and authored report.
