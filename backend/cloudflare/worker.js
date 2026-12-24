import { DurableObject } from 'cloudflare:workers';
import { Parties, SOCKET_PROTOCOL } from './parties.js';

/**
 * Every party lives in the memory of this one object. A single object that never sleeps uses
 * 86,400 s × 128 MB = 11,059 GB-s a day of the 13,000 the free plan has; one per party would run
 * out with two parties going all day.
 * shortcut: all parties share one thread, split them by code once MAX_PARTIES is too few.
 */
export class PartyServer extends DurableObject {
  parties = new Parties();

  fetch(request) {
    return this.parties.handle(request, () => {
      const { 0: client, 1: server } = new WebSocketPair();
      server.accept();
      const browser = request.headers.has('Sec-WebSocket-Protocol');
      const headers = browser ? { 'Sec-WebSocket-Protocol': SOCKET_PROTOCOL } : {};
      return { socket: server, response: new Response(null, { status: 101, webSocket: client, headers }) };
    });
  }
}

export default {
  fetch(request, env) {
    return env.PARTIES.get(env.PARTIES.idFromName('wavly'), { locationHint: 'apac' }).fetch(request);
  },
};
