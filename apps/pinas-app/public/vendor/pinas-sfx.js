// Procedural Web Audio sound effects for PiNAS.
// Tiny, subtle synthesized tones — zero audio assets, zero external requests.
(function () {
  "use strict";
  let ctx = null;

  function ensureCtx() {
    try {
      const AC = window.AudioContext || window.webkitAudioContext;
      if (!AC) return null;
      if (!ctx) ctx = new AC();
      if (ctx.state === "suspended") ctx.resume().catch(function () {});
      return ctx;
    } catch (_) {
      return null;
    }
  }

  function tone(c, type, freqStart, freqEnd, startOffset, duration, peakGain) {
    const now = c.currentTime + startOffset;
    const osc = c.createOscillator();
    const gain = c.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freqStart, now);
    if (freqEnd !== freqStart) {
      osc.frequency.exponentialRampToValueAtTime(Math.max(freqEnd, 20), now + duration);
    }
    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.linearRampToValueAtTime(peakGain, now + 0.008);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + duration);
    osc.connect(gain);
    gain.connect(c.destination);
    osc.start(now);
    osc.stop(now + duration + 0.015);
  }

  window.pinasSfx = {
    play: function (kind) {
      try {
        const c = ensureCtx();
        if (!c) return;
        switch (kind) {
          case "tap":
            tone(c, "sine", 720, 500, 0, 0.04, 0.045);
            break;
          case "toggle":
            tone(c, "triangle", 640, 820, 0, 0.055, 0.05);
            break;
          case "success":
            tone(c, "sine", 523.25, 523.25, 0, 0.09, 0.065);
            tone(c, "sine", 783.99, 783.99, 0.065, 0.14, 0.06);
            break;
          case "error":
            tone(c, "triangle", 220, 196, 0, 0.075, 0.065);
            tone(c, "triangle", 165, 146.8, 0.085, 0.09, 0.065);
            break;
          case "notify":
            tone(c, "sine", 880, 1046.5, 0, 0.11, 0.05);
            break;
          default:
            break;
        }
      } catch (_) {
        // Ignore audio errors on restricted WebViews.
      }
    },
  };
})();
