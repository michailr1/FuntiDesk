import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';

// Model the sender's pacing. Chromium runs the regular encrypted VP9 client.
export async function runVideoBench({ send, frame, login, connected, listen }) {
  assert.equal(login.video_ack_required, true);
  const interval = 1000 / login.option.custom_fps;
  for (let tries = 0; !connected() && tries < 200; tries++) await sleep(10);
  assert.ok(connected(), 'initial frame was not acknowledged');
  let pts = 0;
  for (const rtt of [10, 40, 80, 120]) {
    for (const limit of [1, 3]) {
      const received = [];
      let sent = 0;
      let pending = 0;
      listen(() => {
        received.push(performance.now());
        setTimeout(() => pending--, rtt / 2);
      });
      const start = performance.now();
      let next = start;
      while (performance.now() - start < 3600) {
        const now = performance.now();
        if (now >= next && pending < limit) {
          next = Math.max(now - 1, next) + interval;
          pending++;
          sent++;
          const packet = {key: true, pts: Math.round(++pts * interval), data: frame};
          setTimeout(() => send({video_frame: {vp9s: {frames: [packet]}}}), rtt / 2);
        }
        await sleep(1);
      }
      for (let tries = 0; pending && tries < 200; tries++) await sleep(10);
      assert.equal(received.length, sent, 'missing draw acknowledgement');
      assert.ok(received.length > 1);
      const fps = 1000 * (sent - 1) / (received.at(-1) - received[0]);
      console.log({rtt, limit, sent, fps: fps.toFixed(1)});
    }
  }
}
