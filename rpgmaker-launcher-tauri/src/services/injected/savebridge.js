// ============================================================
//  RPG Maker Launcher - Save Bridge (inyectado en juegos MV/MZ)
// ============================================================
// Sincroniza las partidas del juego con la carpeta save/ del
// servidor local (/__save/*) para que el editor de partidas
// del lanzador pueda leerlas y editarlas.
//
// - MV: localStorage (LZString) <-> archivo JSON en save/
// - MZ: localforage (Uint8Array zlib) <-> archivo binario en save/
// ============================================================
(function () {
  "use strict";
  if (window.__RPG_SAVEBRIDGE__) return;
  window.__RPG_SAVEBRIDGE__ = { ready: false, mode: null };

  function b64ToBytes(b64) {
    var bin = atob(b64);
    var out = new Uint8Array(bin.length);
    for (var i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }

  function bytesToText(bytes) {
    if (typeof TextDecoder !== "undefined") {
      return new TextDecoder("utf-8").decode(bytes);
    }
    var s = "";
    for (var i = 0; i < bytes.length; i++) s += String.fromCharCode(bytes[i]);
    return decodeURIComponent(escape(s));
  }

  function textToBytes(text) {
    if (typeof TextEncoder !== "undefined") return new TextEncoder().encode(text);
    var utf8 = unescape(encodeURIComponent(text));
    var out = new Uint8Array(utf8.length);
    for (var i = 0; i < utf8.length; i++) out[i] = utf8.charCodeAt(i);
    return out;
  }

  function saveUrl(name) {
    return "/__save/" + encodeURIComponent(name);
  }

  function postSave(name, body) {
    return fetch(saveUrl(name), { method: "POST", body: body }).catch(function () {});
  }

  function deleteSave(name) {
    return fetch(saveUrl(name), { method: "DELETE" }).catch(function () {});
  }

  function fetchAll() {
    return fetch("/__save/__all")
      .then(function (r) { return r.ok ? r.json() : {}; })
      .catch(function () { return {}; });
  }

  function whenReady(check, cb) {
    if (check()) { cb(); return; }
    setTimeout(function () { whenReady(check, cb); }, 50);
  }

  // ── RPG Maker MV ──────────────────────────────────────────
  function setupMV() {
    var origSave = StorageManager.saveToLocalFile;
    var origRemove = StorageManager.removeLocalFile;

    StorageManager.saveToLocalFile = function (savefileId, json) {
      origSave.call(this, savefileId, json);
      try {
        var key = this.filePath(savefileId);
        postSave(key, textToBytes(json));
      } catch (e) {}
    };

    StorageManager.removeLocalFile = function (savefileId) {
      origRemove.call(this, savefileId);
      try {
        deleteSave(this.filePath(savefileId));
      } catch (e) {}
    };

    // Esperar a que LZString esté cargado (lo usa el juego)
    whenReady(function () { return typeof LZString !== "undefined"; }, function () {
      fetchAll().then(function (all) {
        var serverKeys = {};
        Object.keys(all).forEach(function (name) {
          serverKeys[name] = true;
          try {
            var text = bytesToText(b64ToBytes(all[name]));
            localStorage.setItem(name, LZString.compressToBase64(text));
          } catch (e) {}
        });

        // Subir partidas locales que aún no estén en el servidor
        try {
          for (var i = 0; i < localStorage.length; i++) {
            var key = localStorage.key(i);
            if (!key || key.indexOf("RPG ") !== 0 || serverKeys[key]) continue;
            var raw = localStorage.getItem(key);
            if (!raw) continue;
            var json = LZString.decompressFromBase64(raw);
            if (json) postSave(key, textToBytes(json));
          }
        } catch (e) {}
      });
    });
  }

  // ── RPG Maker MZ ──────────────────────────────────────────
  function setupMZ() {
    var origSave = StorageManager.saveToLocalFile;
    var origLoad = StorageManager.loadFromLocalFile;
    var origRemove = StorageManager.removeLocalFile;
    var origExists = StorageManager.localFileExists;
    var hydrating = false;

    function nameFor(id) {
      try {
        if (typeof StorageManager.savefileName === "function") {
          return StorageManager.savefileName(id);
        }
      } catch (e) {}
      if (id < 0) return "config";
      if (id === 0) return "global";
      return "file" + id;
    }

    function idFor(name) {
      if (name === "config") return -1;
      if (name === "global") return 0;
      var m = /^file(\d+)$/.exec(name);
      return m ? parseInt(m[1], 10) : null;
    }

    StorageManager.saveToLocalFile = function (savefileId, zip) {
      var p = origSave.call(this, savefileId, zip);
      if (!hydrating) {
        try {
          var bytes = zip instanceof Uint8Array ? zip : new Uint8Array(zip);
          postSave(nameFor(savefileId), bytes);
        } catch (e) {}
      }
      return p;
    };

    StorageManager.loadFromLocalFile = function (savefileId) {
      var self = this;
      return Promise.resolve(origLoad.call(this, savefileId)).then(function (data) {
        if (data) return data;
        return fetch(saveUrl(nameFor(savefileId)))
          .then(function (r) {
            if (!r.ok) return null;
            return r.arrayBuffer().then(function (buf) {
              var bytes = new Uint8Array(buf);
              hydrating = true;
              return Promise.resolve(origSave.call(self, savefileId, bytes))
                .catch(function () {})
                .then(function () {
                  hydrating = false;
                  return bytes;
                });
            });
          })
          .catch(function () { return null; });
      });
    };

    StorageManager.removeLocalFile = function (savefileId) {
      var p = origRemove.call(this, savefileId);
      try {
        deleteSave(nameFor(savefileId));
      } catch (e) {}
      return p;
    };

    StorageManager.localFileExists = function (savefileId) {
      var self = this;
      return Promise.resolve(origExists.call(this, savefileId)).then(function (exists) {
        if (exists) return true;
        return fetch(saveUrl(nameFor(savefileId)), { method: "HEAD" })
          .then(function (r) { return r.ok; })
          .catch(function () { return false; });
      });
    };

    // Hidratar localforage desde el servidor
    fetchAll().then(function (all) {
      Object.keys(all).forEach(function (name) {
        var id = idFor(name);
        if (id === null) return;
        try {
          var bytes = b64ToBytes(all[name]);
          hydrating = true;
          Promise.resolve(origSave.call(StorageManager, id, bytes))
            .catch(function () {})
            .then(function () { hydrating = false; });
        } catch (e) {
          hydrating = false;
        }
      });
    });
  }

  whenReady(function () { return typeof StorageManager !== "undefined"; }, function () {
    var isMZ =
      typeof StorageManager.forage === "function" ||
      typeof StorageManager.savefileName === "function";
    window.__RPG_SAVEBRIDGE__.mode = isMZ ? "mz" : "mv";
    if (isMZ) setupMZ();
    else setupMV();
    window.__RPG_SAVEBRIDGE__.ready = true;
  });
})();
