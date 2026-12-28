import test from 'node:test';
import assert from 'node:assert/strict';
import { InputQueue } from '../src/input-queue.js';
import { setTimeout as sleep } from 'node:timers/promises';

const mouse = (mask, x, y = 0, modifiers = []) => ({mouse_event: {mask, x, y, modifiers}});
const key = {key_event: {chr: 97, down: true}};

test('a burst preserves final position before a key and keeps drag samples', () => {
  const sent = [];
  const queue = new InputQueue(v => sent.push(v));
  queue.push(mouse(0, 1));
  assert.deepEqual(sent, [mouse(0, 1)]);
  queue.push(mouse(0, 2));
  queue.push(mouse(0, 3));
  queue.push(key);
  const drag = [mouse(9, 3), mouse(0, 4), mouse(0, 5), mouse(10, 5)];
  for (const value of drag) queue.push(value);
  assert.deepEqual(sent, [mouse(0, 1), mouse(0, 3), key, ...drag]);
});

test('scrolling preserves deltas, modifiers and reversals', () => {
  const sent = [];
  const queue = new InputQueue(v => sent.push(v));
  const shifted = mouse(3, 0, 1, [4]);
  for (const event of [mouse(3, 0, 1), mouse(3, 0, 1), mouse(3, 0, 1),
    shifted, mouse(3, 0, -1), key]) queue.push(event);
  assert.deepEqual(sent, [mouse(3, 0, 1), mouse(3, 0, 2), shifted, mouse(3, 0, -1), key]);
});

test('idle cursor settles, reset cancels any future sends', async () => {
  const sent = [];
  const queue = new InputQueue(v => sent.push(v));
  queue.push(mouse(0, 1));
  queue.push(mouse(0, 2));
  await sleep(20);
  assert.deepEqual(sent, [mouse(0, 1), mouse(0, 2)]);
  queue.reset();
  queue.push(mouse(0, 3));
  queue.push(mouse(0, 4));
  queue.reset();
  await sleep(20);
  assert.deepEqual(sent.at(-1), mouse(0, 3));
});
