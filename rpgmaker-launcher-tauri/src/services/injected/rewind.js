// ============================================================
//  RPG Maker Launcher - Rewind / Save States (MV/MZ)
// ============================================================
// F6: guarda un estado en memoria (pila de hasta 5).
// F7: carga el último estado guardado.
// Usa la serialización nativa del juego (JsonEx + DataManager).
// ============================================================
(function () {
  "use strict";
  if (window.__RPG_REWIND__) return;
  window.__RPG_REWIND__ = { ready: true, stack: [] };

  var MAX_STATES = 5;

  function toast(msg) {
    var el = document.createElement("div");
    el.textContent = msg;
    el.style.cssText =
      "position:fixed;left:50%;bottom:24px;transform:translateX(-50%);" +
      "background:rgba(20,20,30,.92);color:#fff;padding:8px 16px;border-radius:8px;" +
      "font:13px sans-serif;z-index:2147483647;pointer-events:none;";
    document.body.appendChild(el);
    setTimeout(function () { el.remove(); }, 1200);
  }

  function canSnapshot() {
    return (
      typeof DataManager !== "undefined" &&
      typeof JsonEx !== "undefined" &&
      typeof DataManager.makeSaveContents === "function" &&
      typeof DataManager.extractSaveContents === "function"
    );
  }

  function saveState() {
    if (!canSnapshot()) { toast("Rewind no disponible"); return; }
    try {
      var contents = DataManager.makeSaveContents();
      var json = JsonEx.stringify(contents);
      window.__RPG_REWIND__.stack.push(json);
      if (window.__RPG_REWIND__.stack.length > MAX_STATES) {
        window.__RPG_REWIND__.stack.shift();
      }
      toast("Estado guardado (" + window.__RPG_REWIND__.stack.length + "/" + MAX_STATES + ")");
    } catch (e) {
      toast("No se pudo guardar el estado");
    }
  }

  function loadState() {
    if (!canSnapshot()) { toast("Rewind no disponible"); return; }
    var stack = window.__RPG_REWIND__.stack;
    if (stack.length === 0) { toast("No hay estados guardados"); return; }
    try {
      var json = stack.pop();
      var contents = JsonEx.parse(json);
      DataManager.extractSaveContents(contents);
      if (typeof SceneManager !== "undefined" && typeof Scene_Map !== "undefined") {
        SceneManager.goto(Scene_Map);
      }
      toast("Estado restaurado");
    } catch (e) {
      toast("No se pudo restaurar el estado");
    }
  }

  document.addEventListener("keydown", function (e) {
    if (e.key === "F6" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      e.stopPropagation();
      saveState();
    } else if (e.key === "F7" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      e.stopPropagation();
      loadState();
    }
  }, true);
})();
