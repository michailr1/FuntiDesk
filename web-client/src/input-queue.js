// Merge unsent events before encryption. Buttons and keys are ordering barriers.
const INTERVAL_MS = 8;
const MAX_WHEEL = 8;

function compatible(a, b) {
  if (a.mask !== b.mask || (a.modifiers || []).join() !== (b.modifiers || []).join()) return false;
  if (a.mask === 0) return true;
  return ['x', 'y'].every(axis => Math.sign(a[axis]) === Math.sign(b[axis]) &&
    Math.abs(a[axis] + b[axis]) <= MAX_WHEEL);
}

export class InputQueue {
  constructor(send) {
    this.send = send;
    this.reset();
  }

  reset() {
    clearTimeout(this.timer);
    this.pending = null;
    this.lastSent = -Infinity;
    this.buttons = new Set();
  }

  flush() {
    if (!this.pending) return;
    clearTimeout(this.timer);
    const mouse_event = this.pending;
    this.pending = null;
    this.lastSent = performance.now();
    this.send({ mouse_event });
  }

  push(value) {
    const event = value.mouse_event;
    if (!event || this.buttons.size || (event.mask !== 0 && event.mask !== 3)) {
      this.flush();
      if (event) {
        const button = event.mask >> 3;
        if ((event.mask & 7) === 1) this.buttons.add(button);
        if ((event.mask & 7) === 2) this.buttons.delete(button);
      }
      this.send(value);
      return;
    }
    if (this.pending && !compatible(this.pending, event)) this.flush();
    if (this.pending) {
      if (event.mask === 0) this.pending = event;
      else {
        this.pending.x += event.x;
        this.pending.y += event.y;
      }
      return;
    }
    this.pending = { ...event };
    const wait = this.lastSent + INTERVAL_MS - performance.now();
    if (wait <= 0) this.flush();
    else this.timer = setTimeout(() => this.flush(), wait);
  }
}
