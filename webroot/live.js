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
  var WORKER_URL = "/live.js?v=20261221a";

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
      };
      function onNamed(ev) {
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
        if (data.op === "sub" && allowed(data.url)) {
          slot.want[data.url] += 1;
          syncHolds();
          var bag = data.url === EVENTS ? eventsHold : audioHold;
          if (bag && bag.dead) {
            port.postMessage({ op: "direct", url: data.url });
          } else if (bag && bag.src.readyState === 1) {
            port.postMessage({ op: "open", url: data.url });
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
        worker = new SharedWorker(WORKER_URL);
        worker.port.start();
        worker.onerror = function () {
          failWorker();
        };
        worker.port.onmessage = function (msg) {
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

    window.JB2Live = {
      open: function (url) {
        return new LiveSource(url);
      },
    };

    window.addEventListener("pagehide", function () {
      sources.slice().forEach(function (src) {
        src.close();
      });
      if (worker) {
        try {
          worker.port.postMessage({ op: "bye" });
        } catch (_) {}
      }
    });
  }
})();
