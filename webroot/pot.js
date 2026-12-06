// BotGuard GVS poToken helpers. Must run on a youtube.com origin.
function loadBotGuard(challengeData) {
  this.vm = this[challengeData.globalName];
  this.program = challengeData.program;
  this.vmFunctions = {};
  if (!this.vm) throw new Error("botguard: VM missing");
  if (!this.vm.a) throw new Error("botguard: no program loader");
  const self = this;
  this.syncSnapshotFunction = this.vm.a(
    this.program,
    function (asyncSnapshotFunction) {
      self.vmFunctions = { asyncSnapshotFunction: asyncSnapshotFunction };
    },
    true,
    this.userInteractionElement,
    function () {},
    [[], []]
  )[0];
  return new Promise(function (resolve, reject) {
    let i = 0;
    const id = setInterval(function () {
      if (self.vmFunctions.asyncSnapshotFunction) {
        clearInterval(id);
        resolve(self);
      } else if (i >= 10000) {
        clearInterval(id);
        reject(new Error("botguard: snapshot timeout"));
      }
      i += 1;
    }, 1);
  });
}

function snapshot(args) {
  const self = this;
  return new Promise(function (resolve, reject) {
    if (!self.vmFunctions.asyncSnapshotFunction) {
      return reject(new Error("botguard: no snapshot"));
    }
    self.vmFunctions.asyncSnapshotFunction(function (response) {
      resolve(response);
    }, [
      args.contentBinding,
      args.signedTimestamp,
      args.webPoSignalOutput,
      args.skipPrivacyBuffer,
    ]);
  });
}

function runBotGuard(challengeData) {
  if (!document.body) {
    throw new Error(
      "botguard: no html host=" + location.hostname + " type=" + document.contentType
    );
  }
  if (!window[challengeData.globalName] || !window[challengeData.globalName].a) {
    throw new Error(
      "botguard: VM missing host=" + location.hostname + " name=" + challengeData.globalName
    );
  }
  if (!window.userInteractionElement) {
    const el = document.createElement("div");
    document.body.appendChild(el);
    window.userInteractionElement = el;
  }
  const webPoSignalOutput = [];
  return loadBotGuard
    .call(window, {
      globalName: challengeData.globalName,
      program: challengeData.program,
    })
    .then(function () {
      return snapshot.call(window, {
        webPoSignalOutput: webPoSignalOutput,
        contentBinding: challengeData.videoId || undefined,
      });
    })
    .then(function (botguardResponse) {
      window.__webPoSignalOutput = webPoSignalOutput;
      return { webPoSignalOutput: webPoSignalOutput, botguardResponse: botguardResponse };
    });
}

async function obtainPoToken(webPoSignalOutput, integrityToken, identifier) {
  const getMinter = webPoSignalOutput && webPoSignalOutput[0];
  if (!getMinter) throw new Error("botguard: no minter");
  let mintCallback = getMinter(integrityToken);
  if (mintCallback && typeof mintCallback.then === "function") {
    mintCallback = await mintCallback;
  }
  if (typeof mintCallback !== "function") throw new Error("botguard: mint failed");
  let result = mintCallback(identifier);
  if (result && typeof result.then === "function") {
    result = await result;
  }
  if (!(result instanceof Uint8Array)) throw new Error("botguard: bad pot");
  return result;
}

function u8ToB64Url(u8) {
  let bin = "";
  for (let i = 0; i < u8.length; i++) bin += String.fromCharCode(u8[i]);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
}

function stringToU8(s) {
  return new TextEncoder().encode(String(s));
}

window.jb2PotJob = async function (payload) {
  if (payload && payload.op === "botguard") {
    const out = await runBotGuard({
      globalName: payload.globalName,
      program: payload.program,
      videoId: payload.videoId,
    });
    const bg = out.botguardResponse;
    const botguard = typeof bg === "string" ? bg : JSON.stringify(bg || "");
    if (!botguard || botguard === '""' || botguard === "undefined") {
      throw new Error(
        "botguard: empty snapshot host=" +
          location.hostname +
          " vm=" +
          typeof window[(payload.challenge && payload.challenge.globalName) || ""]
      );
    }
    return {
      botguard: botguard,
      host: location.href,
      keys: payload && Object.keys(payload).join(","),
    };
  }
  if (payload && payload.op === "pot") {
    const integrity = new Uint8Array(payload.integrityBytes || []);
    const id = String(payload.videoId || "");
    const u8 = await obtainPoToken(window.__webPoSignalOutput, integrity, stringToU8(id));
    return { pot: u8ToB64Url(u8) };
  }
  throw new Error("botguard: unknown job");
};
