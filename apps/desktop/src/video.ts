/**
 * Hardware-accelerated H.264 decoding with WebCodecs, drawn straight to a canvas.
 * Frames arrive from Rust as `[flags][host timestamp µs u64 BE][Annex-B access unit]`.
 * WebCodecs is in WebView2 (Windows), Android WebView and iOS 16.4+, which keeps the
 * same viewer usable on mobile later.
 */

/** Builds the `avc1.PPCCLL` codec string from the SPS in a keyframe. */
export function codecFromAnnexB(au: Uint8Array): string | null {
  for (let i = 0; i + 4 < au.length; i++) {
    const start3 = au[i] === 0 && au[i + 1] === 0 && au[i + 2] === 1;
    if (!start3) continue;
    const nal = au[i + 3];
    if ((nal & 0x1f) === 7 && i + 6 < au.length) {
      const hex = (b: number) => b.toString(16).padStart(2, "0");
      return `avc1.${hex(au[i + 4])}${hex(au[i + 5])}${hex(au[i + 6])}`;
    }
  }
  return null;
}

export interface DecodeStats {
  decodeMs: number;
  framesDecoded: number;
}

export class StreamDecoder {
  private decoder: VideoDecoder | null = null;
  private codec: string | null = null;
  private needKey = true;
  private ctx: CanvasRenderingContext2D;
  private pending = new Map<number, number>();
  stats: DecodeStats = { decodeMs: 0, framesDecoded: 0 };

  constructor(
    private canvas: HTMLCanvasElement,
    private onNeedKeyframe: () => void,
  ) {
    this.ctx = canvas.getContext("2d", { alpha: false, desynchronized: true })!;
  }

  static supported(): boolean {
    return typeof VideoDecoder !== "undefined";
  }

  private configure(codec: string) {
    this.decoder?.close();
    this.decoder = new VideoDecoder({
      output: (frame) => {
        const started = this.pending.get(frame.timestamp);
        this.pending.delete(frame.timestamp);
        if (this.canvas.width !== frame.displayWidth || this.canvas.height !== frame.displayHeight) {
          this.canvas.width = frame.displayWidth;
          this.canvas.height = frame.displayHeight;
        }
        this.ctx.drawImage(frame, 0, 0);
        frame.close();
        if (started !== undefined) {
          const ms = performance.now() - started;
          this.stats.decodeMs = this.stats.decodeMs * 0.9 + ms * 0.1;
        }
        this.stats.framesDecoded++;
      },
      error: () => {
        // Recover: rebuild on the next keyframe.
        this.needKey = true;
        this.codec = null;
        this.onNeedKeyframe();
      },
    });
    this.decoder.configure({
      codec,
      optimizeForLatency: true,
      hardwareAcceleration: "no-preference",
    });
    this.codec = codec;
  }

  push(buf: ArrayBuffer) {
    const bytes = new Uint8Array(buf);
    const key = (bytes[0] & 1) === 1;
    const ts = Number(new DataView(buf, 1, 8).getBigUint64(0));
    const au = bytes.subarray(9);
    if (key) {
      const codec = codecFromAnnexB(au);
      if (codec && (codec !== this.codec || !this.decoder || this.decoder.state === "closed")) {
        this.configure(codec);
      }
      this.needKey = false;
    }
    if (this.needKey || !this.decoder || this.decoder.state !== "configured") return;
    // Never let a backlog build up in the decoder: that is pure latency.
    if (this.decoder.decodeQueueSize > 2 && !key) {
      this.needKey = true;
      this.onNeedKeyframe();
      return;
    }
    this.pending.set(ts, performance.now());
    this.decoder.decode(new EncodedVideoChunk({ type: key ? "key" : "delta", timestamp: ts, data: au }));
  }

  close() {
    try {
      this.decoder?.close();
    } catch {
      /* already closed */
    }
    this.decoder = null;
  }
}
