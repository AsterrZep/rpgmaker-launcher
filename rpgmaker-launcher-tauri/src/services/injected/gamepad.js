// ============================================================
//  RPG Maker Launcher - Controles táctiles (MV/MZ)
// ============================================================
// Muestra un mando virtual en pantallas táctiles (Android/móvil)
// y un botón flotante para mostrarlo/ocultarlo en escritorio.
// Envía eventos de teclado que RPG Maker ya entiende.
// ============================================================
(function () {
  "use strict";
  if (window.__RPG_GAMEPAD__) return;
  window.__RPG_GAMEPAD__ = { visible: false };

  var KEYS = {
    up: { key: "ArrowUp", code: "ArrowUp", keyCode: 38 },
    down: { key: "ArrowDown", code: "ArrowDown", keyCode: 40 },
    left: { key: "ArrowLeft", code: "ArrowLeft", keyCode: 37 },
    right: { key: "ArrowRight", code: "ArrowRight", keyCode: 39 },
    ok: { key: "Enter", code: "Enter", keyCode: 13 },
    cancel: { key: "Escape", code: "Escape", keyCode: 27 },
    dash: { key: "Shift", code: "ShiftLeft", keyCode: 16 }
  };

  function sendKey(type, info) {
    var ev;
    try {
      ev = new KeyboardEvent(type, {
        key: info.key,
        code: info.code,
        bubbles: true,
        cancelable: true
      });
    } catch (e) {
      ev = document.createEvent("Event");
      ev.initEvent(type, true, true);
    }
    try {
      Object.defineProperty(ev, "keyCode", { get: function () { return info.keyCode; } });
      Object.defineProperty(ev, "which", { get: function () { return info.keyCode; } });
    } catch (e) {}
    document.dispatchEvent(ev);
  }

  function makeButton(label, info, style) {
    var b = document.createElement("div");
    b.textContent = label;
    b.style.cssText =
      "position:absolute;display:flex;align-items:center;justify-content:center;" +
      "background:rgba(255,255,255,.16);border:1px solid rgba(255,255,255,.35);" +
      "color:#fff;font:bold 16px sans-serif;border-radius:12px;" +
      "touch-action:none;user-select:none;-webkit-user-select:none;" +
      "backdrop-filter:blur(2px);" + style;
    var pressed = false;
    function down(e) {
      e.preventDefault();
      if (pressed) return;
      pressed = true;
      b.style.background = "rgba(255,255,255,.4)";
      sendKey("keydown", info);
    }
    function up(e) {
      if (e) e.preventDefault();
      if (!pressed) return;
      pressed = false;
      b.style.background = "rgba(255,255,255,.16)";
      sendKey("keyup", info);
    }
    b.addEventListener("pointerdown", down);
    b.addEventListener("pointerup", up);
    b.addEventListener("pointercancel", up);
    b.addEventListener("pointerleave", up);
    b.addEventListener("contextmenu", function (e) { e.preventDefault(); });
    return b;
  }

  var pad = null;

  function buildPad() {
    pad = document.createElement("div");
    pad.id = "__rpg_gamepad";
    pad.style.cssText =
      "position:fixed;inset:0;z-index:2147483640;pointer-events:none;" +
      "font-family:sans-serif;";

    // D-pad (abajo izquierda)
    var dpad = document.createElement("div");
    dpad.style.cssText =
      "position:absolute;left:18px;bottom:18px;width:156px;height:156px;pointer-events:none;";
    var size = "48px";
    dpad.appendChild(makeButton("▲", KEYS.up, "left:54px;top:0;width:" + size + ";height:" + size + ";pointer-events:auto;"));
    dpad.appendChild(makeButton("▼", KEYS.down, "left:54px;bottom:0;width:" + size + ";height:" + size + ";pointer-events:auto;"));
    dpad.appendChild(makeButton("◀", KEYS.left, "left:0;top:54px;width:" + size + ";height:" + size + ";pointer-events:auto;"));
    dpad.appendChild(makeButton("▶", KEYS.right, "right:0;top:54px;width:" + size + ";height:" + size + ";pointer-events:auto;"));

    // Botones A/B (abajo derecha)
    var actions = document.createElement("div");
    actions.style.cssText =
      "position:absolute;right:18px;bottom:18px;width:170px;height:156px;pointer-events:none;";
    actions.appendChild(makeButton("A", KEYS.ok, "right:0;bottom:44px;width:62px;height:62px;border-radius:50%;pointer-events:auto;"));
    actions.appendChild(makeButton("B", KEYS.cancel, "right:68px;bottom:0;width:54px;height:54px;border-radius:50%;pointer-events:auto;"));
    actions.appendChild(makeButton("⇧", KEYS.dash, "right:78px;bottom:78px;width:44px;height:44px;border-radius:50%;pointer-events:auto;"));

    pad.appendChild(dpad);
    pad.appendChild(actions);
    document.body.appendChild(pad);
  }

  function setVisible(v) {
    window.__RPG_GAMEPAD__.visible = v;
    if (v) {
      if (!pad) buildPad();
      pad.style.display = "";
    } else if (pad) {
      pad.style.display = "none";
    }
    var toggle = document.getElementById("__rpg_gamepad_toggle");
    if (toggle) toggle.textContent = v ? "✕" : "🎮";
  }

  function addToggle() {
    var t = document.createElement("div");
    t.id = "__rpg_gamepad_toggle";
    t.textContent = "🎮";
    t.style.cssText =
      "position:fixed;left:8px;top:8px;z-index:2147483641;width:34px;height:34px;" +
      "display:flex;align-items:center;justify-content:center;font-size:16px;" +
      "background:rgba(0,0,0,.45);color:#fff;border-radius:8px;cursor:pointer;" +
      "user-select:none;-webkit-user-select:none;touch-action:none;";
    t.addEventListener("click", function (e) {
      e.preventDefault();
      setVisible(!window.__RPG_GAMEPAD__.visible);
    });
    document.body.appendChild(t);
  }

  function init() {
    addToggle();
    var touch =
      "ontouchstart" in window ||
      (navigator.maxTouchPoints && navigator.maxTouchPoints > 0) ||
      (window.matchMedia && window.matchMedia("(pointer: coarse)").matches);
    setVisible(!!touch);
  }

  if (document.body) init();
  else document.addEventListener("DOMContentLoaded", init);
})();
