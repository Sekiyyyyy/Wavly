import { MAX_UPCOMING, nowMs, Playback, trackOf, tracksOf } from './playback.js';

/**
 * The party server of `../main.go`, for Cloudflare: the same routes, frames and limits, described
 * in `../README.md`. Left out is what only the Go server does: counting open apps, and an invite
 * page of its own.
 */

export const SOCKET_PROTOCOL = 'wavly.v1';
const TOKEN_PROTOCOL = 'wavly.token.';
const SITE = 'https://wavly.kyverse.my.id';
/** The site at its new and its old address, and the page inside the iOS app and the first Windows app. Apps send no Origin. */
const ORIGINS = [SITE, 'https://wavly-web.vercel.app', 'http://127.0.0.1:48219'];

const HEARTBEAT_MS = 5_000;
const DISCONNECT_GRACE_MS = 45_000;
const EMPTY_PARTY_MS = 120_000;
const PARTY_MAX_AGE_MS = 12 * 60 * 60_000;
const SOCKET_IDLE_MS = 15 * 60_000;
const MAX_PARTIES = 50;
const MAX_MESSAGE = 16 * 1024;
const CREATES_PER_MINUTE = 2;
const FRAMES_PER_SECOND = 30;
const CONTROLS_PER_SECOND = 25;

class Refusal extends Error {
  constructor(status, code, message) {
    super(message);
    Object.assign(this, { status, code });
  }
}

const ALPHABET = '0123456789ABCDEFGHJKMNPQRSTUVWXYZ';
/** 33 letters: what is above the last multiple of 33 is drawn again, or some would come up more often. */
function newCode() {
  let code = '';
  while (code.length < 6) {
    const [n] = crypto.getRandomValues(new Uint8Array(1));
    if (n < 231) code += ALPHABET[n % 33];
  }
  return code;
}
/** A code as somebody typed it, with the letters it never has read as the digits they look like. */
const readCode = (raw) => raw.toUpperCase().replace(/%..|[^0-9A-Z]/g, '').replace(/[IL]/g, '1').replace(/O/g, '0');
const randomHex = (bytes) => Array.from(crypto.getRandomValues(new Uint8Array(bytes)), (b) => b.toString(16).padStart(2, '0')).join('');
/** Takes as long for a wrong token as for the right one. */
function same(a, b) {
  let differs = a.length ^ b.length;
  for (let i = 0; i < a.length; i++) differs |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return !differs;
}

/** So many a second, and no more than that at once. */
class Budget {
  #atMs = nowMs();
  constructor(perSecond) {
    this.perSecond = this.left = perSecond;
  }
  spend() {
    const now = nowMs();
    this.left = Math.min(this.perSecond, this.left + ((now - this.#atMs) / 1000) * this.perSecond);
    this.#atMs = now;
    return this.left >= 1 && !!this.left--;
  }
}

class Party {
  members = new Map();
  playback = new Playback();
  hostOnlyControl = false;
  createdAtMs = nowMs();
  emptySinceMs = nowMs();
  constructor(code, maxMembers) {
    Object.assign(this, { code, maxMembers });
  }

  /** A new member, or the one this device already is: then it has to show the token it got. */
  join(identity, token) {
    for (const m of this.members.values()) {
      if (m.deviceId !== identity.deviceId) continue;
      if (!same(m.token, token)) throw new Refusal(401, 'rejoin_denied', 'This device is already in that party. Rejoin from the app it was joined from.');
      return Object.assign(m, identity, { lastSeenMs: nowMs() });
    }
    if (this.members.size >= this.maxMembers) throw new Refusal(409, 'party_full', `This party is full (${this.maxMembers} devices).`);
    const member = {
      ...identity,
      memberId: randomHex(8),
      token: randomHex(24),
      isHost: !this.members.size,
      joinedAtMs: nowMs(),
      lastSeenMs: nowMs(),
      socket: null,
      frames: new Budget(FRAMES_PER_SECOND),
      controls: new Budget(CONTROLS_PER_SECOND),
    };
    this.members.set(member.memberId, member);
    return member;
  }
  withToken(token) {
    for (const m of this.members.values()) if (same(m.token, token)) return m;
    throw new Refusal(401, 'bad_token', 'This device is not a member of that party.');
  }
  /** Says goodbye to a member. Who joined after a host is the next one. */
  remove(member, bye) {
    this.members.delete(member.memberId);
    const [next] = this.members.values();
    if (member.isHost && next) next.isHost = true;
    if (bye) this.send(member, { type: 'bye', ...bye });
    this.drop(member);
  }
  drop(member) {
    const { socket } = member;
    member.socket = null;
    member.lastSeenMs = nowMs();
    this.noteEmpty();
    try {
      socket?.close(1000);
    } catch {
      // Gone already.
    }
  }
  noteEmpty() {
    const connected = [...this.members.values()].some((m) => m.socket);
    this.emptySinceMs = connected ? null : (this.emptySinceMs ?? nowMs());
  }

  send(member, frame) {
    try {
      member.socket?.send(typeof frame === 'string' ? frame : JSON.stringify(frame));
    } catch {
      // It closed; its close event tells the others.
    }
  }
  broadcast(frame) {
    const text = JSON.stringify(frame);
    for (const m of this.members.values()) this.send(m, text);
  }
  state = () => ({ type: 'state', playback: this.playback.wire(), serverMs: nowMs() });
  queue = () => ({ type: 'queue', queue: this.playback.queueWire(), serverMs: nowMs() });
  who = () => ({ type: 'members', members: this.memberList(), maxMembers: this.maxMembers, hostOnlyControl: this.hostOnlyControl, serverMs: nowMs() });
  memberList = () => [...this.members.values()].map(memberWire);

  wire() {
    return {
      code: this.code,
      createdAtMs: this.createdAtMs,
      maxMembers: this.maxMembers,
      hostOnlyControl: this.hostOnlyControl,
      members: this.memberList(),
      playback: this.playback.wire(),
      queue: this.playback.queueWire(),
      serverMs: nowMs(),
    };
  }
  /** What anybody with the code may know before joining. */
  preview() {
    const members = [...this.members.values()];
    return {
      code: this.code,
      hostName: members.find((m) => m.isHost)?.displayName ?? '',
      memberCount: members.length,
      maxMembers: this.maxMembers,
      isFull: members.length >= this.maxMembers,
      members: members.map(({ displayName, avatarUrl, isHost }) => ({ displayName, avatarUrl, isHost })),
    };
  }
}

const memberWire = ({ memberId, userId, displayName, avatarUrl, isHost, socket, joinedAtMs, lastSeenMs }) => ({
  memberId,
  userId,
  displayName,
  avatarUrl,
  isHost,
  connected: !!socket,
  joinedAtMs,
  lastSeenMs,
});

// ---- What the members do --------------------------------------------------------------

const hostOnly = (member, message) => {
  if (!member.isHost) throw new Refusal(403, 'host_only', message);
};
const flag = (value, code, message) => {
  if (typeof value !== 'boolean') throw new Refusal(422, code, message);
  return value;
};
const whole = (value) => (Number.isFinite(value) ? Math.trunc(value) : undefined);
const quoted = (track) => (typeof track?.title === 'string' && track.title ? `"${track.title.slice(0, 300)}"` : '');

/** Each does its thing, and returns what the others read about it. */
const MUSIC = {
  play(p, m, f) {
    p.playback.play(m, whole(f.positionMs));
    return 'Started playback';
  },
  pause(p, m, f) {
    p.playback.pause(m, whole(f.positionMs));
    return 'Paused playback';
  },
  seek(p, m, f) {
    const at = whole(f.positionMs);
    if (at === undefined) throw new Refusal(422, 'missing_position', 'seek requires positionMs');
    p.playback.seek(m, at);
    return 'Changed the playback position';
  },
  setTrack(p, m, f) {
    const track = trackOf(f.track);
    if (!track) throw new Refusal(422, 'invalid_track', 'Track must include videoId');
    p.playback.setTrack(m, track, whole(f.positionMs) ?? 0, f.isPlaying !== false, whole(f.queueIndex));
    return quoted(track) ? `Changed the song to ${quoted(track)}` : 'Changed the song';
  },
  setQueue(p, m, f) {
    const tracks = tracksOf(f.queue);
    p.playback.setQueue(m, tracks, whole(f.queueIndex) ?? -1);
    return `Replaced the queue with ${tracks.length} tracks`;
  },
  queueAdd(p, m, f) {
    const tracks = tracksOf(f.track ? [f.track] : f.tracks);
    const why = p.playback.add(m, tracks, f.playNext === true);
    if (why === 'queue_full') throw new Refusal(409, why, `Queue is full (maximum ${MAX_UPCOMING} upcoming songs).`);
    if (why) throw new Refusal(422, why, 'Could not add track to queue.');
    const first = quoted(tracks[0]) || 'a song';
    return tracks.length > 1 ? `Added ${first} and ${tracks.length - 1} more to the queue` : `Added ${first} to the queue`;
  },
  queueRemove(p, m, f) {
    const videoId = f.videoId || p.playback.queue[whole(f.index)]?.videoId;
    if (!videoId) throw new Refusal(422, 'missing_track', 'queueRemove requires videoId or index');
    if (!p.playback.remove(m, videoId)) throw new Refusal(404, 'not_found', 'Track is not in the upcoming queue');
    return 'Removed a track from the queue';
  },
  queueClear(p, m) {
    if (!p.playback.clear(m)) throw new Refusal(409, 'no_upcoming', 'No upcoming tracks to clear');
    return 'Cleared upcoming tracks';
  },
  queueMove(p, m, f) {
    const [from, to] = [whole(f.fromIndex), whole(f.toIndex)];
    if (from === undefined || to === undefined) throw new Refusal(422, 'missing_indices', 'queueMove requires fromIndex and toIndex');
    if (!p.playback.move(m, from, to, f.videoId)) throw new Refusal(422, 'invalid_move', 'Invalid queue move indices');
    return 'Reordered the upcoming queue';
  },
  next(p, m) {
    if (!p.playback.step(m, 1)) throw new Refusal(409, 'end_of_queue', 'Already at the end of the queue.');
    return 'Skipped to the next song';
  },
  previous(p, m) {
    if (!p.playback.step(m, -1)) throw new Refusal(409, 'start_of_queue', 'Already at the beginning of the queue.');
    return 'Went back to the previous song';
  },
  setAutoplay(p, m, f) {
    p.playback.setAutoplay(m, flag(f.enabled, 'invalid_autoplay', 'AutoPlay must be enabled or disabled.'));
    return 'Changed AutoPlay';
  },
};
/** These change who is in the party, or what they may do. Only the host can. */
const HOSTING = {
  setMaxMembers(p, m, f) {
    hostOnly(m, 'Only the host can change the party size.');
    const most = whole(f.maxMembers);
    if (!(most >= 2 && most <= 10)) throw new Refusal(422, 'invalid_capacity', 'Party size must be between 2 and 10.');
    if (most < p.members.size) throw new Refusal(409, 'party_too_small', 'Party size cannot be smaller than the current member count.');
    p.maxMembers = most;
    return 'Changed the party size';
  },
  setHostOnlyControl(p, m, f) {
    hostOnly(m, 'Only the host can change who controls the music.');
    p.hostOnlyControl = flag(f.enabled, 'invalid_control_policy', 'Host-only control must be enabled or disabled.');
    return 'Changed who controls the music';
  },
  kick(p, m, f) {
    hostOnly(m, 'Only the host can remove listeners.');
    const target = p.members.get(f.memberId);
    if (!f.memberId || target === m) throw new Refusal(422, 'invalid_member', 'Choose another listener to remove.');
    if (!target) throw new Refusal(404, 'not_found', 'That listener is no longer in this party.');
    p.remove(target, { reason: 'kicked', message: 'The host removed you from this party.' });
    return 'Removed a listener from the party';
  },
};

function control(party, member, frame) {
  const { action } = frame;
  const music = Object.hasOwn(MUSIC, action);
  if (!music && !Object.hasOwn(HOSTING, action)) throw new Refusal(422, 'unknown_action', `Unknown control action '${action}'`);
  // Here and not only in the apps: an old one would still move the music for everybody.
  if (music && party.hostOnlyControl) hostOnly(member, 'Only the host can control the music in this party.');
  const { queueSeq } = party.playback;
  const detail = (music ? MUSIC : HOSTING)[action](party, member, frame);
  if (party.playback.queueSeq !== queueSeq) party.broadcast(party.queue());
  party.broadcast(party.state());
  if (!music) party.broadcast(party.who());
  party.broadcast({ type: 'activity', action, by: member.displayName, detail, atMs: nowMs() });
}

function receive(party, member, frame) {
  if (!member.frames.spend()) throw new Refusal(429, 'rate_limited', 'Too many messages at once.');
  member.lastSeenMs = nowMs();
  switch (frame?.type) {
    case 'ping':
      return party.send(member, { type: 'pong', clientMs: frame.clientMs, serverMs: nowMs() });
    case 'sync':
      return party.send(member, party.state());
    case 'syncQueue':
      return party.send(member, party.queue());
    case 'control':
      if (!member.controls.spend()) throw new Refusal(429, 'rate_limited', 'Too many controls at once.');
      return control(party, member, frame);
  }
}

// ---- Requests -------------------------------------------------------------------------

const json = (data, status = 200) => Response.json(data, { status });
const bearer = (request) => /^bearer (.+)$/i.exec(request.headers.get('Authorization') ?? '')?.[1].trim() ?? '';
/** A browser cannot set headers on a WebSocket, so it offers the token as a protocol. */
const offered = (request) =>
  (request.headers.get('Sec-WebSocket-Protocol') ?? '').split(',').map((p) => p.trim()).find((p) => p.startsWith(TOKEN_PROTOCOL))?.slice(TOKEN_PROTOCOL.length) ?? '';

async function read(request) {
  let [text, size] = ['', 0];
  const decoder = new TextDecoder();
  // Never more than that in memory: all parties share it.
  for await (const chunk of request.body ?? []) {
    if ((size += chunk.length) > MAX_MESSAGE) throw new Refusal(413, 'request_too_large', 'Request body is too large.');
    text += decoder.decode(chunk, { stream: true });
  }
  try {
    return JSON.parse(text) ?? {};
  } catch {
    throw new Refusal(422, 'invalid_json', 'Malformed JSON body.');
  }
}
function identityOf(body) {
  const field = (name, most) => {
    const value = typeof body[name] === 'string' ? body[name].trim() : '';
    if (!value || value.length > most) throw new Refusal(422, 'validation_error', `${name} must be between 1 and ${most} characters`);
    return value;
  };
  const avatarUrl = (typeof body.avatarUrl === 'string' && body.avatarUrl.trim()) || null;
  if (avatarUrl && (avatarUrl.length > 1000 || !/^https?:\/\//.test(avatarUrl))) throw new Refusal(422, 'validation_error', 'avatarUrl must be an http(s) URL of at most 1000 characters');
  return { userId: field('userId', 128), deviceId: field('deviceId', 128), displayName: field('displayName', 80), avatarUrl };
}
const seat = (party, member, status) => json({ code: party.code, token: member.token, you: memberWire(member), party: party.wire() }, status);

export class Parties {
  #parties = new Map();
  /** When each address made its last parties. */
  #creates = new Map();
  #timer;

  /** `upgrade` turns the request into a WebSocket: `{ socket, response }`. */
  async handle(request, upgrade) {
    const origin = request.headers.get('Origin');
    if (origin && !ORIGINS.includes(origin)) return json({ error: 'origin_not_allowed', message: 'This site is not allowed here.' }, 403);
    let response;
    try {
      response = request.method === 'OPTIONS' ? new Response(null, { status: 204 }) : await this.#route(request, upgrade);
    } catch (e) {
      if (!(e instanceof Refusal)) throw e;
      response = json({ error: e.code, message: e.message }, e.status);
    }
    if (origin && response.status !== 101) {
      response.headers.set('Access-Control-Allow-Origin', origin);
      response.headers.set('Access-Control-Allow-Methods', 'GET, POST, OPTIONS');
      response.headers.set('Access-Control-Allow-Headers', 'Content-Type, Authorization');
      response.headers.set('Vary', 'Origin');
    }
    return response;
  }

  async #route(request, upgrade) {
    const url = new URL(request.url);
    const path = url.pathname.split('/').slice(1);
    const at = path[0] === 'invite' ? 1 : 2;
    const code = path[at];
    if (code) path[at] = ':code';
    switch (`${request.method} ${path.join('/')}`) {
      case 'GET ':
        return json({ service: 'wavly-listen-together', parties: this.#parties.size, serverMs: nowMs() });
      case 'GET healthz':
        return json({ ok: true, serverMs: nowMs() });
      case 'GET api/time':
        return json({ serverMs: nowMs() });
      case 'POST api/parties':
        return this.#create(request);
      case 'POST api/parties/:code/join': {
        const identity = identityOf(await read(request));
        const party = this.#find(code);
        return seat(party, party.join(identity, bearer(request)));
      }
      case 'GET api/parties/:code/preview':
        return json(this.#find(code).preview());
      case 'GET api/parties/:code': {
        const party = this.#find(code);
        party.withToken(bearer(request));
        return json(party.wire());
      }
      case 'POST api/parties/:code/leave': {
        const party = this.#find(code);
        party.remove(party.withToken(bearer(request)), { reason: 'left' });
        party.broadcast(party.who());
        return json({ ok: true });
      }
      case 'GET invite/:code':
        return new Response(null, { status: 302, headers: { Location: `${SITE}/invite/${code}?server=${encodeURIComponent(url.origin)}` } });
      case 'GET ws/parties/:code': {
        if (request.headers.get('Upgrade')?.toLowerCase() !== 'websocket') throw new Refusal(426, 'no_websocket', 'This address is for WebSockets.');
        const party = this.#find(code);
        const member = party.withToken(bearer(request) || offered(request));
        const { socket, response } = upgrade();
        this.#attach(party, member, socket);
        // Wavly for Windows up to 1.17.3 never looks for updates by itself. It is all that still asks
        // at this address without naming itself, and it shows what the server refuses as a notice.
        if (url.hostname.endsWith('.workers.dev') && !request.headers.has('User-Agent') && !member.told) {
          member.told = true;
          party.send(member, { type: 'error', error: 'update_available', message: 'There is a new Wavly. Open Settings and press “Check for updates”.' });
        }
        return response;
      }
    }
    throw new Refusal(404, 'not_found', 'There is nothing here.');
  }

  #find(code) {
    const party = this.#parties.get(readCode(code));
    if (!party) throw new Refusal(404, 'no_such_party', 'No party with that code.');
    return party;
  }
  async #create(request) {
    const address = request.headers.get('CF-Connecting-IP') ?? '';
    const recent = (this.#creates.get(address) ?? []).filter((at) => nowMs() - at < 60_000);
    if (recent.length >= CREATES_PER_MINUTE) throw new Refusal(429, 'create_rate_limited', 'You can create up to two parties per minute. Please try again shortly.');
    this.#creates.set(address, [...recent, nowMs()]);
    this.#timer ??= setInterval(() => this.beat(), HEARTBEAT_MS);

    const body = await read(request);
    const identity = identityOf(body);
    const most = body.maxMembers ?? 5;
    if (!Number.isInteger(most) || most < 2 || most > 10) throw new Refusal(422, 'validation_error', 'maxMembers must be between 2 and 10');
    if (this.#parties.size >= MAX_PARTIES) throw new Refusal(503, 'server_full', 'The party server is busy. Please try again in a few minutes.');
    let code;
    do code = newCode();
    while (this.#parties.has(code));
    const party = new Party(code, most);
    party.playback.autoplayEnabled = body.autoplayEnabled === true;
    this.#parties.set(code, party);
    return seat(party, party.join(identity, ''), 201);
  }

  #attach(party, member, socket) {
    // The same device again: the connection it had is dead, whether it knows or not.
    party.drop(member);
    member.socket = socket;
    party.noteEmpty();
    party.send(member, { type: 'welcome', you: memberWire(member), party: party.wire(), serverMs: nowMs() });
    party.broadcast(party.who());

    const gone = () => {
      if (member.socket !== socket) return;
      party.drop(member);
      party.broadcast(party.who());
    };
    socket.addEventListener('close', gone);
    socket.addEventListener('error', gone);
    socket.addEventListener('message', ({ data }) => {
      if (member.socket !== socket) return;
      if (typeof data !== 'string' || data.length > MAX_MESSAGE) return gone();
      try {
        receive(party, member, JSON.parse(data));
      } catch (e) {
        if (e instanceof SyntaxError) return gone();
        if (!(e instanceof Refusal)) throw e;
        party.send(member, { type: 'error', error: e.code, message: e.message });
      }
    });
  }

  /** Every few seconds: tells each party again where it is, and lets go of who and what is over. */
  beat() {
    const now = nowMs();
    for (const [code, party] of this.#parties) {
      const late = [...party.members.values()].filter((m) => now - m.lastSeenMs > (m.socket ? SOCKET_IDLE_MS : DISCONNECT_GRACE_MS));
      for (const m of late) m.socket ? party.drop(m) : party.remove(m);
      const over = now - party.createdAtMs > PARTY_MAX_AGE_MS || (party.emptySinceMs !== null && now - party.emptySinceMs > EMPTY_PARTY_MS);
      if (over) {
        this.#parties.delete(code);
        for (const m of party.members.values()) party.drop(m);
        continue;
      }
      party.broadcast(party.state());
      if (late.length) party.broadcast(party.who());
    }
    for (const [address, at] of this.#creates) if (now - at.at(-1) >= 60_000) this.#creates.delete(address);
    // Without a timer Cloudflare may let the object go, and stops counting its time.
    if (!this.#parties.size && !this.#creates.size) this.#timer = clearInterval(this.#timer);
  }
}
