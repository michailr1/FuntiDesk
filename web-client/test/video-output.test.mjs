import test from 'node:test';
import assert from 'node:assert/strict';
import { Session } from '../src/session.js';

function setup() {
  const events = [];
  const canvas = {
    width: 32, height: 32,
    getContext: () => ({drawImage: frame => events.push(frame.id), clearRect() {}}),
  };
  const session = new Session(canvas, () => {});
  session.socket = { send: message => {
    assert.equal(message.misc.video_received, true);
    events.push('ack');
  }};
  session.decoder = { reset() {}, configure() {}, close() {} };
  session.onScreen = () => events.push('resize');
  function emit(id, width = 32) {
    session.draw({id, displayWidth: width, displayHeight: 32, close: () => events.push('close')});
  }
  return {session, canvas, events, emit};
}

test('draining a burst closes each frame and acknowledges each complete packet', () => {
  const {session, events, emit, canvas} = setup();
  Object.freeze(canvas);
  session.packetSizes = [2, 1];
  session.pendingFrames = 3;
  emit(1);
  session.lastDraw = Infinity;
  emit(2);
  emit(3);
  assert.deepEqual(events, [1, 'close', 'ack', 'close', 3, 'ack', 'close']);
  assert.equal(session.stats.draws, 2);
});

test('switch removes stale decoder work and presents the new display immediately', () => {
  const {session, events, emit} = setup();
  session.pendingFrames = 2;
  session.packetSizes = [2];
  session.switchScreen({x: 400});
  assert.equal(session.pendingFrames, 0);
  assert.deepEqual(session.packetSizes, []);
  session.pendingFrames = 1;
  session.packetSizes.push(1);
  emit(4, 48);
  assert.deepEqual(events, ['ack', 'resize', 4, 'ack', 'close']);
  session.close();
  emit(5);
  assert.equal(events.at(-1), 'close');
  assert.equal(session.stats.draws, 1);
});
