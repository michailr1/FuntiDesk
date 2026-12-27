// Count encoded VP9 payload and successful canvas draws, excluding transport overhead.
export class VideoStats {
  started = performance.now();
  firstFrameMs = null;
  rttMs = null;
  peakQueue = 0;
  bytes = 0;
  draws = 0;
  drawn(now) {
    this.firstFrameMs ??= Math.round(now - this.started);
    this.draws++;
  }
  sample(now) {
    const elapsed = now - this.since;
    this.since = now;
    const { bytes, draws, peakQueue } = this;
    this.peakQueue = 0;
    this.bytes = this.draws = 0;
    if (!(elapsed > 0)) return null;
    return { peakQueue, fps: draws * 1000 / elapsed, mbps: bytes * 8 / (1000 * elapsed) };
  }
}
