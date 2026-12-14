// Live now-playing for /overlay/ and /stage/. SSE song from JB2.
(function () {
  const ui = {
    songInfo: document.getElementById("songInfo"),
    overlayState: document.getElementById("overlayState"),
    artist: document.getElementById("artist"),
    artistWrap: document.getElementById("artistWrap"),
    title: document.getElementById("title"),
    titleWrap: document.getElementById("titleWrap"),
    album: document.getElementById("album"),
    albumWrap: document.getElementById("albumWrap"),
    playState: document.getElementById("playState"),
    currentTime: document.getElementById("currentTime"),
    totalTime: document.getElementById("totalTime"),
    marker: document.getElementById("marker"),
    bar: document.getElementById("bar"),
    fill: document.getElementById("fill"),
  };

  const state = {
    songDuration: 0,
    position: 0,
    pauseFadeTimer: null,
    isPaused: true,
    loading: false,
    hasSignal: false,
    fadeGeneration: 0,
  };
  // Wall time of the last position write. The bar adds elapsed from here between song events.
  let playheadBaseMs = 0;
  // False after a held frame, so the next running frame does not bank the pause.
  let playheadRunning = false;

  const timings = {
    fadeOutDuration: 600,
    fadeInDuration: 180,
  };
  // Hold last track through YTMD's between-song pause blip; retune if the desk gap feels wrong.
  const PAUSE_COPY_GRACE_MS = 2000;

  let look = {
    playingOpacity: 1,
    pausedOpacity: 0.25,
    pulse: 3,
    glass: true,
    theme: "lcd-glass",
  };
  let onChange = function () {};
  let onMessage = function () {};
  let started = false;
  let commandsEnabled = true;

  function emit(obj) {
    onMessage(obj);
  }

  function pulseSpeed() {
    const speed = Number(look.pulse);
    return Number.isFinite(speed) ? speed : 3;
  }

  function useGlass() {
    return look.glass !== false;
  }

  function themeName() {
    return look.theme || (ui.songInfo && ui.songInfo.getAttribute("data-theme")) || "lcd-glass";
  }

  function syncFx() {
    const fx = window.JB2OverlayFx;
    if (!fx || !ui.songInfo) return;
    fx.set({
      theme: themeName(),
      pulse: pulseSpeed(),
      glass: useGlass(),
      playing: state.hasSignal && !state.isPaused,
    });
  }

  function setStatus(kind) {
    if (!ui.songInfo) return;
    if (!kind) {
      ui.songInfo.classList.remove("is-status");
      return;
    }
    if (ui.overlayState) {
      const paused =
        '<span class="overlay-state-lead">Jukeboks Paused</span>' +
        (commandsEnabled
          ? '<span class="overlay-state-hint">Add song with !sr &lt;song / URL&gt;</span>'
          : "");
      ui.overlayState.innerHTML = kind === "nosignal" ? "NO SIGNAL" : paused;
    }
    ui.songInfo.classList.add("is-status");
  }

  function setSongInfoOpacity(opacity, duration) {
    if (!ui.songInfo) return;
    ui.songInfo.style.transition = `opacity ${duration}ms ease`;
    ui.songInfo.style.opacity = String(opacity);
  }

  function opacityOf(key, fallback) {
    const n = Number(look[key]);
    return Number.isFinite(n) ? n : fallback;
  }

  function startGlowPulse() {
    if (!ui.songInfo) return;
    const speed = pulseSpeed();
    if (speed <= 0) {
      ui.songInfo.classList.remove("is-glowing");
      return;
    }
    const speedScale = Math.max(0.1, speed / 5);
    ui.songInfo.style.setProperty("--glow-duration", `${(2 / speedScale).toFixed(2)}s`);
    ui.songInfo.classList.add("is-glowing");
  }

  function stopGlowPulse() {
    ui.songInfo?.classList.remove("is-glowing");
  }

  function applyVisual(opts) {
    const duration = opts && Number.isFinite(opts.duration) ? opts.duration : 0;
    if (!state.hasSignal) {
      setStatus("nosignal");
      if (ui.playState) ui.playState.textContent = "⏸";
      setSongInfoOpacity(opacityOf("playingOpacity", 1), duration);
      stopGlowPulse();
    } else if (state.isPaused) {
      setStatus("paused");
      if (ui.playState) ui.playState.textContent = "⏸";
      setSongInfoOpacity(opacityOf("pausedOpacity", 0.25), duration);
      stopGlowPulse();
    } else {
      setStatus(null);
      if (ui.playState) ui.playState.textContent = "⏵";
      setSongInfoOpacity(opacityOf("playingOpacity", 1), duration);
      startGlowPulse();
    }
    syncFx();
    onChange();
  }

  function resetPauseFade() {
    if (state.pauseFadeTimer) {
      clearTimeout(state.pauseFadeTimer);
      state.pauseFadeTimer = null;
    }
  }

  // Paused → fade + request cover. Playing → track. No WS → NO SIGNAL.
  function handlePlaybackState(isPaused) {
    const next = Boolean(isPaused);
    if (state.hasSignal && state.isPaused === next) {
      if (ui.playState) ui.playState.textContent = next ? "⏸" : "⏵";
      return;
    }
    state.isPaused = next;
    resetPauseFade();
    state.fadeGeneration += 1;
    const generation = state.fadeGeneration;

    if (!state.hasSignal) {
      applyVisual({ duration: 0 });
      return;
    }

    if (next) {
      state.pauseFadeTimer = window.setTimeout(() => {
        if (generation !== state.fadeGeneration) return;
        applyVisual({ duration: timings.fadeOutDuration });
      }, PAUSE_COPY_GRACE_MS);
      return;
    }

    applyVisual({ duration: timings.fadeInDuration });
  }

  function setHasSignal(ok) {
    state.hasSignal = Boolean(ok);
    resetPauseFade();
    applyVisual({ duration: ok ? timings.fadeInDuration : 0 });
  }

  function playheadHeld() {
    return state.isPaused || state.loading || !state.hasSignal;
  }

  function setPlayhead(position) {
    state.position = Math.max(0, Number(position) || 0);
    playheadBaseMs = performance.now();
  }

  function paintPlayhead() {
    if (ui.currentTime) ui.currentTime.textContent = formatTime(state.position);
    updateMarker();
    updateRemainingTime();
  }

  function startPlayhead() {
    const tick = () => {
      if (playheadHeld()) {
        playheadRunning = false;
      } else if (!playheadRunning) {
        playheadBaseMs = performance.now();
        playheadRunning = true;
      } else {
        let next = state.position + (performance.now() - playheadBaseMs) / 1000;
        if (state.songDuration > 0) next = Math.min(state.songDuration, next);
        setPlayhead(next);
        paintPlayhead();
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }

  function formatTime(sec) {
    const total = Number.isFinite(sec) ? Math.max(0, Math.floor(sec)) : 0;
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }

  function updateMarker() {
    if (state.songDuration <= 0 || !ui.bar || !ui.marker || !ui.fill) return;
    const barWidth = ui.bar.clientWidth;
    const pct = state.position / state.songDuration;
    const x = Math.min(barWidth - 6, Math.max(0, barWidth * pct));
    const fillWidth = Math.max(0, Math.min(barWidth, barWidth * pct));
    ui.marker.style.transform = `translateX(${x}px)`;
    ui.fill.style.width = `${fillWidth}px`;
  }

  function updateRemainingTime() {
    if (!ui.totalTime) return;
    ui.totalTime.textContent = formatTime(Math.max(0, state.songDuration - state.position));
  }

  function getMarqueeTrack(textEl) {
    if (!textEl) return null;
    let track = textEl.querySelector(".overlay-marquee-track");
    if (!track) {
      track = document.createElement("span");
      track.className = "overlay-marquee-track";
      track.textContent = textEl.textContent || "";
      textEl.textContent = "";
      textEl.appendChild(track);
    }
    return track;
  }

  function setMarqueeText(textEl, value) {
    const track = getMarqueeTrack(textEl);
    if (!track) return false;
    const nextValue = String(value || "");
    if (track.textContent === nextValue) return false;
    track.textContent = nextValue;
    return true;
  }

  function updateTextMarquee(textEl, wrapEl) {
    if (!textEl || !wrapEl) return;
    const track = getMarqueeTrack(textEl);
    if (!track) return;
    textEl.classList.remove("is-marquee");
    textEl.style.removeProperty("--marquee-distance");
    window.requestAnimationFrame(() => {
      const overflowWidth = track.scrollWidth - wrapEl.clientWidth;
      if (overflowWidth > 4) {
        textEl.style.setProperty("--marquee-distance", `${overflowWidth}px`);
        textEl.classList.add("is-marquee");
      }
    });
  }

  function setOverlayField(textEl, wrapEl, value) {
    if (setMarqueeText(textEl, value)) {
      updateTextMarquee(textEl, wrapEl);
    }
  }

  function repaintText() {
    updateTextMarquee(ui.title, ui.titleWrap);
    updateTextMarquee(ui.artist, ui.artistWrap);
    updateTextMarquee(ui.album, ui.albumWrap);
    updateMarker();
  }

  function refresh() {
    applyVisual({ duration: 0 });
    window.requestAnimationFrame(repaintText);
  }

  let songFetch = 0;

  function applyInternalSong(data) {
    state.loading = Boolean(data.loading);
    setHasSignal(Boolean(data.hasSignal));
    if (data.hasSignal) {
      setOverlayField(ui.artist, ui.artistWrap, data.artist || "");
      setOverlayField(ui.title, ui.titleWrap, data.title || "");
      const by = String(data.requester || "").trim();
      if (ui.albumWrap) ui.albumWrap.hidden = !by;
      setOverlayField(ui.album, ui.albumWrap, by ? `requested by ${by}` : "");
      state.songDuration = Number(data.duration) || 0;
      setPlayhead(Number(data.position) || 0);
      ui.currentTime.textContent = formatTime(state.position);
      ui.totalTime.textContent = formatTime(state.songDuration);
      updateMarker();
      updateRemainingTime();
      handlePlaybackState(Boolean(data.paused));
    }
  }

  function openInternalEvents() {
    const events = new EventSource("/api/events");
    events.addEventListener("song", (event) => {
      songFetch += 1;
      try {
        applyInternalSong(JSON.parse(event.data || "{}"));
      } catch (_) {}
    });
    events.onopen = () => {
      emit({ status: "connected", url: "/api/events" });
      const token = songFetch + 1;
      songFetch = token;
      fetch("/api/internal/now")
        .then((r) => r.json())
        .then((env) => {
          if (token !== songFetch) return;
          if (env && env.data) applyInternalSong(env.data);
        })
        .catch(() => {});
    };
    events.onerror = () => {
      if (events.readyState === EventSource.CONNECTING) return;
      setHasSignal(false);
    };
  }

  function connect() {
    openInternalEvents();
  }

  function setCommandsEnabled(enabled) {
    const next = Boolean(enabled);
    if (commandsEnabled === next) return;
    commandsEnabled = next;
    if (started) refresh();
  }

  function followCommands() {
    fetch("/cmd/jb/commands")
      .then((res) => res.json())
      .then((env) => {
        if (env && env.exitCode === 0 && typeof env.data?.enabled === "boolean") {
          setCommandsEnabled(env.data.enabled);
        }
      })
      .catch(() => {});
    window.addEventListener("jb2-commands", (event) => {
      const data = event.detail || {};
      if (typeof data.enabled === "boolean") setCommandsEnabled(data.enabled);
    });
  }

  function start(opts) {
    opts = opts || {};
    if (opts.look) look = opts.look;
    if (typeof opts.onChange === "function") onChange = opts.onChange;
    if (typeof opts.onMessage === "function") onMessage = opts.onMessage;
    if (started) {
      refresh();
      return;
    }
    started = true;
    startPlayhead();
    window.addEventListener("resize", repaintText);
    followCommands();
    refresh();
    connect();
  }

  window.JB2NowPlaying = { start: start, refresh: refresh };
})();
