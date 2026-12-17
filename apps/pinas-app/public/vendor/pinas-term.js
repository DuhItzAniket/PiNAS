// PiNAS xterm.js <-> Tauri SSH PTY glue (no external runtime dependencies).
(function () {
  let state = null;

  async function invoke(cmd, args) {
    if (!window.__TAURI__ || !window.__TAURI__.core) {
      throw new Error("Tauri backend unavailable");
    }
    return await window.__TAURI__.core.invoke(cmd, args || {});
  }

  async function mount(elementId, deviceId) {
    await unmount();
    const el = document.getElementById(elementId);
    if (!el || typeof window.Terminal !== "function") return null;

    const term = new window.Terminal({
      cursorBlink: true,
      convertEol: false,
      scrollback: 5000,
      fontSize: 13,
      fontFamily: '"Cascadia Code", ui-monospace, "SF Mono", Menlo, Consolas, monospace',
      theme: {
        background: "#121015",
        foreground: "#f1eef4",
        cursor: "#e94b78",
        selectionBackground: "rgba(197, 26, 74, 0.35)",
      },
    });
    const fit = window.FitAddon && new window.FitAddon.FitAddon();
    if (fit) term.loadAddon(fit);
    term.open(el);
    if (fit) {
      try { fit.fit(); } catch (_) {}
    }
    term.focus();

    let sessionId = null;
    const earlyBuffer = [];
    let unlisten = null;
    if (window.__TAURI__ && window.__TAURI__.event) {
      unlisten = await window.__TAURI__.event.listen("terminal-output", (event) => {
        const p = event.payload;
        if (!p) return;
        if (!sessionId) {
          earlyBuffer.push(p);
          return;
        }
        handleEvent(p);
      });
    }

    function handleEvent(p) {
      if (p.session_id !== sessionId) return;
      if (p.type === "data") {
        term.write(p.data);
      } else if (p.type === "closed") {
        term.write("\r\n\x1b[90m[SSH session closed]\x1b[0m\r\n");
      }
    }

    const dataSub = term.onData((data) => {
      if (!sessionId) return;
      invoke("terminal_input", { sessionId, data }).catch(() => {});
    });

    const ro = new ResizeObserver(() => {
      if (!fit || !state || state.term !== term) return;
      try {
        fit.fit();
        if (sessionId) {
          invoke("terminal_resize", { sessionId, cols: term.cols, rows: term.rows }).catch(() => {});
        }
      } catch (_) {}
    });
    ro.observe(el);

    state = { term, fit, ro, unlisten, dataSub, sessionId: null };

    try {
      sessionId = await invoke("terminal_open", {
        deviceId,
        cols: term.cols || 80,
        rows: term.rows || 24,
      });
      if (!state || state.term !== term) {
        // Unmounted while connecting
        invoke("terminal_close", { sessionId }).catch(() => {});
        return null;
      }
      state.sessionId = sessionId;
      for (const p of earlyBuffer) handleEvent(p);
      return sessionId;
    } catch (err) {
      const msg = (err && err.message) ? err.message : String(err);
      term.write(`\r\n\x1b[31mFailed to open terminal: ${msg}\x1b[0m\r\n`);
      return null;
    }
  }

  async function unmount() {
    if (!state) return;
    const prev = state;
    state = null;
    try { prev.ro.disconnect(); } catch (_) {}
    try { prev.dataSub.dispose(); } catch (_) {}
    if (typeof prev.unlisten === "function") {
      try { prev.unlisten(); } catch (_) {}
    }
    try { prev.term.dispose(); } catch (_) {}
    if (prev.sessionId) {
      await invoke("terminal_close", { sessionId: prev.sessionId }).catch(() => {});
    }
  }

  function sendText(text) {
    if (!state || !state.sessionId) return;
    invoke("terminal_input", { sessionId: state.sessionId, data: text }).catch(() => {});
    state.term.focus();
  }

  window.pinasTerm = { mount, unmount, sendText };
})();
