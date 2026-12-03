/**
 * 到点提示音：用 Web Audio 现场合成三声短音，不引入音频资源文件。
 * 浏览器要求首次发声必须发生在用户手势里，所以先调 `unlockChime()`。
 */
let ctx: AudioContext | null = null;

export function unlockChime(): void {
  try {
    ctx = ctx ?? new (window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext)();
    if (ctx.state === "suspended") void ctx.resume();
  } catch {
    ctx = null;
  }
}

export function playChime(): void {
  if (!ctx) unlockChime();
  if (!ctx) return;
  const audio = ctx;
  const now = audio.currentTime;
  // A5 - C#6 - E6，像老式厨房计时器那样上行三声
  const notes = [880, 1108.73, 1318.51];
  notes.forEach((freq, i) => {
    const at = now + i * 0.2;
    const osc = audio.createOscillator();
    const gain = audio.createGain();
    osc.type = "sine";
    osc.frequency.value = freq;
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(0.16, at + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.18);
    osc.connect(gain);
    gain.connect(audio.destination);
    osc.start(at);
    osc.stop(at + 0.2);
  });
}
