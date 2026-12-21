// ============================================================
//  RPG Maker Launcher - Atajos de teclado (MV/MZ)
// ============================================================
// Usa las teclas de la configuración del lanzador:
// recargar, pantalla completa, FPS, captura y zoom.
// ============================================================
(function () {
  "use strict";
  if (window.__RPG_BROWSERKEYS__) return;
  window.__RPG_BROWSERKEYS__ = { zoom: 1, fps: false };

  var cfg = (window.__RPG_CONFIG__ && window.__RPG_CONFIG__.teclas) || {};
  var KEYS = {
    recargar: cfg.recargar || "F5",
    fps: cfg.fps || "F9",
    captura: cfg.captura || "F12",
    pantalla_completa: cfg.pantalla_completa || "F11",
    salir_pantalla_completa: cfg.salir_pantalla_completa || "Escape",
    zoom_in: cfg.zoom_in || "Control+equal",
    zoom_out: cfg.zoom_out || "Control+minus",
    zoom_0: cfg.zoom_0 || "Control+0"
  };

  function matches(combo, e) {
    var parts = String(combo).split("+");
    var key = parts.pop();
    var needCtrl = parts.indexOf("Control") >= 0;
    var needShift = parts.indexOf("Shift") >= 0;
    var needAlt = parts.indexOf("Alt") >= 0;
    if (needCtrl !== e.ctrlKey) return false;
    if (needShift !== e.shiftKey) return false;
    if (needAlt !== e.altKey) return false;
    var k = key.toLowerCase();
    var ek = (e.key || "").toLowerCase();
    var ec = (e.code || "").toLowerCase();
    if (ek === k || ec === k) return true;
    if (k === "equal" && (ek === "=" || ek === "+")) return true;
    if (k === "minus" && (ek === "-" || ek === "_")) return true;
    return false;
  }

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

  function isFullscreen() {
    return !!(document.fullscreenElement || document.webkitFullscreenElement);
  }

  function toggleFullscreen() {
    var el = document.documentElement;
    if (isFullscreen()) {
      if (document.exitFullscreen) document.exitFullscreen();
      else if (document.webkitExitFullscreen) document.webkitExitFullscreen();
    } else {
      if (el.requestFullscreen) el.requestFullscreen().catch(function () {});
      else if (el.webkitRequestFullscreen) el.webkitRequestFullscreen();
    }
  }

  function applyZoom(z) {
    z = Math.max(0.5, Math.min(3, Math.round(z * 100) / 100));
    window.__RPG_BROWSERKEYS__.zoom = z;
    try {
      document.documentElement.style.zoom = z === 1 ? "" : String(z);
    } catch (e) {}
    toast("Zoom " + Math.round(z * 100) + "%");
  }

  // ── Contador de FPS ───────────────────────────────────────
  var fpsEl = null;
  var fpsRaf = null;
  var fpsLast = 0;
  var fpsFrames = 0;

  function fpsLoop(ts) {
    if (!window.__RPG_BROWSERKEYS__.fps) return;
    if (!fpsLast) fpsLast = ts;
    fpsFrames++;
    if (ts - fpsLast >= 500) {
      var fps = Math.round((fpsFrames * 1000) / (ts - fpsLast));
      if (fpsEl) fpsEl.textContent = fps + " FPS";
      fpsFrames = 0;
      fpsLast = ts;
    }
    fpsRaf = requestAnimationFrame(fpsLoop);
  }

  function toggleFps() {
    window.__RPG_BROWSERKEYS__.fps = !window.__RPG_BROWSERKEYS__.fps;
    if (window.__RPG_BROWSERKEYS__.fps) {
      if (!fpsEl) {
        fpsEl = document.createElement("div");
        fpsEl.style.cssText =
          "position:fixed;right:8px;top:8px;z-index:2147483645;" +
          "background:rgba(0,0,0,.55);color:#7CFC9A;padding:3px 8px;" +
          "border-radius:6px;font:bold 12px monospace;pointer-events:none;";
        document.body.appendChild(fpsEl);
      }
      fpsEl.style.display = "";
      fpsLast = 0;
      fpsFrames = 0;
      fpsRaf = requestAnimationFrame(fpsLoop);
    } else {
      if (fpsEl) fpsEl.style.display = "none";
      if (fpsRaf) cancelAnimationFrame(fpsRaf);
    }
  }

  // ── Captura de pantalla ───────────────────────────────────
  function screenshot() {
    try {
      var canvases = document.querySelectorAll("canvas");
      var best = null;
      for (var i = 0; i < canvases.length; i++) {
        var c = canvases[i];
        if (!best || c.width * c.height > best.width * best.height) best = c;
      }
      if (!best) { toast("No hay canvas para capturar"); return; }
      var url = best.toDataURL("image/png");
      var a = document.createElement("a");
      a.href = url;
      a.download = "screenshot-" + Date.now() + ".png";
      document.body.appendChild(a);
      a.click();
      a.remove();
      toast("Captura guardada");
    } catch (e) {
      toast("No se pudo capturar la pantalla");
    }
  }

  document.addEventListener("keydown", function (e) {
    if (matches(KEYS.recargar, e)) {
      e.preventDefault();
      location.reload();
    } else if (matches(KEYS.pantalla_completa, e)) {
      e.preventDefault();
      toggleFullscreen();
    } else if (matches(KEYS.salir_pantalla_completa, e)) {
      if (isFullscreen()) {
        e.preventDefault();
        toggleFullscreen();
      }
    } else if (matches(KEYS.fps, e)) {
      e.preventDefault();
      toggleFps();
    } else if (matches(KEYS.captura, e)) {
      e.preventDefault();
      screenshot();
    } else if (matches(KEYS.zoom_in, e)) {
      e.preventDefault();
      applyZoom(window.__RPG_BROWSERKEYS__.zoom + 0.1);
    } else if (matches(KEYS.zoom_out, e)) {
      e.preventDefault();
      applyZoom(window.__RPG_BROWSERKEYS__.zoom - 0.1);
    } else if (matches(KEYS.zoom_0, e)) {
      e.preventDefault();
      applyZoom(1);
    }
  }, true);
})();
