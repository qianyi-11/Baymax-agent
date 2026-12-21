/**
 * Sound effects for the armour transformation.
 *
 * Every sound is synthesised with the Web Audio API, so there are no audio
 * files to ship, load or go missing. If audio is unavailable the calls
 * silently do nothing.
 */

const MASTER_VOLUME = 0.22;

class SoundService {
  /** User setting. When false, nothing is played. */
  enabled = true;

  private context: AudioContext | null = null;
  private master: GainNode | null = null;
  private noise: AudioBuffer | null = null;

  /** A piece clamping on. `order` (0-21) raises the pitch a little each time. */
  attach(order: number): void {
    const audio = this.ready();
    if (!audio) return;
    const now = audio.context.currentTime;
    const pitch = 1 + Math.min(order, 21) * 0.018;

    // Metallic clack: a short burst of filtered noise...
    this.noiseBurst(audio, now, 0.055, 2300 * pitch, 6, 0.9);
    // ...on top of a low thump.
    this.tone(audio, "sine", now, 0.11, 150 * pitch, 62 * pitch, 0.8);
  }

  /** A piece letting go: softer and lower than an attach. */
  detach(order: number): void {
    const audio = this.ready();
    if (!audio) return;
    const now = audio.context.currentTime;
    const pitch = 1.3 - Math.min(order, 21) * 0.014;

    this.noiseBurst(audio, now, 0.07, 1100 * pitch, 3, 0.5);
    this.tone(audio, "triangle", now, 0.09, 210 * pitch, 320 * pitch, 0.3);
  }

  /** Armour complete. */
  powerUp(): void {
    const audio = this.ready();
    if (!audio) return;
    const now = audio.context.currentTime;
    this.tone(audio, "sawtooth", now, 0.55, 110, 440, 0.28, 900);
    this.tone(audio, "sine", now + 0.08, 0.6, 220, 880, 0.35);
  }

  /** Armour fully removed. */
  powerDown(): void {
    const audio = this.ready();
    if (!audio) return;
    const now = audio.context.currentTime;
    this.tone(audio, "sine", now, 0.45, 520, 150, 0.4);
  }

  // ---------------------------------------------------------------------------

  private ready(): { context: AudioContext; master: GainNode; noise: AudioBuffer } | null {
    if (!this.enabled) return null;
    try {
      if (!this.context) {
        const context = new AudioContext();
        const master = context.createGain();
        master.gain.value = MASTER_VOLUME;
        master.connect(context.destination);

        const noise = context.createBuffer(1, Math.floor(context.sampleRate * 0.25), context.sampleRate);
        const samples = noise.getChannelData(0);
        for (let i = 0; i < samples.length; i++) samples[i] = Math.random() * 2 - 1;

        this.context = context;
        this.master = master;
        this.noise = noise;
      }
      // Browsers keep audio paused until the user has clicked something. Sounds
      // scheduled while paused would all play at once later, so skip them.
      if (this.context.state !== "running") {
        void this.context.resume().catch(() => {});
        return null;
      }
      if (!this.master || !this.noise) return null;
      return { context: this.context, master: this.master, noise: this.noise };
    } catch (error) {
      console.warn("[sound] audio is unavailable", error);
      this.enabled = false;
      return null;
    }
  }

  private noiseBurst(
    audio: { context: AudioContext; master: GainNode; noise: AudioBuffer },
    start: number,
    duration: number,
    frequency: number,
    q: number,
    volume: number,
  ): void {
    const { context, master, noise } = audio;
    const source = context.createBufferSource();
    source.buffer = noise;

    const filter = context.createBiquadFilter();
    filter.type = "bandpass";
    filter.frequency.value = frequency;
    filter.Q.value = q;

    const gain = context.createGain();
    gain.gain.setValueAtTime(volume, start);
    gain.gain.exponentialRampToValueAtTime(0.001, start + duration);

    source.connect(filter).connect(gain).connect(master);
    source.start(start);
    source.stop(start + duration + 0.02);
  }

  private tone(
    audio: { context: AudioContext; master: GainNode },
    type: OscillatorType,
    start: number,
    duration: number,
    fromHz: number,
    toHz: number,
    volume: number,
    lowpassHz?: number,
  ): void {
    const { context, master } = audio;
    const oscillator = context.createOscillator();
    oscillator.type = type;
    oscillator.frequency.setValueAtTime(fromHz, start);
    oscillator.frequency.exponentialRampToValueAtTime(toHz, start + duration);

    const gain = context.createGain();
    gain.gain.setValueAtTime(0.001, start);
    gain.gain.exponentialRampToValueAtTime(volume, start + 0.015);
    gain.gain.exponentialRampToValueAtTime(0.001, start + duration);

    if (lowpassHz) {
      const filter = context.createBiquadFilter();
      filter.type = "lowpass";
      filter.frequency.value = lowpassHz;
      oscillator.connect(filter).connect(gain).connect(master);
    } else {
      oscillator.connect(gain).connect(master);
    }
    oscillator.start(start);
    oscillator.stop(start + duration + 0.03);
  }
}

export const sound = new SoundService();
