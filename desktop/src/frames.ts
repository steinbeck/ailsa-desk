/** Frames as described in `crates/desk-app/src/wire.rs`. Between core and shell each has its length in front, elsewhere not. */

/** More than any spectrum needs. A larger number means that both sides no longer understand each other. */
const MOST = 1 << 30;

export class FrameReader {
  private readonly found: (frame: Uint8Array<ArrayBuffer>) => void;
  private readonly head = Buffer.alloc(4);
  private got = 0;
  private body: Uint8Array<ArrayBuffer> | null = null;
  private filled = 0;

  constructor(found: (frame: Uint8Array<ArrayBuffer>) => void) {
    this.found = found;
  }

  /** Takes the next piece of the stream, wherever it was cut. */
  take(chunk: Buffer): void {
    let at = 0;
    while (at < chunk.length) {
      if (!this.body) {
        const n = Math.min(4 - this.got, chunk.length - at);
        chunk.copy(this.head, this.got, at, at + n);
        this.got += n;
        at += n;
        if (this.got < 4) return;
        const length = this.head.readUInt32LE(0);
        if (length === 0 || length > MOST) throw new Error(`unreasonable frame length ${length}`);
        // A buffer of its own: a view into a shared one would drag its whole neighbourhood along to the page.
        this.body = new Uint8Array(length);
        this.filled = 0;
      }
      const n = Math.min(this.body.length - this.filled, chunk.length - at);
      this.body.set(chunk.subarray(at, at + n), this.filled);
      this.filled += n;
      at += n;
      if (this.filled === this.body.length) {
        const frame = this.body;
        this.body = null;
        this.got = 0;
        this.found(frame);
      }
    }
  }
}

export function lengthOf(frame: Uint8Array): Buffer {
  const head = Buffer.alloc(4);
  head.writeUInt32LE(frame.length);
  return head;
}
