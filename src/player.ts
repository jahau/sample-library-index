export interface Preview {
  sampleRate: number;
  channels: number;
  shortened: boolean;
  /** Interleaved samples. */
  samples: Int16Array;
}

/** Reads the reply of the `preview` command. See `commands.rs` for the format. */
export function decodePreview(buffer: ArrayBuffer): Preview {
  const view = new DataView(buffer);
  const channels = view.getUint32(4, true);
  const count = (buffer.byteLength - 12) / 2;
  if (channels < 1 || channels > 2 || !Number.isInteger(count)) throw new Error("Unexpected audio data");
  const samples = new Int16Array(count);
  for (let i = 0; i < count; i++) samples[i] = view.getInt16(12 + i * 2, true);
  return { sampleRate: view.getUint32(0, true), channels, shortened: view.getUint32(8, true) === 1, samples };
}

/** The loudest value (0 to 1) in each of `count` equal parts. */
export function peaks({ samples }: Preview, count: number): number[] {
  const step = samples.length / count;
  return Array.from({ length: count }, (_, i) => {
    let peak = 0;
    const end = Math.min(samples.length, Math.max(Math.floor((i + 1) * step), Math.floor(i * step) + 1));
    for (let n = Math.floor(i * step); n < end; n++) peak = Math.max(peak, Math.abs(samples[n] ?? 0));
    return peak / 32768;
  });
}

/** Plays one preview at a time. */
export class Player {
  private context: AudioContext | undefined;
  private source: AudioBufferSourceNode | undefined;
  private startedAt = 0;
  private length = 0;

  async play(preview: Preview, onEnd: () => void): Promise<void> {
    this.stop();
    const frames = preview.samples.length / preview.channels;
    if (frames === 0) {
      onEnd();
      return;
    }
    this.context ??= new AudioContext();
    const context = this.context;
    const buffer = context.createBuffer(preview.channels, frames, preview.sampleRate);
    for (let c = 0; c < preview.channels; c++) {
      const data = buffer.getChannelData(c);
      for (let i = 0; i < frames; i++) data[i] = (preview.samples[i * preview.channels + c] ?? 0) / 32768;
    }
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(context.destination);
    source.onended = () => {
      if (this.source !== source) return;
      this.source = undefined;
      onEnd();
    };
    this.source = source;
    await context.resume();
    if (this.source !== source) return; // stopped in the meantime
    this.startedAt = context.currentTime;
    this.length = buffer.duration;
    source.start();
  }

  /** How much has been played, from 0 to 1. */
  get progress(): number {
    if (!this.source || !this.context || !this.length) return 0;
    return Math.min(1, (this.context.currentTime - this.startedAt) / this.length);
  }

  stop(): void {
    const source = this.source;
    this.source = undefined;
    if (!source) return;
    try {
      source.stop();
    } catch {
      // It had not started yet.
    }
    source.disconnect();
  }
}
