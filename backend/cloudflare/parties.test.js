// node --test
import assert from 'node:assert/strict';
import { beforeEach, mock, test } from 'node:test';
import { Parties } from './parties.js';

const song = (videoId, more) => ({ videoId, title: `Song ${videoId}`, artist: 'A', durationMs: 200_000, ...more });
const who = (name) => ({ userId: name, deviceId: `device-${name}`, displayName: name });

let server;
// The server's clock never steps back, so each test starts an hour after the one before.
let start = Date.now();
beforeEach(() => {
  mock.timers.reset();
  mock.timers.enable({ apis: ['Date', 'setInterval'], now: (start += 3_600_000) });
  server = new Parties();
});

async function call(method, path, { body, token, headers = {} } = {}) {
  if (token) headers.Authorization = `Bearer ${token}`;
  const response = await server.handle(new Request(`https://party.test${path}`, { method, headers, body: body && (typeof body === 'string' ? body : JSON.stringify(body)) }));
  return { status: response.status, headers: response.headers, body: response.status === 204 || response.status === 302 ? null : await response.json() };
}
class Socket extends EventTarget {
  frames = [];
  closed = false;
  send(text) {
    this.frames.push(JSON.parse(text));
  }
  close() {
    this.closed = true;
  }
  say(frame) {
    this.dispatchEvent(new MessageEvent('message', { data: typeof frame === 'string' ? frame : JSON.stringify(frame) }));
  }
  act(action, more) {
    this.say({ type: 'control', action, ...more });
  }
  last = (type) => this.frames.findLast((f) => f.type === type);
}
async function connect(seat, headers = { Authorization: `Bearer ${seat.token}` }, host = 'party.test') {
  const socket = new Socket();
  const response = await server.handle(new Request(`https://${host}/ws/parties/${seat.code}`, { headers: { Upgrade: 'websocket', ...headers } }), () => ({ socket, response: new Response() }));
  return { socket, status: response.status };
}
async function party(...names) {
  const [host] = names;
  const seats = [(await call('POST', '/api/parties', { body: who(host) })).body];
  for (const name of names.slice(1)) seats.push((await call('POST', `/api/parties/${seats[0].code}/join`, { body: who(name) })).body);
  const sockets = [];
  for (const seat of seats) sockets.push((await connect(seat)).socket);
  return { seats, sockets };
}

test('a party is made, found under a mistyped code, joined and left', async () => {
  const made = await call('POST', '/api/parties', { body: { ...who('Ana'), autoplayEnabled: true } });
  assert.equal(made.status, 201);
  const { code, token, you, party } = made.body;
  assert.match(code, /^[0-9A-HJKMNP-Z]{6}$/);
  assert.deepEqual([you.isHost, party.playback.autoplayEnabled, party.playback.queueIndex, party.maxMembers], [true, true, -1, 5]);
  assert.equal('token' in party.members[0], false);

  const typed = `%20${code.slice(0, 3).toLowerCase()}-${code.slice(3)}`.replaceAll('0', 'O').replaceAll('1', 'l');
  const seen = await call('GET', `/api/parties/${typed}/preview`);
  assert.deepEqual([seen.body.hostName, seen.body.memberCount, seen.body.isFull], ['Ana', 1, false]);
  assert.equal(JSON.stringify(seen.body).includes(you.memberId), false);

  const joined = await call('POST', `/api/parties/${code}/join`, { body: who('Budi') });
  assert.equal(joined.body.you.isHost, false);
  assert.equal((await call('POST', `/api/parties/${code}/join`, { body: who('Budi') })).body.error, 'rejoin_denied');
  assert.equal((await call('POST', `/api/parties/${code}/join`, { body: who('Budi'), token: joined.body.token })).body.token, joined.body.token);
  assert.equal((await call('GET', `/api/parties/${code}`)).status, 401);

  assert.equal((await call('POST', `/api/parties/${code}/leave`, { token })).status, 200);
  const left = await call('GET', `/api/parties/${code}`, { token: joined.body.token });
  assert.deepEqual(left.body.members.map((m) => [m.displayName, m.isHost]), [['Budi', true]]);
  assert.equal((await call('GET', '/api/parties/ZZZZZZ/preview')).status, 404);
});

test('what is not allowed is refused', async () => {
  const post = (body, headers) => call('POST', '/api/parties', { body, headers });
  const from = (n) => ({ 'CF-Connecting-IP': `198.51.100.${n}` });
  assert.equal((await post('{', from(1))).status, 422);
  assert.equal((await post({ ...who('A'), displayName: ' ' }, from(1))).status, 422);
  assert.equal((await post(who('A'), from(1))).body.error, 'create_rate_limited');
  assert.equal((await post(who('A'), from(2))).status, 201);
  assert.equal((await post({ ...who('A'), title: 'x'.repeat(17_000) }, from(3))).status, 413);
  assert.equal((await post({ ...who('A'), avatarUrl: 'javascript:1' }, from(3))).status, 422);
  mock.timers.tick(60_000);
  assert.equal((await post(who('A'), from(1))).status, 201);

  assert.equal((await call('OPTIONS', '/api/parties', { headers: { Origin: 'https://evil.example' } })).status, 403);
  const site = await call('OPTIONS', '/api/parties', { headers: { Origin: 'https://wavly.kyverse.my.id' } });
  assert.deepEqual([site.status, site.headers.get('Access-Control-Allow-Origin')], [204, 'https://wavly.kyverse.my.id']);
  assert.equal((await call('GET', '/invite/ABC123')).headers.get('Location'), 'https://wavly.kyverse.my.id/invite/ABC123?server=https%3A%2F%2Fparty.test');
});

test('a full party takes nobody else until its host makes room', async () => {
  const { seats, sockets } = await party('A', 'B', 'C', 'D', 'E');
  const join = () => call('POST', `/api/parties/${seats[0].code}/join`, { body: who('F') });
  assert.equal((await join()).status, 409);
  sockets[1].act('setMaxMembers', { maxMembers: 6 });
  assert.equal(sockets[1].last('error').error, 'host_only');
  sockets[0].act('setMaxMembers', { maxMembers: 6 });
  assert.equal(sockets[1].last('members').maxMembers, 6);
  assert.equal((await join()).status, 200);
});

test('everybody hears the same song from the same moment on', async () => {
  const { seats, sockets } = await party('A', 'B');
  const [a, b] = sockets;
  assert.equal(b.last('welcome').you.memberId, seats[1].you.memberId);
  assert.deepEqual(a.last('members').members.map((m) => m.connected), [true, true]);

  a.act('setQueue', { queue: [song('x'), song('y'), song('x'), song('z')], queueIndex: 2 });
  a.act('setTrack', { track: song('x'), queueIndex: 2, positionMs: 1000.7 });
  let { playback, serverMs } = b.last('state');
  assert.deepEqual([playback.queueIndex, playback.positionMs, playback.anchorMs - serverMs, playback.effectivePositionMs], [2, 1000, 350, 1000]);
  assert.equal(b.last('activity').detail, 'Changed the song to "Song x"');

  mock.timers.tick(5_000);
  assert.equal(b.last('state').playback.effectivePositionMs, 1000 + 5000 - 350);
  b.act('pause');
  mock.timers.tick(60_000);
  assert.deepEqual([a.last('state').playback.isPlaying, a.last('state').playback.positionMs], [false, 5650]);

  b.act('next');
  assert.deepEqual([a.last('state').playback.track.videoId, a.last('state').playback.startedByName], ['z', 'B']);
  b.act('next');
  assert.equal(b.last('error').error, 'end_of_queue');
  b.say({ type: 'ping', clientMs: 7 });
  assert.equal(b.last('pong').clientMs, 7);
});

test('the queue holds 25 songs to come, and AutoPlay adds none twice', async () => {
  const { sockets } = await party('A');
  const [a] = sockets;
  const items = () => a.last('queue').queue.items.map((t) => t.videoId).join('');
  a.act('setQueue', { queue: [...'abcd'].map((v) => song(v)), queueIndex: 1 });
  a.act('queueAdd', { track: song('n'), playNext: true });
  assert.equal(items(), 'abncd');
  a.act('queueAdd', { tracks: [song('c', { fromAutoplay: true }), song('e', { fromAutoplay: true }), song('e', { fromAutoplay: true }), song('c')] });
  assert.equal(items(), 'abncdec');
  a.act('queueMove', { fromIndex: 2, toIndex: 4 });
  assert.equal(items(), 'abcdnec');
  a.act('queueMove', { fromIndex: 0, toIndex: 4 });
  assert.equal(a.last('error').error, 'invalid_move');
  a.act('queueRemove', { videoId: 'a' });
  assert.deepEqual([items(), a.last('queue').queue.index], ['bcdnec', 0]);
  a.act('queueAdd', { tracks: Array.from({ length: 40 }, (_, i) => song(`s${i}`)) });
  assert.equal(a.last('queue').queue.items.length, 26);
  a.act('queueAdd', { track: song('q') });
  assert.equal(a.last('error').error, 'queue_full');
  a.act('queueClear');
  assert.equal(items(), 'b');
});

test('only the host moves the music once they say so, and removes who they like', async () => {
  const { seats, sockets } = await party('A', 'B');
  const [a, b] = sockets;
  a.act('setHostOnlyControl', { enabled: true });
  assert.equal(b.last('members').hostOnlyControl, true);
  b.act('play');
  assert.equal(b.last('error').error, 'host_only');
  b.act('toString');
  assert.equal(b.last('error').error, 'unknown_action');
  b.act('kick', { memberId: seats[0].you.memberId });
  assert.equal(b.last('error').error, 'host_only');
  a.act('kick', { memberId: seats[1].you.memberId });
  assert.deepEqual([b.last('bye').reason, b.closed, a.last('members').members.length], ['kicked', true, 1]);
  const before = a.frames.length;
  b.act('play');
  assert.equal(a.frames.length, before);
  assert.equal((await connect(seats[1])).status, 401);
});

test('a lost connection keeps its place for 45 seconds, and a party goes when all are gone', async () => {
  const { seats, sockets } = await party('A', 'B');
  const [a, b] = sockets;
  b.dispatchEvent(new Event('close'));
  assert.deepEqual(a.last('members').members.map((m) => m.connected), [true, false]);
  mock.timers.tick(30_000);
  const again = await connect(seats[1], { 'Sec-WebSocket-Protocol': `wavly.v1, wavly.token.${seats[1].token}` });
  const newer = await connect(seats[1]);
  assert.deepEqual([again.socket.closed, a.last('members').members.map((m) => m.connected)], [true, [true, true]]);
  // The close of the older connection says nothing about the newer one.
  again.socket.dispatchEvent(new Event('close'));
  assert.equal(a.last('members').members[1].connected, true);

  a.dispatchEvent(new Event('close'));
  mock.timers.tick(50_000);
  assert.deepEqual(newer.socket.last('members').members.map((m) => [m.displayName, m.isHost]), [['B', true]]);
  newer.socket.say('not json');
  assert.equal(newer.socket.closed, true);
  mock.timers.tick(125_000);
  assert.equal((await call('GET', '/')).body.parties, 0);
});

test('only a Wavly that cannot find updates by itself is told of one, once', async () => {
  const seat = (await call('POST', '/api/parties', { body: who('A') })).body;
  const told = async (host, more) => (await connect(seat, { Authorization: `Bearer ${seat.token}`, ...more }, host)).socket.last('error')?.error;
  assert.equal(await told('party.test'), undefined);
  assert.equal(await told('wavly-party.x.workers.dev', { 'User-Agent': 'okhttp' }), undefined);
  assert.equal(await told('wavly-party.x.workers.dev'), 'update_available');
  assert.equal(await told('wavly-party.x.workers.dev'), undefined);
});

test('nobody floods a party', async () => {
  const { sockets } = await party('A');
  for (let i = 0; i < 31; i++) sockets[0].say({ type: 'ping', clientMs: i });
  assert.deepEqual([sockets[0].last('error').error, sockets[0].last('pong').clientMs], ['rate_limited', 29]);
  mock.timers.tick(1000);
  sockets[0].say({ type: 'ping', clientMs: 99 });
  assert.equal(sockets[0].last('pong').clientMs, 99);
});
