// Brushed sheet behind the Control Panel. Resolution 1.
// The sweep runs at 30fps on Default only, and stops when the tab is hidden.
(function () {
  if (typeof PIXI === "undefined") return;

  const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
  let reduced = motion.matches;
  let app = null;
  let ready = false;
  let steel = null;
  let brush = null;
  let orbCyan = null;
  let orbOrange = null;
  let vignette = null;
  let sweep = null;
  let sweepT = 0;
  let lastKey = "";
  const sweepTilt = -8 * Math.PI / 180;
  const sweepSeconds = 16 / 1.5;

  function hexToRgb(hex) {
    let h = String(hex).replace("#", "");
    if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
    const n = parseInt(h, 16);
    if (!Number.isFinite(n) || h.length < 6) return { r: 18, g: 24, b: 32 };
    return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
  }

  function rgbNum(c) {
    return (c.r << 16) | (c.g << 8) | c.b;
  }

  function cssHex(c) {
    return "#" + rgbNum(c).toString(16).padStart(6, "0");
  }

  function mix(a, b, t) {
    return {
      r: Math.round(a.r + (b.r - a.r) * t),
      g: Math.round(a.g + (b.g - a.g) * t),
      b: Math.round(a.b + (b.b - a.b) * t),
    };
  }

  function parseColor(value, fallback) {
    const v = (value || "").trim();
    const hexm = v.match(/^#([0-9a-f]{3}|[0-9a-f]{6})$/i);
    if (hexm) return hexToRgb(hexm[1]);
    const rgbm = v.match(/^rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)/i);
    if (rgbm) return { r: +rgbm[1], g: +rgbm[2], b: +rgbm[3] };
    return hexToRgb(fallback);
  }

  function token(name, fallback) {
    return parseColor(getComputedStyle(document.documentElement).getPropertyValue(name), fallback);
  }

  function canvasTexture(w, h, draw, scaleMode) {
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    draw(canvas.getContext("2d"), w, h);
    const texture = PIXI.Texture.from(canvas);
    if (texture.source) texture.source.scaleMode = scaleMode || "linear";
    return texture;
  }

  function steelTexture(isDefault, page, cyan) {
    // Oxide is its own sheet: still vertical charcoal lines, not the shared highlight band.
    if (document.documentElement.dataset.theme === "oxide") {
      const w = Math.max(2, Math.floor(app.screen.width));
      const h = Math.max(2, Math.floor(app.screen.height));
      return canvasTexture(w, h, (g, W, H) => {
        g.fillStyle = "#080908";
        g.fillRect(0, 0, W, H);
        let x;
        for (x = 0; x < W; x += 1) {
          const n = (x * 7 + 3) % 19;
          if (n > 1) continue;
          g.fillStyle = n === 0 ? "#121412" : "#050605";
          g.fillRect(x, 0, 1, H);
        }
      }, "nearest");
    }
    return canvasTexture(4, 256, (g, w, h) => {
      const grad = g.createLinearGradient(0, 0, 0, h);
      if (isDefault) {
        grad.addColorStop(0, "#121820");
        grad.addColorStop(0.32, "#3d4c5c");
        grad.addColorStop(1, "#121820");
      } else if (document.documentElement.dataset.theme === "dark" ||
          document.documentElement.dataset.theme === "gold") {
        grad.addColorStop(0, "#000000");
        grad.addColorStop(1, "#000000");
      } else {
        const band = mix(mix(page, cyan, 0.55), { r: 255, g: 255, b: 255 }, 0.22);
        grad.addColorStop(0, cssHex(page));
        grad.addColorStop(0.38, cssHex(band));
        grad.addColorStop(1, cssHex(page));
      }
      g.fillStyle = grad;
      g.fillRect(0, 0, w, h);
    });
  }

  function brushTexture() {
    // Sparse, faint streaks. A line every pixel reads as scanlines on every theme.
    return canvasTexture(64, 48, (g, w, h) => {
      let y;
      for (y = 0; y < h; y += 1) {
        const n = (y * 7 + 3) % 19;
        if (n > 1) continue;
        const a = n === 0 ? 0.14 : 0.07;
        g.fillStyle = "rgba(255,255,255," + a + ")";
        g.fillRect(0, y, w, 1);
      }
    }, "linear");
  }

  function orbTexture() {
    return canvasTexture(128, 128, (g, w, h) => {
      const rad = g.createRadialGradient(64, 64, 0, 64, 64, 64);
      rad.addColorStop(0, "rgba(255,255,255,0.9)");
      rad.addColorStop(0.45, "rgba(255,255,255,0.22)");
      rad.addColorStop(1, "rgba(255,255,255,0)");
      g.fillStyle = rad;
      g.fillRect(0, 0, w, h);
    });
  }

  function vignetteTexture() {
    return canvasTexture(256, 256, (g, w, h) => {
      const rad = g.createRadialGradient(128, 110, 36, 128, 128, 190);
      rad.addColorStop(0, "rgba(0,0,0,0)");
      rad.addColorStop(0.55, "rgba(0,0,0,0.08)");
      rad.addColorStop(1, "rgba(0,0,0,0.72)");
      g.fillStyle = rad;
      g.fillRect(0, 0, w, h);
    });
  }

  function sweepTexture() {
    return canvasTexture(256, 8, (g, w, h) => {
      const grad = g.createLinearGradient(0, 0, w, 0);
      grad.addColorStop(0, "rgba(255,255,255,0)");
      grad.addColorStop(0.12, "rgba(255,255,255,0.04)");
      grad.addColorStop(0.28, "rgba(255,255,255,0.16)");
      grad.addColorStop(0.5, "rgba(255,255,255,0.42)");
      grad.addColorStop(0.72, "rgba(255,255,255,0.16)");
      grad.addColorStop(0.88, "rgba(255,255,255,0.04)");
      grad.addColorStop(1, "rgba(255,255,255,0)");
      g.fillStyle = grad;
      g.fillRect(0, 0, w, h);
    });
  }

  function themeColors() {
    const isDefault = !document.documentElement.dataset.theme;
    return {
      isDefault: isDefault,
      page: token("--page-bg", "#06080d"),
      cyan: token("--cyan", "#5ad4ff"),
      orange: token("--orange", "#ff7a2a"),
    };
  }

  function layout() {
    if (!ready) return;
    const w = app.screen.width;
    const h = app.screen.height;
    steel.width = w;
    steel.height = h;
    brush.width = w;
    brush.height = h;
    vignette.width = w;
    vignette.height = h;
    const orb = Math.max(w, h) * 0.72;
    orbCyan.width = orb;
    orbCyan.height = orb;
    orbCyan.x = w * 0.18;
    orbCyan.y = h * 0.08;
    orbOrange.width = orb * 0.85;
    orbOrange.height = orb * 0.85;
    orbOrange.x = w * 0.78;
    orbOrange.y = h * 0.72;
    sweep.anchor.set(0.5);
    sweep.rotation = sweepTilt;
    sweep.width = Math.max(160, w * 0.72);
    sweep.height = h / Math.cos(sweepTilt) + 48;
    sweep.y = h * 0.5;
  }

  function wantTicker() {
    return ready && !reduced && !document.hidden && !document.documentElement.dataset.theme;
  }

  function syncTicker() {
    if (!app) return;
    if (wantTicker()) app.ticker.start();
    else app.ticker.stop();
  }

  function paintTheme() {
    if (!ready) return;
    const c = themeColors();
    const key = (c.isDefault ? "default" : document.documentElement.dataset.theme) +
      cssHex(c.page) + cssHex(c.cyan) + cssHex(c.orange);
    if (key !== lastKey) {
      lastKey = key;
      const next = steelTexture(c.isDefault, c.page, c.cyan);
      const prev = steel.texture;
      steel.texture = next;
      if (prev && prev !== PIXI.Texture.EMPTY) prev.destroy(true);
      orbCyan.tint = rgbNum(c.cyan);
      orbOrange.tint = rgbNum(c.orange);
      const theme = document.documentElement.dataset.theme || "";
      const quiet = !c.isDefault && (theme === "dark" || theme === "gold");
      const oxide = theme === "oxide";
      brush.alpha = quiet ? 0 : oxide ? 0.05 : (c.isDefault ? 0.26 : 0.22);
      orbCyan.alpha = quiet || oxide ? 0 : (c.isDefault ? 0.30 : 0.28);
      orbOrange.alpha = quiet || oxide ? 0 : (c.isDefault ? 0.22 : 0.2);
      if (app.renderer.background && "color" in app.renderer.background) {
        app.renderer.background.color = c.isDefault ? 0x121820 : rgbNum(c.page);
      }
    }
    sweep.visible = c.isDefault && !reduced;
    layout();
    syncTicker();
    // Named rooms stop the ticker. Paint this sheet now, or the canvas keeps the last theme.
    if (!wantTicker()) app.render();
  }

  function onTick(ticker) {
    const dt = Math.min(ticker.deltaMS / 1000, 0.05);
    sweepT += dt;
    const travel = app.screen.width + sweep.width;
    sweep.x = -sweep.width * 0.5 + ((sweepT % sweepSeconds) / sweepSeconds) * travel;
  }

  window.JB2AdminMetal = { sync: paintTheme };

  app = new PIXI.Application();
  app
    .init({
      background: "#121820",
      resizeTo: window,
      antialias: false,
      autoDensity: false,
      resolution: 1,
      preference: "webgl",
    })
    .then(function () {
      app.canvas.id = "adminMetal";
      app.canvas.setAttribute("aria-hidden", "true");
      app.canvas.style.pointerEvents = "none";
      document.body.insertBefore(app.canvas, document.body.firstChild);
      app.ticker.maxFPS = 30;
      app.ticker.stop();

      steel = new PIXI.Sprite(PIXI.Texture.EMPTY);
      brush = new PIXI.TilingSprite({ texture: brushTexture(), width: 10, height: 10 });
      orbCyan = new PIXI.Sprite(orbTexture());
      orbOrange = new PIXI.Sprite(orbTexture());
      vignette = new PIXI.Sprite(vignetteTexture());
      sweep = new PIXI.Sprite(sweepTexture());
      orbCyan.anchor.set(0.5);
      orbOrange.anchor.set(0.5);
      orbCyan.blendMode = "add";
      orbOrange.blendMode = "add";
      sweep.blendMode = "add";
      sweep.alpha = 0.28;
      sweep.visible = false;
      if (app.stage.eventMode !== undefined) app.stage.eventMode = "none";

      app.stage.addChild(steel);
      app.stage.addChild(brush);
      app.stage.addChild(orbCyan);
      app.stage.addChild(orbOrange);
      app.stage.addChild(vignette);
      app.stage.addChild(sweep);

      ready = true;
      paintTheme();
      app.ticker.add(onTick);
      app.renderer.on("resize", function () {
        if (document.documentElement.dataset.theme === "oxide") lastKey = "";
        paintTheme();
      });
      document.addEventListener("visibilitychange", syncTicker);
      if (motion.addEventListener) {
        motion.addEventListener("change", function () {
          reduced = motion.matches;
          lastKey = "";
          paintTheme();
        });
      }
    })
    .catch(function () {
      ready = false;
      if (app && app.canvas && app.canvas.parentNode) app.canvas.parentNode.removeChild(app.canvas);
      app = null;
    });
})();
