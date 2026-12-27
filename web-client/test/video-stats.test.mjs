import test from 'node:test';
import assert from 'node:assert/strict';
import { VideoStats } from '../src/video-stats.js';

test('measures elapsed time and resets idle windows', () => {
  const meter = new VideoStats();
  assert.equal(meter.sample(0), null);
  meter.bytes += 250000;
  meter.draws += 60;
  assert.deepEqual(meter.sample(2000), { peakQueue: 0, fps: 30, mbps: 1 });
  assert.deepEqual(meter.sample(3000), { peakQueue: 0, fps: 0, mbps: 0 });
});

test('counts video independently from draws, isolated per session', () => {
  const a = new VideoStats(), b = new VideoStats();
  a.sample(5); b.sample(5);
  a.bytes += 62500;
  b.draws++;
  assert.deepEqual(a.sample(505), { peakQueue: 0, fps: 0, mbps: 1 });
  assert.deepEqual(b.sample(505), { peakQueue: 0, fps: 2, mbps: 0 });
  assert.equal(b.sample(505), null);
});

test('first draw is session-wide, queue peak is per interval', () => {
  const meter = new VideoStats();
  meter.started = 100;
  meter.sample(100);
  meter.drawn(212);
  meter.drawn(251);
  meter.peakQueue = 3;
  assert.equal(meter.firstFrameMs, 112);
  assert.equal(meter.sample(1100).peakQueue, 3);
  assert.equal(meter.sample(2100).peakQueue, 0);
  assert.equal(new VideoStats().firstFrameMs, null);
});
