// ============================================================
//  Traducción en vivo para RPG Maker MV/MZ
// ============================================================
// Consulta /__live/translations cada 1,5 s (solo descarga los
// pares cuando cambia la versión) y aplica las traducciones a
// los datos ya cargados en memoria, sin reiniciar el juego.
// El engranaje de arriba a la derecha fuerza una actualización.
// ============================================================
(function () {
  'use strict';

  var cfg = window.__RPG_CONFIG__ || {};
  var lang = (cfg.general && cfg.general.lang) || 'es';
  var lastVersion = null;
  var appliedVersion = null;
  var dict = null;
  var needsApply = false;
  var toastTimer = null;

  var DATA_GLOBALS = [
    '$dataSystem', '$dataMap', '$dataMapInfos', '$dataActors', '$dataClasses',
    '$dataSkills', '$dataItems', '$dataWeapons', '$dataArmors', '$dataEnemies',
    '$dataTroops', '$dataStates', '$dataAnimations', '$dataTilesets',
    '$dataCommonEvents'
  ];

  function msg(es, en) {
    return lang === 'en' ? en : es;
  }

  function toast(text) {
    try {
      var el = document.getElementById('rpg-live-tr-toast');
      if (!el) {
        el = document.createElement('div');
        el.id = 'rpg-live-tr-toast';
        el.style.cssText = [
          'position:fixed', 'left:50%', 'bottom:18px', 'transform:translateX(-50%)',
          'z-index:100000', 'padding:6px 12px', 'border-radius:8px',
          'background:rgba(15,23,42,.9)', 'color:#fff', 'font:12px/1.3 sans-serif',
          'pointer-events:none', 'opacity:0', 'transition:opacity .2s',
          'box-shadow:0 4px 14px rgba(0,0,0,.35)'
        ].join(';');
        (document.body || document.documentElement).appendChild(el);
      }
      el.textContent = text;
      el.style.opacity = '1';
      if (toastTimer) clearTimeout(toastTimer);
      toastTimer = setTimeout(function () {
        el.style.opacity = '0';
      }, 2600);
    } catch (e) {}
  }

  function buildDict(pairs) {
    var d = Object.create(null);
    if (!pairs) return d;
    for (var i = 0; i < pairs.length; i++) {
      var p = pairs[i];
      if (p && typeof p[0] === 'string' && typeof p[1] === 'string' && p[0] && p[1]) {
        d[p[0]] = p[1];
      }
    }
    return d;
  }

  function translate(s) {
    if (dict && Object.prototype.hasOwnProperty.call(dict, s)) return dict[s];
    return s;
  }

  function dataLoaded() {
    return Boolean(window.$dataSystem || window.$dataMap);
  }

  function applyToData() {
    if (!dict || !dataLoaded()) return 0;
    var seen = typeof WeakSet === 'function' ? new WeakSet() : null;

    function walk(obj, depth) {
      if (!obj || typeof obj !== 'object' || depth > 14) return 0;
      if (seen) {
        if (seen.has(obj)) return 0;
        seen.add(obj);
      }
      var count = 0;
      if (Object.prototype.toString.call(obj) === '[object Array]') {
        for (var i = 0; i < obj.length; i++) {
          var v = obj[i];
          if (typeof v === 'string') {
            var t = translate(v);
            if (t !== v) { obj[i] = t; count++; }
          } else if (v && typeof v === 'object') {
            count += walk(v, depth + 1);
          }
        }
        return count;
      }
      for (var k in obj) {
        if (!Object.prototype.hasOwnProperty.call(obj, k)) continue;
        var val;
        try { val = obj[k]; } catch (e) { continue; }
        if (typeof val === 'string') {
          var t2 = translate(val);
          if (t2 !== val) {
            try { obj[k] = t2; count++; } catch (e) {}
          }
        } else if (val && typeof val === 'object') {
          count += walk(val, depth + 1);
        }
      }
      return count;
    }

    var total = 0;
    try {
      for (var i = 0; i < DATA_GLOBALS.length; i++) {
        var name = DATA_GLOBALS[i];
        var data;
        try { data = window[name]; } catch (e) { continue; }
        if (data && typeof data === 'object') total += walk(data, 0);
      }
      if (window.$gameMap && typeof window.$gameMap.data === 'function') {
        try { total += walk(window.$gameMap.data(), 0); } catch (e) {}
      }
    } catch (e) {}
    return total;
  }

  function applyPending(showToast) {
    if (!needsApply || !dict || !dataLoaded()) return 0;
    var n = applyToData();
    needsApply = false;
    appliedVersion = lastVersion;
    if (showToast !== false && n > 0) {
      toast(msg('Traducción actualizada (' + n + ')', 'Translations updated (' + n + ')'));
    }
    return n;
  }

  function fetchLive() {
    if (typeof fetch !== 'function') return;
    var url = '/__live/translations';
    if (lastVersion !== null) url += '?since=' + encodeURIComponent(String(lastVersion));
    fetch(url, { cache: 'no-store' })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (data) {
        if (!data) return;
        if (data.unchanged) {
          applyPending(true);
          return;
        }
        if (typeof data.version !== 'undefined') lastVersion = data.version;
        if (Object.prototype.toString.call(data.pairs) === '[object Array]') {
          dict = buildDict(data.pairs);
          needsApply = true;
          applyPending(true);
        }
      })
      .catch(function () {});
  }

  function manualApply() {
    if (typeof fetch !== 'function') return;
    fetch('/__live/translations', { cache: 'no-store' })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (data) {
        if (!data) return;
        if (typeof data.version !== 'undefined') lastVersion = data.version;
        if (!data.pairs || !data.pairs.length) {
          toast(msg('Aún no hay traducciones guardadas', 'No saved translations yet'));
          return;
        }
        if (data.version === appliedVersion) {
          toast(msg('La traducción ya está aplicada', 'Translation is already applied'));
          return;
        }
        dict = buildDict(data.pairs);
        needsApply = true;
        if (!dataLoaded()) {
          toast(msg('Los datos del juego aún no están cargados', 'Game data is not loaded yet'));
          return;
        }
        applyPending(true);
      })
      .catch(function () {});
  }

  function addGearButton() {
    try {
      if (document.getElementById('rpg-live-tr-btn')) return;
      var btn = document.createElement('div');
      btn.id = 'rpg-live-tr-btn';
      btn.textContent = '⚙';
      btn.title = msg('Aplicar traducción', 'Apply translation');
      btn.style.cssText = [
        'position:fixed', 'top:8px', 'right:8px', 'z-index:99999',
        'width:30px', 'height:30px', 'border-radius:50%',
        'background:rgba(0,0,0,.45)', 'color:#fff',
        'display:flex', 'align-items:center', 'justify-content:center',
        'cursor:pointer', 'font:16px/1 sans-serif', 'opacity:.35',
        'transition:opacity .2s', 'user-select:none',
        'box-shadow:0 2px 8px rgba(0,0,0,.3)'
      ].join(';');
      btn.addEventListener('mouseenter', function () { btn.style.opacity = '1'; });
      btn.addEventListener('mouseleave', function () { btn.style.opacity = '.35'; });
      btn.addEventListener('click', function (e) {
        e.stopPropagation();
        manualApply();
      });
      (document.body || document.documentElement).appendChild(btn);
    } catch (e) {}
  }

  function start() {
    addGearButton();
    // Pequeña espera para que el juego cargue sus datos base.
    setTimeout(function () {
      fetchLive();
      setInterval(fetchLive, 1500);
    }, 600);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start);
  } else {
    start();
  }
})();
