// Count encoded VP9 payload and successful canvas draws, excluding transport overhead.
export class VideoStats {
  bytes = 0;
  draws = 0;
  sample(now) {
    const elapsed = now - this.since;
    this.since = now;
    const { bytes, draws } = this;
    this.bytes = this.draws = 0;
    if (!(elapsed > 0)) return null;
    return { fps: draws * 1000 / elapsed, mbps: bytes * 8 / (1000 * elapsed) };
  }
}
