import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { mountApp, textOf } from './helpers/app.mjs';

const root = '/workspace';
const configuredRoot = '/workspace-alias';
const command = 'python3 -m unittest';
const planAndThink = `<plan>
goal: Verify the configured tests and report the result.
steps:
1) Run the test suite.
2) Report the verification evidence.
acceptance:
1) The test suite passes.
risks: tests may fail
assumptions: the test runner is installed
</plan>
<think>
goal: Verify the tests.
step: 1
tool: exec
risk: incorrect evidence
doubt: none
next: ${command}
verify: successful native result
</think>`;

for (const { label, args, approval = false, expectedCwd, blocked } of [
  { label: 'runs the explicit locked root from a nested browser directory', args: { command, cwd: root }, expectedCwd: root },
  { label: 'queues the explicit locked root through normal approval', args: { command, cwd: root }, approval: true, expectedCwd: root },
  { label: 'preserves the implicit browser directory', args: { command }, expectedCwd: `${configuredRoot}/nested` },
  { label: 'refuses an explicit directory outside the locked root', args: { command, cwd: '/elsewhere' }, blocked: /cwd must be the locked workspace root/ },
  { label: 'refuses check-ID-only actions', args: { check_id: 'required-1' }, blocked: /without check_id/ },
]) {
  test(`browser exec ${label}`, async () => {
    const json = data => new Response(JSON.stringify(data), { headers: { 'content-type': 'application/json' } });
    const call = { id: 'verify', type: 'function', function: { name: 'exec', arguments: JSON.stringify(args) } };
    const app = mountApp({
      forceAgent: true, coderMaxIters: 1, autonomy: 'off', toolRoot: configuredRoot,
      requireEditApproval: false, requireCommandApproval: approval,
    }, { fetch: async (url, options) => {
      const body = options.body ? JSON.parse(options.body) : {};
      if (url === '/api/status') return json({ ok: true, features: { chat_tools: true, pending_commands: true } });
      if (url === '/api/governor_contract' || url === '/assets/governor_contract.json') {
        return json(JSON.parse(readFileSync(new URL('../../shared/governor_contract.json', import.meta.url), 'utf8')));
      }
      if (url === '/api/observer_action') return json({ native_messages: body.messages, packet: { tool_root: root } });
      if (url === '/api/exec') return json({ cwd: body.cwd, exit_code: 0, stdout: `OK\n__SPIRAL_CODER_PWD__=${body.cwd}` });
      if (url === '/api/queue_command') return json({ approval_id: 'verify-approval' });
      if (url === '/api/chat_tools_stream') {
        const finish = { finish_reason: 'tool_calls', tool_calls: [call] };
        return new Response(`event: delta\ndata: ${JSON.stringify({ delta: planAndThink })}\n\nevent: finish\ndata: ${JSON.stringify(finish)}\n\n`, { headers: { 'content-type': 'text/event-stream' } });
      }
      return json({});
    } });
    await app.all(node => node.type === 'button' && textOf(node) === 'Refresh')[0].props.onClick();
    const thread = app.threadState().threads[0];
    thread.workdir = 'nested';
    app.render();
    app.all(node => node.type === 'textarea' && node.props['aria-label'] === 'Coder')[0].props.onChange({ target: { value: `Run ${command} to verify the existing tests and report the result.` } });
    app.render();
    await app.all(node => node.type === 'button' && textOf(node) === 'Send')[0].props.onClick();

    const request = app.requests.find(r => r.url === '/api/chat_tools_stream');
    const schema = request.body.tools.find(tool => tool.function.name === 'exec').function.parameters;
    assert.deepEqual(schema.required, ['command']);
    assert.deepEqual(schema.properties.cwd.enum, [root]);
    assert.equal(schema.properties.check_id, undefined);
    const work = JSON.parse(app.storage.get(`spiral-coder.work.v1.${thread.id}`));
    const receipt = work.messages.find(m => m.tool_call_id === call.id)?.content;
    assert.deepEqual(work.messages.find(m => m.tool_calls)?.tool_calls, [call]);
    const runs = app.requests.filter(r => ['/api/exec', '/api/queue_command'].includes(r.url));
    if (blocked) {
      assert.equal(runs.length, 0);
      assert.match(receipt, /^GOVERNOR BLOCKED/);
      assert.match(receipt, blocked);
    } else {
      assert.equal(runs.length, 1, receipt);
      assert.equal(runs[0].url, approval ? '/api/queue_command' : '/api/exec');
      assert.equal(runs[0].body.cwd, expectedCwd);
      assert.equal(runs[0].body.command.split('\n')[0], command);
      assert.match(receipt, approval ? /Awaiting approval/ : /^OK \(exit_code: 0\)/);
    }
  });
}
