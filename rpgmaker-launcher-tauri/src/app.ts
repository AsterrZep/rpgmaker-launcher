import { api, Game, RtpStatus } from './api';
import { getLang, setLang, t } from './i18n';
import { Sidebar } from './components/Sidebar';
import { Header } from './components/Header';
import { GameCard } from './components/GameCard';
import { ActionBar } from './components/ActionBar';
import { StatusBar } from './components/StatusBar';
import { PluginsModal } from './components/PluginsModal';
import { SavesModal } from './components/SavesModal';
import { DataBrowserModal } from './components/DataBrowserModal';
import { SyncModal } from './components/SyncModal';
import { DecryptModal } from './components/DecryptModal';
import { ShortcutsModal } from './components/ShortcutsModal';
import { SettingsModal } from './components/SettingsModal';
import { TranslationModal } from './components/TranslationModal';
import { toasts } from './components/Toasts';

export class App {
  private games: Game[] = [];
  private selectedGame: Game | null = null;
  private searchQuery: string = '';
  private activeGame: string | null = null;
  private activePort: number | null = null;
  private rtpNoticeSeq = 0;
  private cardMap = new Map<string, { card: GameCard; el: HTMLElement }>();

  private sidebar!: Sidebar;
  private header!: Header;
  private actionBar!: ActionBar;
  private statusBar!: StatusBar;

  private appRoot: HTMLElement;

  constructor(appRoot: HTMLElement) {
    this.appRoot = appRoot;
  }

  public async init(): Promise<void> {
    this.appRoot.className = 'flex h-screen overflow-hidden bg-background text-on-background select-none';

    // 0. Esperar a que el invoke de Tauri esté listo (dynamic import)
    await api.ensureReady();

    // 1. Initialize Components
    this.sidebar = new Sidebar({
      onNav: (tab) => this.handleNav(tab),
    });

    let webkit = true;
    let autoDeleteZip = false;
    try {
      const cfg = await api.getConfig();
      webkit = cfg.general.webkit !== false;
      autoDeleteZip = Boolean(cfg.general.auto_delete_zip);
      if (cfg.general.lang === 'en' || cfg.general.lang === 'es') {
        setLang(cfg.general.lang);
      }
    } catch (_) {}

    this.header = new Header(
      {
        onSearch: (q) => this.handleSearch(q),
        onRefresh: () => this.handleRefresh(),
        onLanguageChange: (lang) => this.handleLanguageChange(lang),
        onToggleWebKit: (v) => this.persistGeneralConfig({ webkit: v }),
        onToggleDelZip: (v) => this.persistGeneralConfig({ auto_delete_zip: v }),
        onUpdateClick: () => this.handleOpenReleases(),
        onSettingsClick: () => this.handleOpenSettings(),
      },
      webkit,
      autoDeleteZip,
    );

    this.actionBar = new ActionBar({
      onPlay: () => this.handlePlaySelected(),
      onPlugins: () => this.handleOpenPlugins(),
      onSaves: () => this.handleOpenSaves(),
      onData: () => this.handleOpenData(),
      onMods: () => this.handleOpenMods(),
      onSync: () => this.handleOpenSync(),
      onDecrypt: () => this.handleOpenDecrypt(),
      onStopServer: () => this.handleStopServer(),
      onShortcuts: () => this.handleOpenShortcuts(),
      onQuit: () => window.close(),
    });

    this.statusBar = new StatusBar();

    // Fetch and set version for Header and StatusBar
    try {
      const version = await api.getVersion();
      this.header.setVersion?.(version);
      this.statusBar.setVersion(version);
    } catch (_) {}

    // 2. Build Layout Structure
    this.appRoot.innerHTML = `
      <div id="sidebar-slot"></div>
      <div class="pl-60 flex-1 min-w-0 h-screen flex flex-col relative">
        <div id="header-slot" class="shrink-0"></div>
        <main class="flex-1 min-h-0 px-8 py-4 flex flex-col overflow-y-auto custom-scrollbar">
          <div class="flex items-end justify-between mb-4 shrink-0">
            <div>
              <h1 class="text-headline-lg font-bold text-on-surface mb-0.5">${t('library')}</h1>
              <p id="library-subtitle" class="text-body-md text-text-muted">
                Cargando biblioteca...
              </p>
            </div>
          </div>

          <!-- Aviso de recursos RTP faltantes -->
          <div id="rtp-notice" class="hidden shrink-0"></div>

          <!-- Drag and Drop Overlay Indicator (hidden by default) -->
          <div id="drag-drop-overlay" class="hidden fixed inset-0 z-50 bg-background/90 flex flex-col items-center justify-center border-4 border-dashed border-primary/70 pointer-events-none animate-in fade-in duration-200">
            <span class="material-symbols-outlined text-[64px] text-primary mb-3 animate-bounce">archive</span>
            <h2 class="text-2xl font-bold text-on-surface">${t('dragDropZip')}</h2>
            <p class="text-text-muted text-sm mt-1">Los juegos se extraerán y detectarán automáticamente</p>
          </div>

          <!-- Game Cards Grid -->
          <div id="games-grid" class="grid grid-cols-[repeat(auto-fill,minmax(178px,1fr))] gap-4 pb-4">
          </div>
        </main>
        <div id="actionbar-slot" class="shrink-0"></div>
        <div id="statusbar-slot" class="shrink-0"></div>
      </div>
    `;

    // 3. Mount Components
    this.appRoot.querySelector('#sidebar-slot')?.appendChild(this.sidebar.render());
    this.appRoot.querySelector('#header-slot')?.appendChild(this.header.render());
    this.appRoot.querySelector('#actionbar-slot')?.appendChild(this.actionBar.render());
    this.appRoot.querySelector('#statusbar-slot')?.appendChild(this.statusBar.render());

    // 4. Setup Drag & Drop Listener
    this.setupDragAndDrop();

    // 5. Connect SSE Events
    api.listenEvents({
      onProgress: (data) => {
        toasts.show(`Extrayendo: ${data.filename} (${data.current}/${data.total})`, 'info', 2000);
      },
      onServerStarted: (data) => {
        this.activeGame = data.game;
        this.activePort = data.port;
        this.updateBars();
        toasts.show(t('toastServerStarted', data.port), 'success');
      },
      onServerStopped: (data) => {
        this.activeGame = null;
        this.activePort = null;
        this.updateBars();
        if (data.game) {
          toasts.show(t('toastServerStopped', data.seconds_added), 'info');
          this.loadGames();
        }
      },
      onSyncComplete: (data) => {
        toasts.show(`Sincronización de ${data.game} completada`, 'success');
      },
      onRuntimeProgress: (data) => {
        if (data?.message) {
          toasts.show(String(data.message), 'info', 3000);
        }
      },
      onGameLaunched: (data) => {
        // Juegos nativos (Ren'Py/XP/VX/mkxp-z/EasyRPG): sin servidor HTTP.
        // Confirmamos al instante que el proceso arrancó mientras la
        // ventana del juego tarda en aparecer.
        const engineLabel = data.engine === 'renpy' || data.engine === 'renpy-win' ? "Ren'Py" : 'Juego nativo';
        toasts.show(`${engineLabel} lanzado: abriendo ventana...`, 'info', 4000);
      },
    });

    // 6. Load Initial Data
    await this.loadStatus();
    await this.loadGames();

    // 6b. Descargar en segundo plano los runtimes que falten (mkxp-z / EasyRPG)
    api.getRuntimes()
      .then((st) => {
        if (!st.mkxpz || !st.easyrpg) {
          return api.ensureRuntimes().then((res) => {
            if (res.messages.length > 0) {
              toasts.show(`Runtimes: ${res.messages.join(' · ')}`, res.mkxpz || res.easyrpg ? 'success' : 'warning', 5000);
            }
          });
        }
      })
      .catch(() => {});

    // 7. Check for updates in the background (non-blocking)
    api.checkUpdate()
      .then((res) => {
        if (res.update_available && res.tag_name) {
          this.header.setUpdateTag(res.tag_name);
          toasts.show(`Nueva versión disponible: ${res.tag_name}`, 'info', 5000);
        }
      })
      .catch(() => {});
  }

  private setupDragAndDrop(): void {
    const overlay = this.appRoot.querySelector('#drag-drop-overlay') as HTMLElement;
    const showOverlay = (v: boolean) => overlay?.classList.toggle('hidden', !v);

    // En Tauri (WebKitGTK) los eventos HTML5 de drag no entregan rutas
    // reales: usamos onDragDropEvent, que sí las trae.
    if ((window as any).__TAURI_INTERNALS__) {
      import('@tauri-apps/api/webview').then(({ getCurrentWebview }) => {
        getCurrentWebview().onDragDropEvent((event) => {
          const payload = event.payload as any;
          if (payload.type === 'enter' || payload.type === 'over') {
            showOverlay(true);
          } else if (payload.type === 'leave') {
            showOverlay(false);
          } else if (payload.type === 'drop') {
            showOverlay(false);
            void this.handleDroppedPaths(payload.paths ?? []);
          }
        });
      });
      return;
    }

    // Fallback navegador (sin rutas locales): solo refresca.
    let dragCounter = 0;

    window.addEventListener('dragenter', (e) => {
      e.preventDefault();
      dragCounter++;
      showOverlay(true);
    });

    window.addEventListener('dragleave', (e) => {
      e.preventDefault();
      dragCounter--;
      if (dragCounter <= 0) {
        showOverlay(false);
        dragCounter = 0;
      }
    });

    window.addEventListener('dragover', (e) => {
      e.preventDefault();
    });

    window.addEventListener('drop', async (e) => {
      e.preventDefault();
      dragCounter = 0;
      showOverlay(false);
      await this.handleRefresh();
    });
  }

  private async handleDroppedPaths(paths: string[]): Promise<void> {
    const zips = paths.filter((p) => p.toLowerCase().endsWith('.zip'));
    if (zips.length === 0) {
      toasts.show(t('dragDropZip'), 'warning');
      return;
    }
    try {
      toasts.show(`Copiando ${zips.length} .zip y extrayendo...`, 'info');
      const cfg = await api.getConfig();
      const res = await api.installZips(zips, cfg.general.auto_delete_zip);
      for (const name of res.extracted) {
        toasts.show(`Extraído: ${name}`, 'success');
      }
      for (const err of res.skipped) {
        toasts.show(err, 'error');
      }
      if (res.extracted.length === 0 && res.skipped.length === 0) {
        toasts.show('Sin nuevos archivos .zip', 'info');
      }
      this.games = res.games;
      this.renderGrid();
      this.updateSubtitle();
    } catch (err: any) {
      toasts.show(`Error al instalar: ${err.message}`, 'error');
    }
  }

  private async loadStatus(): Promise<void> {
    try {
      const st = await api.getStatus();
      this.activeGame = st.active_game;
      this.activePort = st.port;
      this.updateBars();
    } catch (_) {}
  }

  public async loadGames(): Promise<void> {
    try {
      const res = await api.getGames();
      this.games = res.games;
      if (this.selectedGame) {
        this.selectedGame = this.games.find((g) => g.name === this.selectedGame?.name) || this.games[0] || null;
      } else if (this.games.length > 0) {
        this.selectedGame = this.games[0];
      }
      this.renderGrid();
      this.updateSubtitle();
      this.updateBars();
      void this.updateRtpNotice();
    } catch (err: any) {
      toasts.show(`Error al cargar juegos: ${err.message}`, 'error');
    }
  }

  /** Muestra un aviso si al juego seleccionado le faltan recursos RTP. */
  private async updateRtpNotice(): Promise<void> {
    const el = this.appRoot.querySelector('#rtp-notice') as HTMLElement | null;
    if (!el) return;
    const game = this.selectedGame;
    if (!game || !['XP', 'VX', 'VXAce', '2000-2003'].includes(game.engine)) {
      el.classList.add('hidden');
      el.innerHTML = '';
      return;
    }
    const seq = ++this.rtpNoticeSeq;
    try {
      const st = await api.checkRtp(game.path, game.engine);
      if (seq !== this.rtpNoticeSeq) return; // la selección cambió mientras tanto
      if (!st.required || st.found) {
        el.classList.add('hidden');
        el.innerHTML = '';
        return;
      }
      el.innerHTML = `
        <div class="flex items-start gap-2.5 p-3 mb-3 rounded-lg border border-status-warning/40 bg-status-warning/10">
          <span class="material-symbols-outlined text-status-warning text-[20px] leading-none mt-0.5">warning</span>
          <div class="flex-1 min-w-0">
            <p class="text-[12px] font-bold text-on-surface" data-rtp-title></p>
            <p class="text-[11px] text-text-muted leading-snug mt-0.5 break-all" data-rtp-body></p>
          </div>
          <div class="flex items-center gap-1.5 shrink-0">
            <button id="btn-rtp-settings" class="px-2.5 py-1 rounded-md text-[11px] font-semibold bg-surface hover:bg-surface-container-high border border-border text-on-surface transition-colors">${t('settingsTitle')}</button>
            <button id="btn-rtp-guide" class="px-2.5 py-1 rounded-md text-[11px] font-semibold bg-primary hover:bg-accent-hover text-on-primary transition-colors">${t('rtpGuideBtn')}</button>
          </div>
        </div>`;
      const titleEl = el.querySelector('[data-rtp-title]') as HTMLElement | null;
      const bodyEl = el.querySelector('[data-rtp-body]') as HTMLElement | null;
      if (titleEl) titleEl.textContent = `${t('rtpMissingTitle')} · ${game.name}`;
      if (bodyEl) bodyEl.textContent = t('rtpMissingBody', st.missing.join(', '), st.search_dir);
      el.querySelector('#btn-rtp-guide')?.addEventListener('click', () => this.openRtpGuide(st));
      el.querySelector('#btn-rtp-settings')?.addEventListener('click', () => this.handleOpenSettings());
      el.classList.remove('hidden');
    } catch (_) {
      el.classList.add('hidden');
      el.innerHTML = '';
    }
  }

  /** Guía paso a paso para instalar los RTP. */
  private openRtpGuide(st: RtpStatus): void {
    const overlay = document.createElement('div');
    overlay.className = 'fixed inset-0 z-50 flex items-center justify-center p-4 bg-background/80';
    overlay.innerHTML = `
      <div class="relative w-full max-w-[560px] bg-surface-container border border-border rounded-xl shadow-2xl overflow-hidden flex flex-col max-h-[calc(100vh-1.5rem)]">
        <div class="px-6 py-4 border-b border-border bg-surface-container-low flex justify-between items-center shrink-0">
          <div class="flex items-center gap-2.5">
            <span class="material-symbols-outlined text-primary text-[24px]">folder_managed</span>
            <h2 class="font-bold text-headline-md text-text-primary">${t('rtpGuideTitle')}</h2>
          </div>
          <button class="btn-close w-8 h-8 rounded-lg flex items-center justify-center hover:bg-surface-container-highest text-text-muted hover:text-text-primary transition-colors">
            <span class="material-symbols-outlined text-[20px]">close</span>
          </button>
        </div>
        <div class="px-6 py-4 overflow-y-auto custom-scrollbar text-[12px] text-text-muted leading-relaxed flex flex-col gap-2.5">
          <p>${t('rtpGuideDesc')}</p>
          <p class="text-text-primary">${t('rtpGuideStep1')}</p>
          <p class="text-text-primary">${t('rtpGuideStep2')}</p>
          <p class="text-text-primary">${t('rtpGuideStep3')}</p>
          <code class="block p-2 rounded bg-surface border border-border font-mono text-[11px] text-primary break-all" data-rtp-path></code>
          <p class="text-text-primary">${t('rtpGuideStep4')}</p>
          <p class="text-text-faint text-[11px]">${t('rtpGuideWine', '~/.wine/drive_c/Program Files (x86)/Common Files/Enterbrain/RGSS3/RTP')}</p>
        </div>
        <div class="px-6 py-3 border-t border-border bg-surface-container-low flex items-center justify-end gap-2 shrink-0">
          <button id="btn-rtp-site" class="px-3 py-1.5 rounded-lg bg-surface hover:bg-surface-container-high text-primary border border-border text-label-md font-semibold transition-colors">${t('rtpGuideOpenSite')}</button>
          <button id="btn-rtp-guide-close" class="px-4 py-1.5 rounded-lg bg-primary hover:bg-accent-hover text-on-primary text-label-md font-semibold transition-colors">${t('rtpGuideClose')}</button>
        </div>
      </div>`;
    document.body.appendChild(overlay);
    const pathEl = overlay.querySelector('[data-rtp-path]') as HTMLElement | null;
    if (pathEl) pathEl.textContent = st.search_dir;
    const close = () => overlay.remove();
    overlay.querySelector('.btn-close')?.addEventListener('click', close);
    overlay.querySelector('#btn-rtp-guide-close')?.addEventListener('click', close);
    overlay.addEventListener('click', (e) => {
      if (e.target === overlay) close();
    });
    overlay.querySelector('#btn-rtp-site')?.addEventListener('click', () => {
      api.openTarget('https://www.rpgmakerweb.com/run-time-package').catch(() => {});
    });
  }

  private updateSubtitle(): void {
    const subtitle = this.appRoot.querySelector('#library-subtitle');
    if (subtitle) {
      subtitle.textContent = `${this.games.length} ${t('gamesInstalled')}`;
    }
  }

  private updateBars(): void {
    const isRunning = Boolean(this.activeGame && this.activePort);
    this.actionBar.update(this.selectedGame, isRunning);
    this.statusBar.update(this.activeGame, this.activePort);

    // Re-mount updated bars
    const actionSlot = this.appRoot.querySelector('#actionbar-slot');
    if (actionSlot) {
      actionSlot.innerHTML = '';
      actionSlot.appendChild(this.actionBar.render());
    }

    const statusSlot = this.appRoot.querySelector('#statusbar-slot');
    if (statusSlot) {
      statusSlot.innerHTML = '';
      statusSlot.appendChild(this.statusBar.render());
    }
  }

  private renderGrid(): void {
    const grid = this.appRoot.querySelector('#games-grid');
    if (!grid) return;

    grid.innerHTML = '';
    this.cardMap.clear();

    const filtered = this.games.filter((g) => {
      if (!this.searchQuery) return true;
      return (
        g.name.toLowerCase().includes(this.searchQuery) ||
        g.engine.toLowerCase().includes(this.searchQuery)
      );
    });

    if (filtered.length === 0) {
      grid.innerHTML = `
        <div class="col-span-full flex flex-col items-center justify-center p-12 text-center">
          <span class="material-symbols-outlined text-[56px] text-text-faint mb-3">sports_esports</span>
          <p class="text-body-md text-text-muted whitespace-pre-line leading-relaxed">${t('emptyLibrary')}</p>
        </div>
      `;
      return;
    }

    filtered.forEach((game) => {
      const isSelected = this.selectedGame?.name === game.name;
      const card = new GameCard(game, isSelected, {
        onSelect: (g) => this.selectGame(g),
        onLaunch: (g) => {
          this.launchGame(g);
        },
        onFavorite: async (g, e) => {
          try {
            const nextFav = !g.favorite;
            await api.toggleFavorite(g.name, nextFav);
            g.favorite = nextFav;
            this.loadGames();
          } catch (err: any) {
            toasts.show(`Error: ${err.message}`, 'error');
          }
        },
      });

      const el = card.render();
      this.cardMap.set(game.name, { card, el });
      grid.appendChild(el);
    });
  }

  /**
   * Selección incremental: alterna clases en las dos tarjetas afectadas
   * sin reconstruir el grid (reacción instantánea del hover/click).
   */
  private selectGame(g: Game): void {
    if (this.selectedGame?.name === g.name) return;
    const prev = this.selectedGame;
    this.selectedGame = g;
    if (prev) {
      this.cardMap.get(prev.name)?.card.setSelected(false);
    }
    this.cardMap.get(g.name)?.card.setSelected(true);
    this.updateBars();
    void this.updateRtpNotice();
  }

  private async launchGame(game: Game): Promise<void> {
    if (game.is_incomplete) {
      toasts.show(t('incompleteNotice'), 'warning');
      return;
    }

    try {
      const cfg = await api.getConfig();
      const viewer = cfg.general.webkit ? 'webkit' : 'browser';
      toasts.show(`Iniciando ${game.name}...`, 'info');
      await api.launchGame(game.name, viewer);
    } catch (err: any) {
      toasts.show(`No se pudo lanzar '${game.name}': ${err.message}`, 'error');
    }
  }

  private handleSearch(q: string): void {
    this.searchQuery = q.toLowerCase().trim();
    this.renderGrid();
  }

  private async handleRefresh(): Promise<void> {
    try {
      toasts.show('Buscando y extrayendo nuevos .zip...', 'info');
      const cfg = await api.getConfig();
      const res = await api.rescan(cfg.general.auto_delete_zip);
      if (res.extracted.length > 0) {
        toasts.show(`Extraídos: ${res.extracted.join(', ')}`, 'success');
      } else {
        toasts.show('Sin nuevos archivos .zip', 'info');
      }
      this.loadGames();
    } catch (err: any) {
      toasts.show(`Error al actualizar: ${err.message}`, 'error');
    }
  }

  private async handleLanguageChange(lang: 'es' | 'en'): Promise<void> {
    setLang(lang);
    this.persistGeneralConfig({ lang });
    this.appRoot.innerHTML = '';
    await this.init();
  }

  private async persistGeneralConfig(patch: Record<string, any>): Promise<void> {
    try {
      const cfg = await api.getConfig();
      cfg.general = { ...cfg.general, ...patch };
      await api.updateConfig(cfg);
    } catch (err: any) {
      toasts.show(`No se pudo guardar la preferencia: ${err.message}`, 'error');
    }
  }

  private handleOpenReleases(): void {
    api.openTarget('https://github.com/AsterrZep/rpgmaker-launcher/releases')
      .catch((err: any) => toasts.show(`Error al abrir releases: ${err.message}`, 'error'));
  }

  private async handleOpenMods(): Promise<void> {
    if (!this.selectedGame) {
      toasts.show('Selecciona un juego primero', 'warning');
      return;
    }
    try {
      const res = await api.setupMods(this.selectedGame.name);
      await api.openTarget(res.mods_dir);
      toasts.show(t('modsReadyToast'), 'success');
    } catch (err: any) {
      toasts.show(`Error con mods: ${err.message}`, 'error');
    }
  }

  private handlePlaySelected(): void {
    if (this.selectedGame) {
      this.launchGame(this.selectedGame);
    }
  }

  private async handleStopServer(): Promise<void> {
    try {
      await api.stopServer();
    } catch (err: any) {
      toasts.show(`Error al detener servidor: ${err.message}`, 'error');
    }
  }

  private handleNav(tab: string): void {
    switch (tab) {
      case 'library':
        // already on library
        break;
      case 'plugins':
        this.handleOpenPlugins();
        break;
      case 'saves':
        this.handleOpenSaves();
        break;
      case 'data':
        this.handleOpenData();
        break;
      case 'sync':
        this.handleOpenSync();
        break;
      case 'translation':
        this.handleOpenTranslation();
        break;
      case 'decrypt':
        this.handleOpenDecrypt();
        break;
      case 'shortcuts':
        this.handleOpenShortcuts();
        break;
    }
  }

  private handleOpenPlugins(): void {
    if (!this.selectedGame) {
      toasts.show('Selecciona un juego primero', 'warning');
      return;
    }
    const modal = new PluginsModal(this.selectedGame);
    modal.open();
  }

  private handleOpenSaves(): void {
    if (!this.selectedGame) {
      toasts.show('Selecciona un juego primero', 'warning');
      return;
    }
    const modal = new SavesModal(this.selectedGame);
    modal.open();
  }

  private handleOpenData(): void {
    if (!this.selectedGame) {
      toasts.show('Selecciona un juego primero', 'warning');
      return;
    }
    const modal = new DataBrowserModal(this.selectedGame);
    modal.open();
  }

  private handleOpenSync(): void {
    const modal = new SyncModal();
    modal.open();
  }

  private handleOpenTranslation(): void {
    if (!this.selectedGame) {
      toasts.show('Selecciona un juego primero', 'warning');
      return;
    }
    const modal = new TranslationModal(this.selectedGame);
    modal.open();
  }

  private handleOpenDecrypt(): void {
    const modal = new DecryptModal(this.games, this.selectedGame);
    modal.open();
  }

  private handleOpenShortcuts(): void {
    const modal = new ShortcutsModal();
    modal.open();
  }

  private handleOpenSettings(): void {
    const modal = new SettingsModal(() => void this.updateRtpNotice());
    modal.open();
  }
}
