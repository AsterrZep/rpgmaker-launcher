// ============================================================
//  RPG Maker Launcher - Panel de trucos (MV/MZ)
// ============================================================
// Tecla configurable (por defecto F8) abre/cierra el panel.
// Presets opcionales en cheats-presets.json del juego:
// [{ "name": "...", "gold": 99999, "items": {"1": 5},
//    "variables": {"10": 1}, "switches": {"5": true} }]
// ============================================================
(function () {
  "use strict";
  if (window.__RPG_CHEATS__) return;
  window.__RPG_CHEATS__ = { open: false };

  var cfg = (window.__RPG_CONFIG__ && window.__RPG_CONFIG__.teclas) || {};
  var TOGGLE_KEY = cfg.trucos || "F8";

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
    return (
      (e.key && e.key.toLowerCase() === k) ||
      (e.code && e.code.toLowerCase() === k) ||
      (e.key && e.key.toLowerCase() === k.replace("equal", "=").replace("minus", "-"))
    );
  }

  function party() {
    return typeof $gameParty !== "undefined" ? $gameParty : null;
  }

  function getGold() {
    var p = party();
    if (!p) return 0;
    return typeof p.gold === "function" ? p.gold() : p._gold || 0;
  }

  function setGold(n) {
    var p = party();
    if (!p) return;
    n = Math.max(0, Math.floor(Number(n) || 0));
    if (typeof p.gainGold === "function") p.gainGold(n - getGold());
    else p._gold = n;
  }

  function healParty() {
    var p = party();
    if (!p || typeof p.members !== "function") return;
    p.members().forEach(function (a) {
      if (a && typeof a.recoverAll === "function") a.recoverAll();
    });
  }

  function levelUp(n) {
    var p = party();
    if (!p || typeof p.members !== "function") return;
    p.members().forEach(function (a) {
      if (!a || typeof a.changeExp !== "function") return;
      for (var i = 0; i < n; i++) {
        try { a.changeExp(a.nextLevelExp(), true); } catch (e) { break; }
      }
    });
  }

  function giveItem(id, qty) {
    var p = party();
    if (!p || typeof $dataItems === "undefined") return;
    var item = $dataItems[id];
    if (item && typeof p.gainItem === "function") p.gainItem(item, qty);
  }

  function toggleEncounters() {
    if (typeof $gameSystem === "undefined") return false;
    var enabled = $gameSystem._encounterEnabled !== false;
    if (enabled && typeof $gameSystem.disableEncounter === "function") {
      $gameSystem.disableEncounter();
    } else if (!enabled && typeof $gameSystem.enableEncounter === "function") {
      $gameSystem.enableEncounter();
    } else {
      $gameSystem._encounterEnabled = !enabled;
    }
    return !enabled;
  }

  function applyPreset(preset) {
    if (!preset) return;
    if (typeof preset.gold === "number") setGold(preset.gold);
    if (preset.items) {
      Object.keys(preset.items).forEach(function (id) {
        giveItem(parseInt(id, 10), Number(preset.items[id]) || 0);
      });
    }
    if (preset.variables && typeof $gameVariables !== "undefined") {
      Object.keys(preset.variables).forEach(function (id) {
        $gameVariables.setValue(parseInt(id, 10), preset.variables[id]);
      });
    }
    if (preset.switches && typeof $gameSwitches !== "undefined") {
      Object.keys(preset.switches).forEach(function (id) {
        $gameSwitches.setValue(parseInt(id, 10), !!preset.switches[id]);
      });
    }
  }

  function toast(msg) {
    var el = document.createElement("div");
    el.textContent = msg;
    el.style.cssText =
      "position:fixed;left:50%;bottom:24px;transform:translateX(-50%);" +
      "background:rgba(20,20,30,.92);color:#fff;padding:8px 16px;border-radius:8px;" +
      "font:13px sans-serif;z-index:2147483647;pointer-events:none;";
    document.body.appendChild(el);
    setTimeout(function () { el.remove(); }, 1400);
  }

  var panel = null;

  function buildPanel() {
    panel = document.createElement("div");
    panel.id = "__rpg_cheats_panel";
    panel.style.cssText =
      "position:fixed;top:12px;right:12px;width:250px;z-index:2147483646;" +
      "background:rgba(18,18,26,.96);color:#e8e8f0;border:1px solid #3a3a55;" +
      "border-radius:10px;padding:12px;font:13px/1.4 sans-serif;" +
      "box-shadow:0 8px 30px rgba(0,0,0,.5);user-select:none;";

    panel.innerHTML =
      '<div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;">' +
      '<strong style="color:#a78bfa;">Trucos</strong>' +
      '<button data-act="close" style="background:none;border:none;color:#aaa;font-size:16px;cursor:pointer;">✕</button>' +
      "</div>" +
      '<div style="display:flex;gap:6px;margin-bottom:8px;">' +
      '<input id="__cheat_gold" type="number" min="0" style="flex:1;min-width:0;background:#22223a;color:#fff;border:1px solid #3a3a55;border-radius:6px;padding:4px 6px;" />' +
      '<button data-act="gold" style="background:#7c5cff;color:#fff;border:none;border-radius:6px;padding:4px 10px;cursor:pointer;">Oro</button>' +
      "</div>" +
      '<div style="display:flex;gap:6px;margin-bottom:8px;">' +
      '<input id="__cheat_item" type="number" min="1" placeholder="ID" style="width:56px;background:#22223a;color:#fff;border:1px solid #3a3a55;border-radius:6px;padding:4px 6px;" />' +
      '<input id="__cheat_qty" type="number" min="1" value="1" style="width:56px;background:#22223a;color:#fff;border:1px solid #3a3a55;border-radius:6px;padding:4px 6px;" />' +
      '<button data-act="item" style="flex:1;background:#22223a;color:#fff;border:1px solid #3a3a55;border-radius:6px;padding:4px 8px;cursor:pointer;">Dar objeto</button>' +
      "</div>" +
      '<div style="display:grid;grid-template-columns:1fr 1fr;gap:6px;">' +
      '<button data-act="heal" style="background:#22223a;color:#fff;border:1px solid #3a3a55;border-radius:6px;padding:5px;cursor:pointer;">Curar grupo</button>' +
      '<button data-act="level" style="background:#22223a;color:#fff;border:1px solid #3a3a55;border-radius:6px;padding:5px;cursor:pointer;">+1 nivel</button>' +
      '<button data-act="enc" style="background:#22223a;color:#fff;border:1px solid #3a3a55;border-radius:6px;padding:5px;cursor:pointer;">Encuentros</button>' +
      '<button data-act="maxgold" style="background:#22223a;color:#fff;border:1px solid #3a3a55;border-radius:6px;padding:5px;cursor:pointer;">Oro máx.</button>' +
      "</div>" +
      '<div id="__cheat_presets" style="margin-top:8px;display:flex;flex-direction:column;gap:6px;"></div>';

    panel.addEventListener("click", function (e) {
      var t = e.target;
      var act = t && t.getAttribute && t.getAttribute("data-act");
      if (!act) return;
      if (act === "close") { togglePanel(false); return; }
      if (act === "gold") {
        var g = panel.querySelector("#__cheat_gold");
        setGold(g ? g.value : 0);
        toast("Oro actualizado");
      } else if (act === "maxgold") {
        setGold(99999999);
        toast("Oro al máximo");
      } else if (act === "item") {
        var idEl = panel.querySelector("#__cheat_item");
        var qtyEl = panel.querySelector("#__cheat_qty");
        giveItem(parseInt(idEl && idEl.value, 10) || 1, parseInt(qtyEl && qtyEl.value, 10) || 1);
        toast("Objeto añadido");
      } else if (act === "heal") {
        healParty();
        toast("Grupo curado");
      } else if (act === "level") {
        levelUp(1);
        toast("Nivel +1");
      } else if (act === "enc") {
        var on = toggleEncounters();
        toast(on ? "Encuentros activados" : "Encuentros desactivados");
      }
    });

    // Presets del juego
    var presets = window.__RPG_CHEATS_PRESETS__;
    var box = panel.querySelector("#__cheat_presets");
    if (Array.isArray(presets) && presets.length > 0 && box) {
      presets.forEach(function (preset) {
        if (!preset || !preset.name) return;
        var b = document.createElement("button");
        b.textContent = preset.name;
        b.style.cssText =
          "background:#2a2a44;color:#fff;border:1px solid #4a4a70;border-radius:6px;padding:5px;cursor:pointer;";
        b.addEventListener("click", function () {
          applyPreset(preset);
          toast("Preset aplicado: " + preset.name);
        });
        box.appendChild(b);
      });
    }

    document.body.appendChild(panel);
    var goldInput = panel.querySelector("#__cheat_gold");
    if (goldInput) goldInput.value = String(getGold());
  }

  function togglePanel(force) {
    var want = typeof force === "boolean" ? force : !window.__RPG_CHEATS__.open;
    window.__RPG_CHEATS__.open = want;
    if (want) {
      if (!panel) buildPanel();
      else panel.style.display = "";
    } else if (panel) {
      panel.style.display = "none";
    }
  }

  document.addEventListener("keydown", function (e) {
    if (matches(TOGGLE_KEY, e)) {
      e.preventDefault();
      e.stopPropagation();
      togglePanel();
    }
  }, true);
})();
