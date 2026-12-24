/** What a party plays and its queue: `PlaybackState` of `../party/party.go`, rule for rule. */

export const PLAY_LEAD_MS = 350;
export const MAX_UPCOMING = 25;

/** Milliseconds since 1970 that never step back, whatever happens to the clock of the machine. */
let latest = 0;
export const nowMs = () => (latest = Math.max(latest, Date.now()));

const string = (value, most) => (typeof value === 'string' ? value.slice(0, most) : '');

export function trackOf(raw) {
  const videoId = string(raw?.videoId, 128);
  if (!videoId) return null;
  const track = { videoId, title: string(raw.title, 300), artist: string(raw.artist, 300), fromAutoplay: raw.fromAutoplay === true };
  const thumbnailUrl = string(raw.thumbnailUrl, 1000);
  if (thumbnailUrl) track.thumbnailUrl = thumbnailUrl;
  if (Number.isFinite(raw.durationMs) && raw.durationMs > 0) track.durationMs = Math.trunc(raw.durationMs);
  return track;
}
export const tracksOf = (raw) => (Array.isArray(raw) ? raw.map(trackOf).filter(Boolean) : []);

/**
 * Where videoId is, closest to `around`: the slot after it, the one before it, then the nearest
 * copy. A queue can hold one song twice, once played and once to come.
 */
function nearestIndexOf(queue, videoId, around) {
  if (queue[around + 1]?.videoId === videoId) return around + 1;
  if (queue[around - 1]?.videoId === videoId) return around - 1;
  let best = -1;
  let bestDistance = Infinity;
  queue.forEach((item, i) => {
    // Behind costs a little more than ahead.
    const distance = i < around ? (around - i) * 2 + 1 : i - around;
    if (item.videoId === videoId && distance < bestDistance) [best, bestDistance] = [i, distance];
  });
  return best;
}

export class Playback {
  track = null;
  queue = [];
  queueIndex = -1;
  isPlaying = false;
  positionMs = 0;
  anchorMs = nowMs();
  seq = 0;
  queueSeq = 0;
  updatedBy = null;
  updatedAtMs = nowMs();
  startedBy = null;
  startedByName = null;
  autoplayEnabled = false;

  positionAt(serverMs) {
    if (!this.isPlaying) return this.positionMs;
    const position = this.positionMs + Math.max(0, serverMs - this.anchorMs);
    return this.track?.durationMs ? Math.min(position, this.track.durationMs) : position;
  }
  #touch(member) {
    this.updatedBy = member.memberId;
    this.updatedAtMs = nowMs();
  }
  /** From `positionMs` on, a moment from now if it plays, so that everybody starts together. */
  #anchor(member, positionMs) {
    this.positionMs = Math.max(0, positionMs);
    this.anchorMs = nowMs() + (this.isPlaying ? PLAY_LEAD_MS : 0);
    this.seq++;
    this.#touch(member);
  }
  #requeue(member, queue) {
    this.queue = queue;
    this.queueSeq++;
    this.#touch(member);
  }

  play(member, positionMs = this.positionAt(nowMs())) {
    this.isPlaying = true;
    this.#anchor(member, positionMs);
  }
  pause(member, positionMs = this.positionAt(nowMs())) {
    this.isPlaying = false;
    this.#anchor(member, positionMs);
  }
  seek(member, positionMs) {
    this.#anchor(member, positionMs);
  }
  setTrack(member, track, positionMs, isPlaying, queueIndex) {
    this.track = track;
    this.isPlaying = isPlaying;
    this.queueIndex =
      this.queue[queueIndex]?.videoId === track.videoId ? queueIndex : nearestIndexOf(this.queue, track.videoId, this.queueIndex);
    this.startedBy = member.memberId;
    this.startedByName = member.displayName;
    this.#anchor(member, positionMs);
  }
  step(member, delta) {
    const target = this.queueIndex + delta;
    const track = this.queue[target];
    if (track) this.setTrack(member, track, 0, true, target);
    return !!track;
  }

  setQueue(member, queue, queueIndex) {
    // The sender's index counts while it names the song that plays. The first copy from the top may
    // be one that was played before.
    if (this.track && queue[queueIndex]?.videoId !== this.track.videoId) queueIndex = nearestIndexOf(queue, this.track.videoId, queueIndex);
    this.queueIndex = queue[queueIndex] ? queueIndex : -1;
    this.#requeue(member, queue.slice(0, Math.max(this.queueIndex, 0) + 1 + MAX_UPCOMING));
  }
  /** Returns why nothing was added, or nothing. */
  add(member, tracks, playNext) {
    const free = MAX_UPCOMING - (this.queue.length - 1 - this.queueIndex);
    if (free <= 0) return 'queue_full';
    if (!tracks.length) return 'no_tracks';
    // Two devices may both supply AutoPlay for a moment. What somebody queued by hand may be there twice.
    const waiting = new Set(this.queue.slice(this.queueIndex + 1).map((t) => t.videoId));
    const fresh = tracks.filter((t) => !t.fromAutoplay || (!waiting.has(t.videoId) && waiting.add(t.videoId))).slice(0, free);
    if (!fresh.length) return;
    const at = playNext && this.queueIndex >= 0 ? this.queueIndex + 1 : this.queue.length;
    this.#requeue(member, this.queue.toSpliced(at, 0, ...fresh));
  }
  remove(member, videoId) {
    const at = this.queue.findIndex((t) => t.videoId === videoId);
    if (at < 0 || at === this.queueIndex) return false;
    if (this.queueIndex > at) this.queueIndex--;
    this.#requeue(member, this.queue.toSpliced(at, 1));
    return true;
  }
  clear(member) {
    if (this.queue.length <= this.queueIndex + 1) return false;
    this.#requeue(member, this.queue.slice(0, this.queueIndex + 1));
    return true;
  }
  move(member, from, to, videoId) {
    if (videoId) from = this.queue.findIndex((t) => t.videoId === videoId);
    if (!this.queue[from] || !this.queue[to] || from <= this.queueIndex || to <= this.queueIndex) return false;
    if (from !== to) this.#requeue(member, this.queue.toSpliced(from, 1).toSpliced(to, 0, this.queue[from]));
    return true;
  }
  setAutoplay(member, enabled) {
    if (this.autoplayEnabled === enabled) return;
    this.autoplayEnabled = enabled;
    this.#touch(member);
  }

  wire() {
    const { queue, ...rest } = this;
    return { ...rest, queueLength: queue.length, effectivePositionMs: this.positionAt(nowMs()) };
  }
  queueWire() {
    return { seq: this.queueSeq, index: this.queueIndex, items: this.queue };
  }
}
