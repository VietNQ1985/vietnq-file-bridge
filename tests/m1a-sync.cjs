// Run the shipped M1A sync functions in a VM, without Chrome, ERP writes or OCR.
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const source = fs.readFileSync(process.argv[2] || path.join(__dirname, '../extension/m1a_dkkn.js'), 'utf8');
const settle = () => new Promise(resolve => setImmediate(resolve));
const reply = (body = { ok: true }, status = 200) => ({ ok: status >= 200 && status < 300, json: async () => body });

function scenario(commandResponses = [], stateResponses = []) {
  let now = 100000, timerId = 0;
  const timers = new Map(), calls = [], commands = [], modals = new Map();
  const context = vm.createContext({ AbortController, console,
    Date: class extends Date { static now() { return now; } },
    document: { readyState: 'loading', hidden: false, addEventListener() {},
      getElementById: id => modals.get(id) || null, querySelectorAll: () => [] },
    setTimeout(fn, delay) { const id = ++timerId; timers.set(id, { fn, at: now + delay }); return id; },
    clearTimeout: id => timers.delete(id),
    fetch(url, options) {
      calls.push({ url, options });
      const responses = url.endsWith('/command') ? commandResponses : stateResponses;
      const action = responses.shift();
      return action ? action(options) : Promise.resolve(reply({ ok: true, hasCommand: false }));
    }
  });
  context.window = context;
  const marker = "  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });";
  assert(source.includes(marker), 'Test must load the actual extension bootstrap');
  vm.runInContext(source.replace(marker, `
    // Substitute only ERP contexts and command execution, keeping sync code intact.
    m1aContext = () => global.__m1aContext || null;
    dkknPageContext = () => global.__dkknContext || null;
    executeScreen2Command = command => global.__execute(command);
    global.__testSync = { poll: pollScreen2Commands, push: pushM1aStateToBridge };
  ` + marker), context);
  context.__execute = async command => { commands.push(command); };
  return { calls, commands, timers,
    poll: () => context.__testSync.poll(), push: force => context.__testSync.push(force),
    m1a: (value, hidden = false) => context.__m1aContext = value ? { root: { hidden, offsetWidth: 500 } } : null,
    dkkn: (value, hidden = false) => context.__dkknContext = value ? { root: { hidden, offsetWidth: 500 } } : null,
    busy: value => value ? modals.set('arito-m1a-m7k-modal', { dataset: { aritoBusy: '1' } }) : modals.clear(),
    execute: fn => context.__execute = fn,
    async advance(ms) {
      now += ms;
      for (const [id, timer] of [...timers]) if (timer.at <= now) { timers.delete(id); timer.fn(); }
      await settle();
    }
  };
}

(async () => {
  const unrelated = scenario();
  for (let n = 0; n < 20; n++) { await unrelated.poll(); await unrelated.advance(650); }
  assert.equal(unrelated.calls.length, 0, 'Results-entry and unrelated tabs must not consume M1A commands');
  for (const kind of ['m1a', 'dkkn']) {
    const hidden = scenario(); hidden[kind](true, true); await hidden.poll();
    assert.equal(hidden.calls.length, 0, 'Old hidden ERP forms must not cause unrelated-page polling');
  }
  for (const kind of ['m1a', 'dkkn', 'busy']) {
    const relevant = scenario(); relevant[kind](true); await relevant.poll();
    assert.equal(relevant.calls.length, 1, `${kind} context must still receive commands`);
    assert.equal(relevant.calls[0].options.cache, 'no-store');
    assert.equal(relevant.timers.size, 0, 'Successful requests must clear their deadlines');
  }

  let lateCommand;
  const stalled = scenario([() => new Promise(resolve => lateCommand = resolve)]);
  stalled.m1a(true);
  const waiting = stalled.poll();
  for (let n = 0; n < 100; n++) await stalled.poll();
  assert.equal(stalled.calls.length, 1, 'Never create overlapping command polls');
  await stalled.advance(3001); await waiting;
  assert(stalled.calls[0].options.signal.aborted, 'A stalled command request must abort after three seconds');
  await stalled.poll(); assert.equal(stalled.calls.length, 1, 'An offline bridge must back off');
  await stalled.advance(3000); await stalled.poll(); assert.equal(stalled.calls.length, 2, 'Polling must recover after a timeout');
  lateCommand(reply({ ok: true, hasCommand: true, command: { action: 'obsolete' } })); await settle();
  assert.equal(stalled.commands.length, 0, 'Ignore commands from an expired request');

  const bodyStall = scenario([() => Promise.resolve({ ok: true, json: () => new Promise(() => {}) })]);
  bodyStall.dkkn(true); const bodyWaiting = bodyStall.poll();
  await bodyStall.advance(3001); await bodyWaiting;
  assert(bodyStall.calls[0].options.signal.aborted, 'The deadline must also cover reading the response body');

  for (const failure of [() => Promise.reject(Error('offline')), () => Promise.resolve(reply({}, 503)), () => Promise.resolve(reply({ ok: false }))]) {
    const failed = scenario([failure]); failed.m1a(true); await failed.poll();
    await failed.poll(); assert.equal(failed.calls.length, 1);
    await failed.advance(3000); await failed.poll(); assert.equal(failed.calls.length, 2);
  }
  const offline = scenario(Array.from({ length: 10 }, () => () => Promise.reject(Error('offline'))));
  offline.m1a(true);
  for (const delay of [3000, 6000, 12000, 24000, 30000, 30000]) {
    const before = offline.calls.length; await offline.poll();
    await offline.advance(delay - 1); await offline.poll();
    assert.equal(offline.calls.length, before + 1, 'Exponential retry delay must prevent request floods');
    await offline.advance(1);
  }

  const stop = scenario([
    () => Promise.resolve(reply({ ok: true, hasCommand: true, command: { action: 'm1a_run' } })),
    () => Promise.resolve(reply({ ok: true, hasCommand: true, command: { action: 'stop' } }))
  ]);
  stop.m1a(true);
  stop.execute(command => { stop.commands.push(command); return command.action === 'm1a_run' ? new Promise(() => {}) : Promise.resolve(); });
  await stop.poll(); await stop.advance(650); await stop.poll();
  assert.deepEqual(stop.commands.map(command => command.action), ['m1a_run', 'stop'], 'Long OCR must not block receiving Stop');

  for (const failure of [() => Promise.reject(Error('offline')), () => Promise.resolve(reply({}, 503)), () => Promise.resolve(reply({ ok: false }))]) {
    const state = scenario([], [failure]);
    await state.push(false); await state.push(false); await state.push(false);
    assert.equal(state.calls.length, 2, 'Retry unchanged state after failure and stop after successful ACK');
    const forced = scenario([], [() => Promise.resolve(reply()), failure]);
    await forced.push(false); await forced.push(true); await forced.push(false); await forced.push(false);
    assert.equal(forced.calls.length, 3, 'A failed forced refresh must also retry the unchanged state');
  }
  let lateState;
  const state = scenario([], [() => new Promise(resolve => lateState = resolve), () => Promise.reject(Error('offline'))]);
  const stateWaiting = state.push(false);
  await state.push(false); assert.equal(state.calls.length, 1, 'State publication must also be single flight');
  await state.advance(3001); await stateWaiting;
  assert(state.calls[0].options.signal.aborted);
  await state.push(false); assert.equal(state.calls.length, 2, 'Timeout must release state publication');
  lateState(reply()); await settle();
  await state.push(false); assert.equal(state.calls.length, 3, 'Late ACK must not suppress retry after the newer state failed');
  await state.push(false); assert.equal(state.calls.length, 3);

  console.log('PASS M1A sync: unrelated-page gating, one active poll, deadline including body, late reply, backoff, Stop during OCR, state ACK and retry; no ERP writes');
})().catch(error => { console.error(error); process.exitCode = 1; });
