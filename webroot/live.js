// Shared live streams for Overlay, Overlay Stage, and Control Panel.
// One browser holds GET /api/events and, while a visualizer is on, GET /sse/audio.
// Extra copies of those pages do not open another HTTP stream. A missing or dead
// worker falls back to the page opening those same URLs itself.
(function () {
  var EVENTS = "/api/events";
  var AUDIO = "/sse/audio";
  var EVENT_NAMES = [
    "twitch",
    "chat",
    "seed",
    "commands",
    "cmdHistory",
    "queue",
    "overlay",
    "audioVisualizer",
    "song",
  ];
  var AUDIO_NAMES = ["audio"];
  // Same query on every page, or the browser starts a second worker.
  var WORKER_URL = "/live.js?v=20261221g";

  var inWorker = typeof importScripts === "function" && typeof document === "undefined";
  if (inWorker) {
    workerMain();
    return;
  }
  pageMain();

  function allowed(url) {
    return url === EVENTS || url === AUDIO;
  }

  function workerMain() {
    var ports = [];
    var eventsHold = null;
    var audioHold = null;
    // Late Overlay tabs need the current layout. GET stays the reconnect fallback.
    var lastOverlay = null;

    function fan(msg, url) {
      var dropped = false;
      ports = ports.filter(function (slot) {
        if (url && !(slot.want[url] > 0)) return true;
        try {
          slot.port.postMessage(msg);
          return true;
        } catch (_) {
          dropped = true;
          return false;
        }
      });
      if (dropped) syncHolds();
    }

    function hold(url, names) {
      if (typeof EventSource === "undefined") {
        return { dead: true };
      }
      var src;
      try {
        src = new EventSource(url);
      } catch (_) {
        return { dead: true };
      }
      var bag = { src: src, url: url };
      src.onopen = function () {
        fan({ op: "open", url: url }, url);
      };
      src.onerror = function () {
        fan({ op: "error", url: url, readyState: src.readyState }, url);
        // A fatal close leaves readyState CLOSED. Drop that hold so the next
        // sync can open again. CONNECTING is the browser's own retry.
        if (src.readyState !== 2) return;
        if (url === EVENTS && eventsHold && eventsHold.src === src) {
          closeHold(eventsHold);
          eventsHold = null;
        }
        if (url === AUDIO && audioHold && audioHold.src === src) {
          closeHold(audioHold);
          audioHold = null;
        }
        setTimeout(syncHolds, 1000);
      };
      function onNamed(ev) {
        if (url === EVENTS && ev.type === "overlay") lastOverlay = ev.data;
        fan({ op: "event", url: url, type: ev.type, data: ev.data }, url);
      }
      names.forEach(function (name) {
        src.addEventListener(name, onNamed);
      });
      src.onmessage = onNamed;
      return bag;
    }

    function wanted(url) {
      return ports.some(function (slot) {
        return slot.want[url] > 0;
      });
    }

    function closeHold(bag) {
      if (bag && bag.src) bag.src.close();
    }

    function syncHolds() {
      if (wanted(EVENTS)) {
        if (!eventsHold) {
          eventsHold = hold(EVENTS, EVENT_NAMES);
          if (eventsHold.dead) fan({ op: "direct", url: EVENTS }, EVENTS);
        }
      } else if (eventsHold) {
        closeHold(eventsHold);
        eventsHold = null;
      }
      if (wanted(AUDIO)) {
        if (!audioHold) {
          audioHold = hold(AUDIO, AUDIO_NAMES);
          if (audioHold.dead) fan({ op: "direct", url: AUDIO }, AUDIO);
        }
      } else if (audioHold) {
        closeHold(audioHold);
        audioHold = null;
      }
    }

    self.onconnect = function (ev) {
      var port = ev.ports[0];
      var slot = { port: port, want: {} };
      slot.want[EVENTS] = 0;
      slot.want[AUDIO] = 0;
      ports.push(slot);
      port.onmessage = function (msg) {
        var data = msg.data || {};
        if (ports.indexOf(slot) < 0) ports.push(slot);
        if (data.op === "sub" && allowed(data.url)) {
          slot.want[data.url] += 1;
          syncHolds();
          var bag = data.url === EVENTS ? eventsHold : audioHold;
          if (bag && bag.dead) {
            port.postMessage({ op: "direct", url: data.url });
          } else if (bag && bag.src.readyState === 1) {
            port.postMessage({ op: "open", url: data.url });
            if (data.url === EVENTS && lastOverlay != null) {
              port.postMessage({
                op: "event",
                url: EVENTS,
                type: "overlay",
                data: lastOverlay,
              });
            }
          }
        } else if (data.op === "unsub" && allowed(data.url)) {
          if (slot.want[data.url] > 0) slot.want[data.url] -= 1;
          syncHolds();
        } else if (data.op === "bye") {
          slot.want[EVENTS] = 0;
          slot.want[AUDIO] = 0;
          ports = ports.filter(function (p) {
            return p !== slot;
          });
          syncHolds();
        }
      };
      port.start();
    };
  }

  function pageMain() {
    var worker = null;
    var workerDead = false;
    var sources = [];

    function getWorker() {
      if (workerDead || typeof SharedWorker === "undefined") return null;
      if (worker) return worker;
      try {
        var created = new SharedWorker(WORKER_URL);
        worker = created;
        created.port.start();
        created.onerror = function () {
          if (worker !== created) return;
          failWorker();
        };
        created.port.onmessage = function (msg) {
          if (worker !== created) return;
          var data = msg.data || {};
          sources.slice().forEach(function (src) {
            src.onWorker(data);
          });
        };
        return worker;
      } catch (_) {
        workerDead = true;
        worker = null;
        return null;
      }
    }

    function failWorker() {
      workerDead = true;
      worker = null;
      sources.slice().forEach(function (src) {
        src.fallback();
      });
    }

    function LiveSource(url) {
      this.url = url;
      this.readyState = 0;
      this.onopen = null;
      this.onerror = null;
      this._ls = Object.create(null);
      this._direct = null;
      this._closed = false;
      this._opened = false;
      sources.push(this);
      var w = getWorker();
      if (!w || !allowed(url)) {
        this.fallback();
        return;
      }
      w.port.postMessage({ op: "sub", url: url });
    }

    LiveSource.CONNECTING = 0;
    LiveSource.OPEN = 1;
    LiveSource.CLOSED = 2;

    LiveSource.prototype.addEventListener = function (type, fn) {
      if (typeof fn !== "function") return;
      if (!this._ls[type]) this._ls[type] = [];
      this._ls[type].push(fn);
      if (this._direct) this._direct.addEventListener(type, fn);
    };

    LiveSource.prototype.close = function () {
      if (this._closed) return;
      this._closed = true;
      this.readyState = 2;
      sources = sources.filter(function (src) {
        return src !== this;
      }, this);
      if (this._direct) {
        this._direct.close();
        this._direct = null;
        return;
      }
      if (worker && allowed(this.url)) {
        try {
          worker.port.postMessage({ op: "unsub", url: this.url });
        } catch (_) {}
      }
    };

    LiveSource.prototype.fallback = function () {
      if (this._closed || this._direct) return;
      if (worker && allowed(this.url)) {
        try {
          worker.port.postMessage({ op: "unsub", url: this.url });
        } catch (_) {}
      }
      var self = this;
      var direct = new EventSource(this.url);
      this._direct = direct;
      this.readyState = direct.readyState;
      Object.keys(this._ls).forEach(function (type) {
        self._ls[type].forEach(function (fn) {
          direct.addEventListener(type, fn);
        });
      });
      direct.onopen = function (ev) {
        self.readyState = 1;
        self._opened = true;
        if (typeof self.onopen === "function") self.onopen(ev);
      };
      direct.onerror = function (ev) {
        self.readyState = direct.readyState;
        if (typeof self.onerror === "function") self.onerror(ev);
      };
    };

    LiveSource.prototype.onWorker = function (data) {
      if (this._closed || this._direct) return;
      if (data.url !== this.url) return;
      if (data.op === "direct") {
        this.fallback();
        return;
      }
      if (data.op === "open") {
        // A second sub on this page fans another open. Reconnect drops
        // readyState first, so a real reopen still reaches onopen.
        if (this.readyState === 1) return;
        this.readyState = 1;
        var openEv = { type: "open", data: "", target: this };
        this._fire("open", openEv);
        if (typeof this.onopen === "function") this.onopen(openEv);
        this._opened = true;
        return;
      }
      if (data.op === "error") {
        this.readyState = data.readyState;
        var errEv = { type: "error", data: "", target: this };
        this._fire("error", errEv);
        if (typeof this.onerror === "function") this.onerror(errEv);
        return;
      }
      if (data.op === "event") {
        this._fire(data.type || "message", {
          type: data.type || "message",
          data: data.data,
          target: this,
        });
      }
    };

    LiveSource.prototype._fire = function (type, ev) {
      var list = this._ls[type];
      if (!list) return;
      list.slice().forEach(function (fn) {
        fn(ev);
      });
    };

    LiveSource.prototype.sleep = function () {
      if (this._closed) return;
      this.readyState = 0;
      this._opened = false;
      if (this._direct) {
        this._direct.close();
        this._direct = null;
        return;
      }
      if (worker && allowed(this.url)) {
        try {
          worker.port.postMessage({ op: "unsub", url: this.url });
        } catch (_) {}
      }
    };

    LiveSource.prototype.wake = function () {
      if (this._closed || this._direct) return;
      var w = getWorker();
      if (!w || !allowed(this.url)) {
        this.fallback();
        return;
      }
      w.port.postMessage({ op: "sub", url: this.url });
    };

    // Overlay opens /api/events from now.js and viz.js. One LiveSource
    // keeps a missing worker from opening two EventSources on that page.
    var eventsPage = null;
    window.JB2Live = {
      open: function (url) {
        if (url === EVENTS) {
          if (!eventsPage || eventsPage._closed) {
            eventsPage = new LiveSource(url);
          }
          return eventsPage;
        }
        return new LiveSource(url);
      },
    };

    // pagehide can be a bfcache freeze, not a real unload. Sleep the worker
    // subs so a closed tab drops its share, then wake the same handles on
    // pageshow. Callers keep the object they already listen on.
    var slept = false;
    window.addEventListener("pagehide", function () {
      slept = true;
      sources.slice().forEach(function (src) {
        src.sleep();
      });
      if (worker) {
        try {
          worker.port.postMessage({ op: "bye" });
        } catch (_) {}
      }
    });
    window.addEventListener("pageshow", function () {
      if (!slept) return;
      slept = false;
      // The freeze may have killed the worker. Drop the old port and connect again.
      if (worker) {
        try {
          worker.port.close();
        } catch (_) {}
      }
      worker = null;
      workerDead = false;
      sources.slice().forEach(function (src) {
        src.wake();
      });
    });
  }
})();
