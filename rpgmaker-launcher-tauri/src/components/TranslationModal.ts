import { api, Game, TranslationEntry, TranslationView } from '../api';
import { getLang, t } from '../i18n';
import { toasts } from './Toasts';

const isTauri = Boolean((window as any).__TAURI_INTERNALS__);
const PAGE_SIZE = 80;

interface DialogFilter {
  name: string;
  extensions: string[];
}

async function pickFile(title: string, filters: DialogFilter[]): Promise<string | null> {
  if (!isTauri) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const sel = (await open({ multiple: false, title, filters })) as unknown;
  if (typeof sel === 'string') return sel;
  if (Array.isArray(sel) && typeof sel[0] === 'string') return sel[0];
  return null;
}

async function saveFile(title: string, defaultPath: string, filters: DialogFilter[]): Promise<string | null> {
  if (!isTauri) return null;
  const { save } = await import('@tauri-apps/plugin-dialog');
  const sel = (await save({ title, defaultPath, filters })) as unknown;
  return typeof sel === 'string' ? sel : null;
}

function esc(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

export class TranslationModal {
  private game: Game;
  private modalEl: HTMLElement | null = null;
  private view: TranslationView | null = null;
  private entries: TranslationEntry[] = [];
  private supported = false;
  private unsupportedMsg = '';

  private filter: 'all' | 'pending' | 'translated' = 'all';
  private search = '';
  private limit = PAGE_SIZE;
  private dirty = false;
  private translating = false;
  private progressText = '';
  private targetLang = 'es';
  private unlistenProgress: (() => void) | null = null;

  constructor(game: Game) {
    this.game = game;
  }

  public async open(): Promise<void> {
    this.modalEl = document.createElement('div');
    this.modalEl.className = 'fixed inset-0 z-50 flex items-center justify-center p-4 bg-background/80 select-none';
    this.modalEl.innerHTML = `
      <div class="relative w-full max-w-[1000px] h-[86vh] max-h-[92vh] bg-surface-container border border-border rounded-xl shadow-2xl overflow-hidden flex flex-col animate-in fade-in zoom-in-95 duration-200">
        <!-- Header -->
        <div class="px-5 py-3 border-b border-border bg-surface-container-low shrink-0">
          <div class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-2.5 min-w-0">
              <span class="material-symbols-outlined text-primary text-[24px]">translate</span>
              <div class="min-w-0">
                <h2 class="font-bold text-headline-md text-text-primary truncate">${t('translationTitle')} · ${esc(this.game.name)}</h2>
                <p class="text-[11px] text-text-muted truncate">${t('translationDesc')}</p>
              </div>
            </div>
            <div class="flex items-center gap-2 shrink-0">
              <span id="tr-stats" class="text-label-md text-text-muted whitespace-nowrap"></span>
              <button id="tr-close" class="w-8 h-8 rounded-lg flex items-center justify-center hover:bg-surface-container-highest text-text-muted hover:text-text-primary transition-colors">
                <span class="material-symbols-outlined text-[20px]">close</span>
              </button>
            </div>
          </div>
        </div>

        <!-- Barra de acciones -->
        <div id="tr-toolbar" class="px-5 py-2.5 border-b border-border bg-surface-container flex flex-wrap items-center gap-2 shrink-0">
          <label class="flex items-center gap-1.5 text-label-md text-text-muted">
            <span>${t('translationLang')}:</span>
            <input id="tr-lang" list="tr-lang-list" value="${esc(this.targetLang)}" class="w-20 bg-surface border border-border rounded-lg px-2 py-1 text-body-md text-on-surface focus:outline-none focus:border-primary" />
            <datalist id="tr-lang-list">
              <option value="es"></option><option value="en"></option><option value="pt"></option>
              <option value="fr"></option><option value="de"></option><option value="it"></option>
              <option value="ja"></option><option value="ko"></option><option value="zh"></option><option value="ru"></option>
            </datalist>
          </label>

          <div class="flex-1"></div>

          <button id="tr-import" class="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-surface hover:bg-surface-container-high border border-border text-label-md font-semibold text-on-surface transition-colors" title="${t('translationImport')}">
            <span class="material-symbols-outlined text-[16px] text-primary">upload_file</span><span>${t('translationImport')}</span>
          </button>
          <button id="tr-export" class="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-surface hover:bg-surface-container-high border border-border text-label-md font-semibold text-on-surface transition-colors" title="${t('translationExport')}">
            <span class="material-symbols-outlined text-[16px] text-primary">download</span><span>${t('translationExport')}</span>
          </button>
          <button id="tr-clear" class="p-1.5 rounded-lg bg-surface hover:bg-error-container text-text-muted hover:text-status-error border border-border transition-colors disabled:opacity-40 disabled:pointer-events-none" title="${t('translationClear')}">
            <span class="material-symbols-outlined text-[16px]">delete_sweep</span>
          </button>
          <button id="tr-auto" class="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-primary hover:bg-accent-hover text-on-primary text-label-md font-bold transition-colors disabled:opacity-50 disabled:pointer-events-none" title="${t('translationAuto')}">
            <span class="material-symbols-outlined text-[16px]">auto_awesome</span><span>${t('translationAuto')}</span>
          </button>
          <button id="tr-save" class="flex items-center gap-1 px-3 py-1.5 rounded-lg bg-surface hover:bg-surface-container-high border border-primary/40 text-primary text-label-md font-bold transition-colors disabled:opacity-40 disabled:pointer-events-none" title="${t('translationSave')}">
            <span class="material-symbols-outlined text-[16px]">save</span><span>${t('translationSave')}</span>
          </button>
        </div>

        <!-- Ajustes IA -->
        <details id="tr-ai-details" class="px-5 py-2 border-b border-border bg-surface shrink-0 text-body-md">
          <summary class="cursor-pointer text-label-md font-semibold text-text-muted hover:text-on-surface">${t('translationAiTitle')}</summary>
          <div class="mt-2 grid grid-cols-1 md:grid-cols-3 gap-2 pb-1">
            <input id="tr-ai-url" type="text" placeholder="${t('translationAiBaseUrl')}: https://api.openai.com/v1"
              class="bg-surface-container border border-border rounded-lg px-2.5 py-1.5 text-body-md text-on-surface focus:outline-none focus:border-primary" />
            <input id="tr-ai-model" type="text" placeholder="${t('translationAiModel')}: gpt-4o-mini"
              class="bg-surface-container border border-border rounded-lg px-2.5 py-1.5 text-body-md text-on-surface focus:outline-none focus:border-primary" />
            <div class="flex gap-2">
              <input id="tr-ai-key" type="password" placeholder="${t('translationAiKey')}"
                class="flex-1 min-w-0 bg-surface-container border border-border rounded-lg px-2.5 py-1.5 text-body-md text-on-surface focus:outline-none focus:border-primary" />
              <button id="tr-ai-save" class="px-2.5 py-1.5 rounded-lg bg-surface-container-high hover:bg-surface-container-highest border border-border text-label-md font-semibold text-primary transition-colors whitespace-nowrap">${t('translationAiSave')}</button>
            </div>
          </div>
        </details>

        <!-- Glosario -->
        <details id="tr-glossary-details" class="px-5 py-2 border-b border-border bg-surface shrink-0 text-body-md">
          <summary class="cursor-pointer text-label-md font-semibold text-text-muted hover:text-on-surface">${t('translationGlossary')}</summary>
          <div class="mt-2 flex flex-col gap-2 pb-1">
            <p class="text-[11px] text-text-muted">${t('translationGlossaryHint')}</p>
            <textarea id="tr-glossary" rows="3" placeholder="Guild = Gremio"
              class="w-full bg-surface-container border border-border rounded-lg px-2.5 py-1.5 text-body-md text-on-surface focus:outline-none focus:border-primary resize-y"></textarea>
            <div class="flex justify-end">
              <button id="tr-glossary-save" class="px-2.5 py-1.5 rounded-lg bg-surface-container-high hover:bg-surface-container-highest border border-border text-label-md font-semibold text-primary transition-colors">${t('translationGlossarySave')}</button>
            </div>
          </div>
        </details>

        <!-- Filtros -->
        <div id="tr-filters" class="px-5 py-2 border-b border-border bg-surface-container-low flex flex-wrap items-center gap-2 shrink-0">
          <div class="relative flex items-center flex-1 min-w-[180px] max-w-sm">
            <span class="material-symbols-outlined absolute left-2.5 text-text-faint text-[18px]">search</span>
            <input id="tr-search" type="text" placeholder="${t('translationSearch')}"
              class="w-full bg-surface border border-border rounded-lg py-1.5 pl-8 pr-3 text-body-md text-on-surface focus:outline-none focus:border-primary" />
          </div>
          <div class="flex items-center gap-1" id="tr-filter-group">
            <button data-filter="all" class="tr-filter px-2.5 py-1 rounded-lg border text-label-md font-semibold transition-colors">${t('translationAll')}</button>
            <button data-filter="pending" class="tr-filter px-2.5 py-1 rounded-lg border text-label-md font-semibold transition-colors">${t('translationPending')}</button>
            <button data-filter="translated" class="tr-filter px-2.5 py-1 rounded-lg border text-label-md font-semibold transition-colors">${t('translationTranslated')}</button>
          </div>
          <span id="tr-progress" class="text-label-md text-text-muted ml-auto"></span>
        </div>

        <!-- Lista -->
        <div id="tr-list" class="flex-1 min-h-0 overflow-y-auto custom-scrollbar px-5 py-3"></div>

        <!-- Mensaje para juegos no soportados -->
        <div id="tr-unsupported" class="hidden flex-1 items-center justify-center p-8 text-center">
          <div>
            <span class="material-symbols-outlined text-[48px] text-text-faint">translate</span>
            <p id="tr-unsupported-msg" class="text-body-md text-text-muted mt-2"></p>
          </div>
        </div>

        <!-- Pie -->
        <div id="tr-footer" class="px-5 py-2 border-t border-border bg-surface-container-low text-[11px] text-text-muted shrink-0">
          ${t('translationApplyNote')}
        </div>
      </div>
    `;

    document.body.appendChild(this.modalEl);
    this.bindEvents();
    this.modalEl.querySelector('#tr-lang')?.addEventListener('input', (e) => {
      this.targetLang = (e.target as HTMLInputElement).value.trim();
      this.markDirty();
    });

    await this.loadAiSettings();
    await this.loadGlossary();
    await this.load();
  }

  private bindEvents(): void {
    if (!this.modalEl) return;
    const root = this.modalEl;

    root.querySelector('#tr-close')?.addEventListener('click', () => void this.close());
    root.addEventListener('click', (e) => {
      if (e.target === root) void this.close();
    });

    root.querySelector('#tr-save')?.addEventListener('click', () => void this.handleSave());
    root.querySelector('#tr-export')?.addEventListener('click', () => void this.handleExport());
    root.querySelector('#tr-import')?.addEventListener('click', () => void this.handleImport());
    root.querySelector('#tr-auto')?.addEventListener('click', () => void this.handleAutoTranslate());
    root.querySelector('#tr-clear')?.addEventListener('click', () => void this.handleClear());
    root.querySelector('#tr-ai-save')?.addEventListener('click', () => void this.saveAiSettings());
    root.querySelector('#tr-glossary-save')?.addEventListener('click', () => void this.saveGlossary());

    root.querySelectorAll('.tr-filter').forEach((btn) => {
      btn.addEventListener('click', () => {
        const f = (btn as HTMLElement).dataset.filter as 'all' | 'pending' | 'translated';
        if (!f) return;
        this.filter = f;
        this.limit = PAGE_SIZE;
        this.renderList();
        this.updateToolbar();
      });
    });

    let searchTimer: number | undefined;
    const searchInput = root.querySelector('#tr-search') as HTMLInputElement | null;
    searchInput?.addEventListener('input', () => {
      window.clearTimeout(searchTimer);
      searchTimer = window.setTimeout(() => {
        this.search = searchInput.value.trim().toLowerCase();
        this.limit = PAGE_SIZE;
        this.renderList();
      }, 150);
    });

    // Edición de traducciones (delegación: la lista se re-renderiza)
    const list = root.querySelector('#tr-list');
    list?.addEventListener('input', (ev) => {
      const ta = ev.target as HTMLTextAreaElement;
      if (!ta.classList.contains('tr-input')) return;
      const idx = Number(ta.dataset.idx);
      if (!Number.isFinite(idx) || !this.entries[idx]) return;
      this.entries[idx].translation = ta.value;
      this.markDirty();
    });
    list?.addEventListener('click', (ev) => {
      const target = ev.target as HTMLElement;
      if (target.closest('#tr-more')) {
        this.limit += PAGE_SIZE;
        this.renderList();
      }
    });
  }

  private async loadAiSettings(): Promise<void> {
    try {
      const cfg = await api.getConfig();
      const ai = cfg.ai || {};
      const url = this.modalEl?.querySelector('#tr-ai-url') as HTMLInputElement | null;
      const model = this.modalEl?.querySelector('#tr-ai-model') as HTMLInputElement | null;
      const key = this.modalEl?.querySelector('#tr-ai-key') as HTMLInputElement | null;
      if (url) url.value = ai.base_url || '';
      if (model) model.value = ai.model || '';
      if (key) key.value = ai.api_key || '';
    } catch (_) {}
  }

  private async saveAiSettings(): Promise<void> {
    try {
      const cfg = await api.getConfig();
      const url = (this.modalEl?.querySelector('#tr-ai-url') as HTMLInputElement)?.value.trim() || '';
      const model = (this.modalEl?.querySelector('#tr-ai-model') as HTMLInputElement)?.value.trim() || '';
      const key = (this.modalEl?.querySelector('#tr-ai-key') as HTMLInputElement)?.value.trim() || '';
      cfg.ai = { base_url: url, api_key: key, model };
      await api.updateConfig(cfg);
      toasts.show(t('translationAiSaved'), 'success', 2000);
    } catch (err: any) {
      toasts.show(`IA: ${err.message}`, 'error');
    }
  }

  private async loadGlossary(): Promise<void> {
    try {
      const g = await api.getGlossary();
      const ta = this.modalEl?.querySelector('#tr-glossary') as HTMLTextAreaElement | null;
      if (ta) {
        ta.value = Object.entries(g || {})
          .map(([k, v]) => `${k} = ${v}`)
          .join('\n');
      }
    } catch (_) {}
  }

  private async saveGlossary(): Promise<void> {
    const ta = this.modalEl?.querySelector('#tr-glossary') as HTMLTextAreaElement | null;
    if (!ta) return;
    const map: Record<string, string> = {};
    for (const line of ta.value.split(/\r?\n/)) {
      const m = line.match(/^(.+?)\s*(?:=>|=|\t)\s*(.+)$/);
      if (!m) continue;
      const k = m[1].trim();
      const v = m[2].trim();
      if (k && v) map[k] = v;
    }
    try {
      await api.saveGlossary(map);
      toasts.show(t('translationGlossarySaved'), 'success', 2000);
    } catch (err: any) {
      toasts.show(`Glosario: ${err.message}`, 'error');
    }
  }

  private async load(): Promise<void> {
    const list = this.modalEl?.querySelector('#tr-list') as HTMLElement | null;
    if (list) {
      list.innerHTML = `<div class="flex items-center justify-center p-10 text-text-muted text-body-md gap-2">
        <span class="material-symbols-outlined animate-spin text-[20px]">progress_activity</span> ${esc(this.game.name)}...
      </div>`;
    }
    try {
      const view = await api.getTranslation(this.game.name, this.game.path);
      this.view = view;
      this.supported = view.supported;
      this.entries = view.entries.map((e) => ({ ...e, contexts: [...e.contexts] }));
      this.targetLang = view.target_lang || getLang() || 'es';
      this.unsupportedMsg = view.message || t('translationUnsupported');
      this.dirty = false;
      this.limit = PAGE_SIZE;

      const langInput = this.modalEl?.querySelector('#tr-lang') as HTMLInputElement | null;
      if (langInput) langInput.value = this.targetLang;

      if (!view.supported) {
        this.modalEl?.querySelector('#tr-toolbar')?.classList.add('hidden');
        this.modalEl?.querySelector('#tr-ai-details')?.classList.add('hidden');
        this.modalEl?.querySelector('#tr-glossary-details')?.classList.add('hidden');
        this.modalEl?.querySelector('#tr-filters')?.classList.add('hidden');
        this.modalEl?.querySelector('#tr-footer')?.classList.add('hidden');
        list?.classList.add('hidden');
        const un = this.modalEl?.querySelector('#tr-unsupported') as HTMLElement | null;
        un?.classList.remove('hidden');
        un?.classList.add('flex');
        const msg = this.modalEl?.querySelector('#tr-unsupported-msg');
        if (msg) msg.textContent = this.unsupportedMsg;
        const stats = this.modalEl?.querySelector('#tr-stats');
        if (stats) stats.textContent = '';
        return;
      }

      this.updateToolbar();
      this.renderList();
    } catch (err: any) {
      toasts.show(`Error al cargar textos: ${err.message}`, 'error');
      this.close();
    }
  }

  private markDirty(): void {
    if (!this.supported) return;
    this.dirty = true;
    this.updateToolbar();
  }

  private translatedCount(): number {
    return this.entries.filter((e) => e.translation.trim().length > 0).length;
  }

  private updateToolbar(): void {
    if (!this.modalEl) return;
    const stats = this.modalEl.querySelector('#tr-stats');
    if (stats) {
      stats.textContent = this.supported
        ? t('translationStats', this.translatedCount(), this.entries.length)
        : '';
    }

    const progress = this.modalEl.querySelector('#tr-progress');
    if (progress) {
      progress.textContent = this.translating
        ? this.progressText || `${t('translationAuto')}...`
        : this.dirty
          ? t('translationUnsaved')
          : '';
      progress.className = `text-label-md ml-auto ${this.dirty && !this.translating ? 'text-status-warning' : 'text-text-muted'}`;
    }

    const busy = this.translating;
    const setDisabled = (sel: string, disabled: boolean) => {
      const el = this.modalEl?.querySelector(sel) as HTMLButtonElement | null;
      if (el) el.disabled = disabled;
    };
    setDisabled('#tr-save', busy || !this.dirty);
    setDisabled('#tr-import', busy);
    setDisabled('#tr-export', busy);
    setDisabled('#tr-clear', busy || this.translatedCount() === 0);
    setDisabled('#tr-auto', busy || this.translatedCount() >= this.entries.length);
    const langInput = this.modalEl.querySelector('#tr-lang') as HTMLInputElement | null;
    if (langInput) langInput.disabled = busy;

    this.modalEl.querySelectorAll('.tr-filter').forEach((btn) => {
      const el = btn as HTMLElement;
      const active = el.dataset.filter === this.filter;
      el.className = `tr-filter px-2.5 py-1 rounded-lg border text-label-md font-semibold transition-colors ${
        active
          ? 'bg-accent-soft text-primary border-primary/40'
          : 'bg-surface text-text-muted border-border hover:text-on-surface'
      }`;
    });
  }

  private kindLabel(kind: string): string {
    const es = getLang() === 'es';
    switch (kind) {
      case 'dialogue':
        return es ? 'Diálogo' : 'Dialogue';
      case 'choice':
        return es ? 'Opción' : 'Choice';
      case 'system':
        return es ? 'Sistema' : 'System';
      case 'database':
        return es ? 'Base de datos' : 'Database';
      case 'map':
        return es ? 'Mapa' : 'Map';
      case 'speaker':
        return es ? 'Hablante' : 'Speaker';
      default:
        return kind;
    }
  }

  private renderList(): void {
    if (!this.modalEl || !this.supported) return;
    const list = this.modalEl.querySelector('#tr-list') as HTMLElement | null;
    if (!list) return;

    const q = this.search;
    const filtered = this.entries.filter((e) => {
      const hasTr = e.translation.trim().length > 0;
      if (this.filter === 'pending' && hasTr) return false;
      if (this.filter === 'translated' && !hasTr) return false;
      if (!q) return true;
      return (
        e.original.toLowerCase().includes(q) ||
        e.translation.toLowerCase().includes(q) ||
        e.contexts.some((c) => c.toLowerCase().includes(q))
      );
    });

    if (filtered.length === 0) {
      list.innerHTML = `<div class="flex flex-col items-center justify-center p-10 text-text-muted text-body-md">
        <span class="material-symbols-outlined text-[36px] text-text-faint mb-1">translate</span>
        ${t('translationEmpty')}
      </div>`;
      return;
    }

    const visible = filtered.slice(0, this.limit);
    const rows = visible.map((e) => {
      const idx = this.entries.indexOf(e);
      const countBadge =
        e.count > 1
          ? `<span class="px-1.5 py-0.5 rounded bg-surface-container-high text-text-muted text-[10px] font-semibold">${esc(t('translationCount', e.count))}</span>`
          : '';
      return `
        <div class="p-3 rounded-lg border border-border bg-surface mb-2">
          <div class="flex flex-wrap items-center gap-1.5 mb-1.5">
            <span class="px-1.5 py-0.5 rounded bg-accent-soft text-primary text-[10px] font-bold uppercase tracking-wide">${esc(this.kindLabel(e.kind))}</span>
            ${countBadge}
            <span class="text-[10px] text-text-muted truncate">${esc(e.contexts.join(' · '))}</span>
          </div>
          <div class="grid grid-cols-1 md:grid-cols-2 gap-2">
            <div class="text-body-md text-on-surface whitespace-pre-wrap break-words p-2 rounded bg-surface-container-low border border-border/50">${esc(e.original)}</div>
            <textarea data-idx="${idx}" rows="2"
              class="tr-input w-full bg-surface-container border border-border rounded p-2 text-body-md text-on-surface focus:outline-none focus:border-primary resize-y"
              placeholder="${esc(t('translationTarget'))}">${esc(e.translation)}</textarea>
          </div>
        </div>
      `;
    });

    const remaining = filtered.length - visible.length;
    const more =
      remaining > 0
        ? `<div class="flex justify-center py-2">
             <button id="tr-more" class="px-4 py-1.5 rounded-lg bg-surface hover:bg-surface-container-high border border-border text-label-md font-semibold text-primary transition-colors">
               ${esc(t('translationShowMore'))} (${remaining})
             </button>
           </div>`
        : '';

    list.innerHTML = rows.join('') + more;
  }

  private async handleSave(silent = false): Promise<boolean> {
    if (!this.supported) return false;
    const map: Record<string, string> = {};
    for (const e of this.entries) {
      if (e.translation.trim().length > 0) map[e.original] = e.translation;
    }
    try {
      await api.saveTranslation(this.game.name, map, this.targetLang.trim() || undefined, this.game.path);
      this.dirty = false;
      this.updateToolbar();
      if (!silent) toasts.show(t('translationSaved'), 'success');
      return true;
    } catch (err: any) {
      toasts.show(`Error al guardar: ${err.message}`, 'error');
      return false;
    }
  }

  private async handleExport(): Promise<void> {
    if (!isTauri) {
      toasts.show(t('translationExport') + ': ' + t('translationApplyNote'), 'info');
      return;
    }
    if (this.dirty) {
      const ok = await this.handleSave(true);
      if (!ok) return;
    }
    const safeName = this.game.name.replace(/[^\p{L}\p{N}_-]+/gu, '_');
    const path = await saveFile(t('translationExport'), `${safeName}-traduccion.csv`, [
      { name: 'CSV', extensions: ['csv'] },
      { name: 'JSON', extensions: ['json'] },
    ]);
    if (!path) return;
    try {
      const written = await api.exportTranslation(this.game.name, this.game.path, path);
      toasts.show(`${t('translationExport')}: ${written}`, 'success');
    } catch (err: any) {
      toasts.show(`Error al exportar: ${err.message}`, 'error');
    }
  }

  private async handleImport(): Promise<void> {
    if (!isTauri) return;
    const path = await pickFile(t('translationImport'), [
      { name: 'CSV / JSON', extensions: ['csv', 'json'] },
    ]);
    if (!path) return;
    try {
      if (this.dirty) {
        const ok = await this.handleSave(true);
        if (!ok) return;
      }
      const view = await api.importTranslation(this.game.name, this.game.path, path);
      this.view = view;
      this.entries = view.entries.map((e) => ({ ...e, contexts: [...e.contexts] }));
      this.dirty = false;
      this.limit = PAGE_SIZE;
      this.updateToolbar();
      this.renderList();
      toasts.show(t('translationSaved'), 'success');
    } catch (err: any) {
      toasts.show(`Error al importar: ${err.message}`, 'error');
    }
  }

  private async handleClear(): Promise<void> {
    if (!window.confirm(t('translationClearConfirm'))) return;
    try {
      await api.clearTranslation(this.game.name, this.game.path);
      this.entries.forEach((e) => (e.translation = ''));
      this.dirty = false;
      this.updateToolbar();
      this.renderList();
    } catch (err: any) {
      toasts.show(`Error al borrar: ${err.message}`, 'error');
    }
  }

  private async handleAutoTranslate(): Promise<void> {
    if (this.translating) return;
    const originals = this.entries
      .filter((e) => e.translation.trim().length === 0)
      .map((e) => e.original);
    if (originals.length === 0) {
      toasts.show(t('translationNoPending'), 'info');
      return;
    }
    if (this.dirty) {
      const ok = await this.handleSave(true);
      if (!ok) return;
    }

    this.translating = true;
    this.progressText = '';
    this.updateToolbar();

    try {
      if (isTauri) {
        const { listen } = await import('@tauri-apps/api/event');
        this.unlistenProgress = await listen('translation_progress', (ev: any) => {
          const p = ev.payload;
          if (!p || p.game !== this.game.name) return;
          this.progressText = t('translationProgress', p.batch, p.batches);
          this.updateToolbar();
        });
      }

      const res = await api.autoTranslate(
        this.game.name,
        originals,
        this.targetLang.trim() || 'es',
        this.game.path,
      );
      for (const err of res.errors || []) {
        toasts.show(err, 'error', 6000);
      }
      if (res.reused > 0) toasts.show(t('translationReused', res.reused), 'info', 4000);
      if (res.translated > 0 || res.reused === 0) {
        toasts.show(`${t('translationDone')}: ${res.translated}`, 'success');
      }
    } catch (err: any) {
      toasts.show(`IA: ${err.message}`, 'error', 7000);
    } finally {
      this.translating = false;
      this.progressText = '';
      if (this.unlistenProgress) {
        this.unlistenProgress();
        this.unlistenProgress = null;
      }
      // Recargar desde disco (incluye lo que se haya guardado por lotes)
      try {
        const view = await api.getTranslation(this.game.name, this.game.path);
        this.view = view;
        this.entries = view.entries.map((e) => ({ ...e, contexts: [...e.contexts] }));
        this.dirty = false;
      } catch (_) {}
      this.updateToolbar();
      this.renderList();
    }
  }

  public async close(): Promise<void> {
    if (this.translating) {
      toasts.show(t('translationProgress', 1, 1), 'info', 2000);
      return;
    }
    if (this.dirty && this.supported) {
      const ok = await this.handleSave(true);
      if (!ok) return;
    }
    if (this.unlistenProgress) {
      this.unlistenProgress();
      this.unlistenProgress = null;
    }
    this.modalEl?.remove();
    this.modalEl = null;
  }
}
