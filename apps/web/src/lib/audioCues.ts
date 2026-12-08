declare global {
  interface Window {
    webkitAudioContext?: typeof AudioContext;
  }
}

let cachedAudioContext: AudioContext | null = null;

export function getCachedAudioContext(): AudioContext | null {
  if (cachedAudioContext) return cachedAudioContext;
  if (typeof window === "undefined") return null;

  const AudioContextConstructor =
    window.AudioContext ??
    window.webkitAudioContext ??
    globalThis.AudioContext;
  if (!AudioContextConstructor) return null;

  try {
    cachedAudioContext = new AudioContextConstructor();
  } catch {
    cachedAudioContext = null;
  }
  return cachedAudioContext;
}

function resumeAudioContext(context: AudioContext): void {
  if (context.state !== "suspended") return;
  try {
    void context.resume().catch(() => undefined);
  } catch {
    // Safari and some embedded browsers can reject resume synchronously.
  }
}

export function playAudioTone(
  frequencyHz: number,
  durationMs: number,
  startOffsetMs = 0,
): void {
  const context = getCachedAudioContext();
  if (!context) return;
  resumeAudioContext(context);

  try {
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    const now = context.currentTime + startOffsetMs / 1000;
    const duration = durationMs / 1000;
    oscillator.frequency.value = frequencyHz;
    oscillator.type = "sine";
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(0.12, now + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + duration);
    oscillator.connect(gain);
    gain.connect(context.destination);
    oscillator.start(now);
    oscillator.stop(now + duration);
  } catch {
    // A denied or unavailable Web Audio device should never affect ride control.
  }
}

export function playCountdownBeep(): void {
  playAudioTone(880, 90);
}

export function playTransitionChime(): void {
  playAudioTone(660, 120);
  playAudioTone(880, 140, 150);
}

export function play_countdown_beep(): void {
  playCountdownBeep();
}

export function play_transition_chime(): void {
  playTransitionChime();
}
