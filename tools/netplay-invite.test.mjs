import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import vm from 'node:vm';

const source = await fs.readFile(new URL('../web/netplay.js', import.meta.url), 'utf8');
const room = '1234567890abcdef12345678';
async function fixture(clipboard = { readText: async () => room }, configure = () => {}) {
  const imports = { env: {} }, sockets = [], timers = new Map(), events = {};
  let nextTimer = 0;
  class Socket {
    static OPEN = 1;
    readyState = 1;
    sent = [];
    constructor() { sockets.push(this); }
    send(value) { this.sent.push(JSON.parse(value)); }
    close() { this.readyState = 3; }
  }
  class Peer {
    createDataChannel() { return { readyState: 'connecting', close() {} }; }
    close() {}
  }
  const memory = new WebAssembly.Memory({ initial: 2 });
  let parses = 0;
  const context = {
    TextEncoder, TextDecoder, URLSearchParams, Uint8Array, Promise,
    JSON: { stringify: JSON.stringify, parse: value => { parses++; return JSON.parse(value); } },
    wasm_memory: memory, location: { search: '', protocol: 'http:', host: 'localhost' },
    navigator: { clipboard }, WebSocket: Socket, RTCPeerConnection: Peer,
    document: { addEventListener: (name, callback) => { events[name] = callback; } },
    setTimeout: (callback, milliseconds) => { const id = ++nextTimer; timers.set(id, { callback, milliseconds }); return id; },
    clearTimeout: id => timers.delete(id),
    miniquad_add_plugin: plugin => plugin.register_plugin(imports),
  };
  context.window = context;
  configure(context);
  vm.runInNewContext(source, context);
  const write = value => { const bytes = new TextEncoder().encode(value); new Uint8Array(memory.buffer).set(bytes); return bytes.length; };
  const readInvite = () => {
    const length = imports.env.cf_net_invite(1024, 512);
    return new TextDecoder().decode(new Uint8Array(memory.buffer, 1024, length));
  };
  const next = () => {
    const length = imports.env.cf_net_read(2048, 4096);
    return length > 0 ? JSON.parse(new TextDecoder().decode(new Uint8Array(memory.buffer, 2048, length))) : null;
  };
  const message = async value => {
    sockets[0].onmessage({ data: JSON.stringify(value) });
    await new Promise(resolve => setImmediate(resolve));
  };
  const start = async role => {
    write('0'.repeat(128));
    imports.env.cf_net_start(0, 0, 0, 64);
    sockets[0].onopen();
    await message({ type: 'welcome', version: 2, room, role, remaining_secs: 600, ice_servers: [], relay_allowed: false });
    return next();
  };
  return { imports: imports.env, sockets, timers, events, readInvite, next, message, start, write, context,
    status: () => context.creatorFighterOnline, parses: () => parses };
}

test('diagnostics parse lazily and retain the latest snapshot when WASM memory is reused', async () => {
  const f = await fixture();
  assert.equal(f.status(), undefined);
  f.imports.cf_online_status(0, f.write('{"tick":1}'));
  f.imports.cf_online_status(0, f.write('{"tick":2}'));
  f.write('overwritten');
  assert.equal(f.parses(), 0);
  const second = f.status();
  assert.equal(second.tick, 2);
  assert.equal(f.status(), second);
  assert.equal(f.parses(), 1);
  f.imports.cf_online_status(0, f.write('{"tick":3}'));
  assert.equal(f.status().tick, 3);
  assert.equal(second.tick, 2);
});

test('diagnostic observers installed before or after boot receive every snapshot', async () => {
  for (const beforeBoot of [true, false]) {
    const ticks = [];
    const observe = context => Object.defineProperty(context, 'creatorFighterOnline', {
      configurable: false, set: value => ticks.push(value.tick),
    });
    const f = await fixture(undefined, beforeBoot ? observe : undefined);
    if (!beforeBoot) observe(f.context);
    f.imports.cf_online_status(0, f.write('{"tick":1}'));
    f.imports.cf_online_status(0, f.write('{"tick":2}'));
    assert.deepEqual(ticks, [1, 2]);
  }
});

test('paste button and normal paste keep invite links in the existing window', async () => {
  const link = `https://game.example/?room=${room}`;
  const f = await fixture({ readText: async () => link });
  f.imports.cf_net_paste();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(f.readInvite(), link);
  assert.equal(f.readInvite(), '');
  f.events.paste({ clipboardData: { getData: () => room } });
  assert.equal(f.readInvite(), room);
});

test('clipboard permission denial and unavailable clipboard leave Ctrl+V usable', async () => {
  for (const clipboard of [null, {}, { readText: async () => { throw new Error('denied'); } }]) {
    const f = await fixture(clipboard);
    f.imports.cf_net_paste();
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(f.readInvite(), '');
    f.events.paste({ clipboardData: { getData: () => room } });
    assert.equal(f.readInvite(), room);
  }
});

test('host extension refreshes browser timer and reports authoritative remaining time', async () => {
  const f = await fixture();
  assert.equal((await f.start('host')).room, room);
  f.imports.cf_net_extend();
  assert.equal(f.sockets[0].sent.at(-1).type, 'extend');
  await f.message({ type: 'extended', remaining_secs: 1200 });
  assert.equal(f.next().remaining_secs, 1200);
  assert.equal([...f.timers.values()].at(-1).milliseconds, 1201000);
  assert.equal(f.timers.size, 1);
  await f.message({ type: 'complete' });
  assert.equal(f.next().type, 'connected');
  assert.equal(f.timers.size, 0);
  const count = f.sockets[0].sent.length;
  f.imports.cf_net_extend();
  assert.equal(f.sockets[0].sent.length, count);
});

test('guest cannot extend and invalid extension response fails closed', async () => {
  const f = await fixture();
  await f.start('guest');
  const count = f.sockets[0].sent.length;
  f.imports.cf_net_extend();
  assert.equal(f.sockets[0].sent.length, count);
  await f.message({ type: 'extended', remaining_secs: 1200 });
  assert.match(f.next().message, /Invalid invite extension/);
  const host = await fixture();
  await host.start('host');
  await host.message({ type: 'extended', remaining_secs: 1201 });
  assert.match(host.next().message, /Invalid invite extension/);
});
