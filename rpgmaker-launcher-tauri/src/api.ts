// ============================================================
//  RPG Maker Launcher - API Client (Tauri IPC Native)
// ============================================================
// Cliente API que utiliza Tauri's invoke() para comunicación
// IPC nativa con el backend Rust. Solo usa HTTP fallback para
// funcionalidad que aún no está migrada a Rust.
// ============================================================

// Detectar si estamos en Tauri
const isTauri = !!(window as any).__TAURI_INTERNALS__;

// Importar invoke de Tauri (solo en entorno Tauri) — awaitable para
// evitar race condition: la app no puede llamar a invoke antes de
// que el dynamic import haya resuelto.
let invoke: ((cmd: string, args?: Record<string, any>) => Promise<any>) | null = null;
const invokeReady: Promise<void> | null = isTauri
  ? import('@tauri-apps/api/core').then((module) => {
      invoke = module.invoke;
    })
  : null;

// ---------- Interfaces ----------

export interface Game {
  name: string;
  path: string;
  engine: string;
  engine_label: string;
  is_web: boolean;
  is_incomplete: boolean;
  has_cover: boolean;
  cover_url: string | null;
  favorite: boolean;
  seconds: number;
  last_played: number | null;
  has_saves: boolean;
}

export interface PluginItem {
  name: string;
  status: boolean;
  description?: string;
  category: 'ok' | 'nw-protegido' | 'roto' | 'sin-fichero';
  motivos: string[];
}

export interface SaveItem {
  name: string;
  size_bytes: number;
  size_kb: number;
  mtime: number;
  mtime_str: string;
}

export interface SaveContent {
  summary: {
    gold: number;
    items_kinds: number;
    variables_used: number;
    switches_on: number;
    actors: string;
  };
  gold: number;
  items: Record<string, number>;
  weapons: Record<string, number>;
  armors: Record<string, number>;
  variables: Record<string, any>;
  switches: Record<string, boolean>;
  actors: Array<{
    id: number;
    name: string;
    level: number;
    hp: number;
    mp: number;
  }>;
}

export interface DataItem {
  id: number;
  name: string;
  description?: string;
  price?: number;
  atk?: number;
  def?: number;
  mp_cost?: number;
  hp?: number;
  exp?: number;
  gold?: number;
}

export interface SyncStatus {
  destination: string;
  auto_sync: boolean;
  games: Array<{
    name: string;
    local_saves: number;
    dest_saves: number;
  }>;
}

export interface TranslationEntry {
  original: string;
  translation: string;
  count: number;
  kind: string;
  contexts: string[];
}

export interface RtpStatus {
  required: boolean;
  found: boolean;
  names: string[];
  missing: string[];
  paths: string[];
  search_dir: string;
  rtp_dir: string | null;
}

export interface RuntimeStatus {
  mkxpz: boolean;
  easyrpg: boolean;
  wine: boolean;
  dir: string;
}

export interface RuntimeInstall {
  mkxpz: boolean;
  easyrpg: boolean;
  wine: boolean;
  messages: string[];
}

export interface TranslationView {
  supported: boolean;
  entries: TranslationEntry[];
  total: number;
  translated: number;
  target_lang: string;
  has_translation: boolean;
  message: string | null;
}

export interface AutoTranslateResult {
  translated: number;
  reused: number;
  failed: number;
  batches: number;
  errors: string[];
}

export interface AppConfig {
  teclas: Record<string, string>;
  general: {
    webkit: boolean;
    auto_delete_zip: boolean;
    lang?: string;
    games_dir?: string;
    rtp_dir?: string;
  };
  sync?: {
    folder?: string;
    auto?: boolean;
    webdav_url?: string;
    webdav_user?: string;
    webdav_pass?: string;
  };
  ai?: {
    base_url?: string;
    api_key?: string;
    model?: string;
  };
}

// ---------- API Client ----------

class ApiClient {
  private baseUrl: string = "";
  private useTauri: boolean = isTauri;
  /** Mapa nombre -> juego (para resolver la ruta real que pide el backend) */
  private gamesByName = new Map<string, Game>();
  /** Caché de portadas (por ruta de juego) para evitar repetir IPC al re-renderizar */
  private coverCache = new Map<string, Promise<{ found: boolean; data?: number[]; mime_type: string }>>();

  private rememberGames(games: Game[] | undefined): void {
    if (!games) return;
    for (const g of games) this.gamesByName.set(g.name, g);
  }

  /** El backend Rust trabaja con rutas; el frontend suele pasar el nombre. */
  private resolvePath(gameOrPath: string): string {
    const g = this.gamesByName.get(gameOrPath);
    return g ? g.path : gameOrPath;
  }

  constructor() {
    const w = window as any;
    if (w.__API_BASE__) {
      this.baseUrl = w.__API_BASE__;
    } else if (window.location.port === "5173") {
      this.baseUrl = "http://127.0.0.1:38915";
    } else {
      this.baseUrl = "http://127.0.0.1:38915";
    }
  }

  public setBaseUrl(url: string) {
    this.baseUrl = url.replace(/\/$/, "");
  }

  public getBaseUrl(): string {
    return this.baseUrl;
  }

  // ---------- Tauri IPC Methods ----------

  /**
   * Espera a que el dynamic import de @tauri-apps/api/core haya resuelto.
   * Sin esto, la primera llamada a invoke puede caer al fallback HTTP
   * y producir "Connection refused" en modo producción.
   */
  public async ensureReady(): Promise<void> {
    if (invokeReady) await invokeReady;
  }

  private async invokeTauri<T>(cmd: string, args?: Record<string, any>): Promise<T> {
    if (invokeReady) await invokeReady;
    if (!invoke) {
      throw new Error("Tauri invoke not available");
    }
    return invoke(cmd, args);
  }

  // ---------- HTTP Fallback Methods ----------

  private async request<T>(path: string, options: RequestInit = {}): Promise<T> {
    const url = `${this.baseUrl}${path}`;
    const headers = {
      'Content-Type': 'application/json',
      ...(options.headers || {}),
    };
    const response = await fetch(url, { ...options, headers });
    if (!response.ok) {
      let err = "API Error";
      try {
        const body = await response.json();
        err = body.error || err;
      } catch (_) {}
      throw new Error(err);
    }
    return response.json();
  }

  // ---------- Unified API Methods ----------

  // Games
  public async getGames(): Promise<{ games: Game[]; total: number }> {
    if (this.useTauri) {
      const res = await this.invokeTauri<{ games: Game[]; total: number }>('get_games');
      this.rememberGames(res.games);
      return res;
    }
    return this.request('/api/games');
  }

  public async launchGame(name: string, viewer: 'webkit' | 'browser' = 'webkit'): Promise<{ ok: boolean; port?: number; engine?: string }> {
    if (this.useTauri) {
      let game = this.gamesByName.get(name);
      if (!game) {
        // Reintentar cargando la lista de juegos
        await this.getGames().catch(() => null);
        game = this.gamesByName.get(name);
      }
      if (!game) {
        throw new Error(`Juego no encontrado: ${name}`);
      }
      // El backend espera la raíz del juego detectada (donde vive index.html)
      const detectResult = await this.invokeTauri<{ ok: boolean; root: string; engine: string }>('detect_game_engine', { gamePath: game.path });
      const root = detectResult.ok ? detectResult.root : game.path;
      const engine = detectResult.ok ? detectResult.engine : game.engine;
      return this.invokeTauri<{ ok: boolean; port?: number; engine?: string }>('launch_game', {
        gameName: name,
        gamePath: root,
        engine,
      });
    }
    return this.request('/api/games/launch', {
      method: 'POST',
      body: JSON.stringify({ name, viewer }),
    });
  }

  public async stopServer(): Promise<{ ok: boolean; game: string | null; seconds_added: number; total_seconds: number }> {
    if (this.useTauri && invoke) {
      return this.invokeTauri<{ ok: boolean; game: string | null; seconds_added: number; total_seconds: number }>('stop_game');
    }
    return this.request('/api/games/stop', { method: 'POST' });
  }

  public async toggleFavorite(name: string, favorite?: boolean): Promise<{ ok: boolean; name: string; favorite: boolean }> {
    if (this.useTauri) {
      return this.invokeTauri<{ ok: boolean; name: string; favorite: boolean }>('toggle_favorite', { gameName: name });
    }
    return this.request('/api/games/favorite', {
      method: 'POST',
      body: JSON.stringify({ name, favorite }),
    });
  }

  // Scanning & Installation
  public async rescan(autoDelete: boolean = false): Promise<{ extracted: string[]; errors: string[]; games: Game[] }> {
    if (this.useTauri) {
      const res = await this.invokeTauri<{ extracted: string[]; errors: string[]; games: Game[] }>('rescan_games', { autoDelete });
      this.rememberGames(res.games);
      return res;
    }
    return this.request('/api/games/rescan', {
      method: 'POST',
      body: JSON.stringify({ auto_delete: autoDelete }),
    });
  }

  public async installZips(paths: string[], autoDelete: boolean = false): Promise<{ copied: string[]; skipped: string[]; extracted: string[]; games: Game[] }> {
    if (this.useTauri) {
      const res = await this.invokeTauri<{ copied: string[]; skipped: string[]; extracted: string[]; games: Game[] }>('install_zips', { paths, autoDelete });
      this.rememberGames(res.games);
      return res;
    }
    return this.request('/api/games/install', {
      method: 'POST',
      body: JSON.stringify({ paths, auto_delete: autoDelete }),
    });
  }

  // Plugins
  public async getPlugins(game: string): Promise<{ plugins: PluginItem[]; has_backup: boolean }> {
    if (this.useTauri) {
      return this.invokeTauri<{ plugins: PluginItem[]; has_backup: boolean }>('get_plugins', { gamePath: this.resolvePath(game) });
    }
    return this.request(`/api/plugins?game=${encodeURIComponent(game)}`);
  }

  public async togglePlugins(game: string, params: { names?: string[]; status?: boolean; all?: boolean; action?: 'restore' }): Promise<any> {
    if (this.useTauri) {
      const path = this.resolvePath(game);
      if (params.action === 'restore') {
        return this.invokeTauri<any>('restore_plugins', { gamePath: path });
      }
      return this.invokeTauri<any>('toggle_plugins', {
        gamePath: path,
        names: params.names || [],
        status: params.status ?? true,
        all: params.all ?? false,
      });
    }
    return this.request('/api/plugins/toggle', {
      method: 'POST',
      body: JSON.stringify({ game, ...params }),
    });
  }

  // Saves
  public async getSaves(game: string): Promise<{ saves: SaveItem[]; count: number }> {
    if (this.useTauri) {
      return this.invokeTauri<{ saves: SaveItem[]; count: number }>('get_saves', { gamePath: this.resolvePath(game) });
    }
    return this.request(`/api/saves?game=${encodeURIComponent(game)}`);
  }

  public async getSaveContent(game: string, file: string): Promise<SaveContent> {
    if (this.useTauri) {
      const info = await this.invokeTauri<any>('get_save_content', { gamePath: this.resolvePath(game), saveName: file });
      return {
        summary: {
          gold: info.gold ?? 0,
          items_kinds: info.items_count ?? 0,
          variables_used: info.variables_count ?? 0,
          switches_on: info.switches_count ?? 0,
          actors: String(info.actors?.length ?? 0),
        },
        gold: info.gold ?? 0,
        items: info.items ?? {},
        weapons: info.weapons ?? {},
        armors: info.armors ?? {},
        variables: info.variables ?? {},
        switches: info.switches ?? {},
        actors: info.actors ?? [],
      };
    }
    return this.request(`/api/saves/content?game=${encodeURIComponent(game)}&file=${encodeURIComponent(file)}`);
  }

  public async saveSaveContent(game: string, file: string, data: any): Promise<{ ok: boolean; message: string }> {
    if (this.useTauri) {
      const ok = await this.invokeTauri<boolean>('update_save_content', {
        gamePath: this.resolvePath(game),
        saveName: file,
        updates: data,
      });
      return { ok, message: ok ? 'Partida guardada' : 'No se pudo guardar' };
    }
    return this.request('/api/saves/content', {
      method: 'POST',
      body: JSON.stringify({ game, file, ...data }),
    });
  }

  public async backupSaves(game: string): Promise<{ ok: boolean; backup_path: string; timestamp: string }> {
    if (this.useTauri) {
      const path = await this.invokeTauri<string>('backup_saves', {
        gameName: game,
        gamePath: this.resolvePath(game),
      });
      const m = path.match(/snapshot-(\d+)/);
      return { ok: true, backup_path: path, timestamp: m ? m[1] : path };
    }
    return this.request('/api/saves/backup', {
      method: 'POST',
      body: JSON.stringify({ game }),
    });
  }

  // Data Browser
  public async getData(game: string, cat: string): Promise<{ category: string; items: DataItem[]; count: number }> {
    if (this.useTauri) {
      return this.invokeTauri<{ category: string; items: DataItem[]; count: number }>('get_data', {
        gamePath: this.resolvePath(game),
        category: cat,
      });
    }
    return this.request(`/api/data?game=${encodeURIComponent(game)}&cat=${encodeURIComponent(cat)}`);
  }

  // Sync
  public async getSyncStatus(): Promise<SyncStatus> {
    if (this.useTauri) {
      return this.invokeTauri<SyncStatus>('get_sync_status');
    }
    return this.request('/api/sync/status');
  }

  public async testWebdav(url: string, user: string, password: string): Promise<string> {
    if (this.useTauri) {
      return this.invokeTauri<string>('test_webdav', { url, user, password });
    }
    throw new Error('WebDAV solo está disponible en la aplicación de escritorio');
  }

  public async executeWebdavSync(
    mode: 'push' | 'pull',
    url: string,
    user: string,
    password: string,
  ): Promise<{ ok: boolean; mode: string; results: any[] }> {
    if (this.useTauri) {
      return this.invokeTauri<{ ok: boolean; mode: string; results: any[] }>('execute_webdav_sync', {
        mode,
        url,
        user,
        password,
      });
    }
    throw new Error('WebDAV solo está disponible en la aplicación de escritorio');
  }

  public async executeSync(mode: 'push' | 'pull', folder?: string): Promise<{ ok: boolean; mode: string; results: any[] }> {
    if (this.useTauri) {
      return this.invokeTauri<{ ok: boolean; mode: string; results: any[] }>('execute_sync', { mode, folder });
    }
    return this.request('/api/sync/execute', {
      method: 'POST',
      body: JSON.stringify({ mode, folder }),
    });
  }

  // Decrypt
  public async decrypt(game: string, recreate: boolean = false): Promise<{ success_count: number; failed_count: number; output_dir: string; log: string }> {
    if (this.useTauri) {
      const path = this.resolvePath(game);
      // Need encryption key - read from project
      const keyResult = await this.invokeTauri<string | null>('read_encryption_key', { gamePath: path });
      if (!keyResult) {
        throw new Error('No se encontró la clave de encriptación');
      }
      return this.invokeTauri<{ success_count: number; failed_count: number; output_dir: string; log: string }>('decrypt_game_assets', {
        gamePath: path,
        encryptionKey: keyResult,
      });
    }
    return this.request('/api/decrypt', {
      method: 'POST',
      body: JSON.stringify({ game, recreate }),
    });
  }

  // Tools
  public async setupMods(game: string): Promise<{ ok: boolean; mods_dir: string; created: boolean }> {
    if (this.useTauri) {
      return this.invokeTauri<{ ok: boolean; mods_dir: string; created: boolean }>('setup_mods', { gamePath: this.resolvePath(game) });
    }
    return this.request('/api/tools/mods', {
      method: 'POST',
      body: JSON.stringify({ game }),
    });
  }

  public async openTarget(target: string): Promise<{ ok: boolean }> {
    if (this.useTauri) {
      try {
        await import('@tauri-apps/plugin-shell').then(({ open }) => {
          open(target);
        });
        return { ok: true };
      } catch (e) {
        // Fallback to Rust command
        return this.invokeTauri<{ ok: boolean }>('open_target', { target });
      }
    }
    return this.request(`/api/open?target=${encodeURIComponent(target)}`);
  }

  // Updates
  public async checkUpdate(): Promise<{ update_available: boolean; tag_name: string; current_version: string; url: string; error?: string }> {
    if (this.useTauri) {
      return this.invokeTauri<{ update_available: boolean; tag_name: string; current_version: string; url: string }>('check_update');
    }
    return this.request('/api/update/check');
  }

  // Config
  public async getConfig(): Promise<AppConfig> {
    if (this.useTauri) {
      return this.invokeTauri<AppConfig>('get_config');
    }
    return this.request('/api/config');
  }

  public async updateConfig(cfg: Partial<AppConfig>): Promise<{ ok: boolean; config: AppConfig }> {
    if (this.useTauri) {
      return this.invokeTauri<{ ok: boolean; config: AppConfig }>('update_config', { config: cfg });
    }
    return this.request('/api/config', {
      method: 'POST',
      body: JSON.stringify(cfg),
    });
  }

  // Status
  public async getStatus(): Promise<any> {
    if (this.useTauri) {
      return this.invokeTauri<any>('get_status');
    }
    return this.request('/api/status');
  }

  public async getVersion(): Promise<string> {
    const status = await this.getStatus();
    return status.version || '0.0.0';
  }

  // Game Detection
  public async detectGameEngine(gamePath: string): Promise<{ ok: boolean; root: string; engine: string; engineLabel: string; isWeb: boolean; isIncomplete: boolean }> {
    if (this.useTauri) {
      return this.invokeTauri<{ ok: boolean; root: string; engine: string; engineLabel: string; isWeb: boolean; isIncomplete: boolean }>('detect_game_engine', { gamePath });
    }
    return { ok: false, root: gamePath, engine: '', engineLabel: '', isWeb: false, isIncomplete: false };
  }

  // RTP (paquetes de recursos de RPG Maker XP/VX/VX Ace)
  public async checkRtp(gamePath: string, engine: string): Promise<RtpStatus> {
    if (this.useTauri) {
      return this.invokeTauri<RtpStatus>('check_rtp', { gamePath, engine });
    }
    return { required: false, found: true, names: [], missing: [], paths: [], search_dir: '', rtp_dir: null };
  }

  // Runtimes nativos (mkxp-z / EasyRPG Player)
  public async getRuntimes(): Promise<RuntimeStatus> {
    if (this.useTauri) {
      return this.invokeTauri<RuntimeStatus>('get_runtimes');
    }
    return { mkxpz: false, easyrpg: false, wine: false, dir: '' };
  }

  public async ensureRuntimes(): Promise<RuntimeInstall> {
    if (this.useTauri) {
      return this.invokeTauri<RuntimeInstall>('ensure_runtimes');
    }
    return { mkxpz: false, easyrpg: false, wine: false, messages: [] };
  }

  // Cover Images
  public async getCoverImage(gameName: string, gamePath?: string): Promise<{ found: boolean; data?: number[]; mime_type: string }> {
    if (this.useTauri) {
      const path = gamePath || this.resolvePath(gameName);
      const key = `${path}::${gameName}`;
      let cached = this.coverCache.get(key);
      if (!cached) {
        cached = this.invokeTauri<{ found: boolean; data?: number[]; mime_type: string }>(
          'get_cover_image',
          { gameName, gamePath: path },
        ).catch((err) => {
          this.coverCache.delete(key);
          throw err;
        });
        this.coverCache.set(key, cached);
      }
      return cached;
    }
    return { found: false, mime_type: '' };
  }

  // Translation (textos MV/MZ)
  public async getTranslation(gameName: string, gamePath: string): Promise<TranslationView> {
    if (this.useTauri) {
      return this.invokeTauri<TranslationView>('get_translation', { gameName, gamePath });
    }
    throw new Error('La traducción solo está disponible en la aplicación de escritorio');
  }

  public async saveTranslation(
    gameName: string,
    entries: Record<string, string>,
    targetLang?: string,
    gamePath?: string,
  ): Promise<{ ok: boolean; translated: number }> {
    if (this.useTauri) {
      return this.invokeTauri<{ ok: boolean; translated: number }>('save_translation', {
        gameName,
        entries,
        targetLang: targetLang ?? null,
        gamePath: gamePath ?? null,
      });
    }
    throw new Error('La traducción solo está disponible en la aplicación de escritorio');
  }

  public async clearTranslation(gameName: string, gamePath?: string): Promise<{ ok: boolean; translated: number }> {
    if (this.useTauri) {
      return this.invokeTauri<{ ok: boolean; translated: number }>('clear_translation', {
        gameName,
        gamePath: gamePath ?? null,
      });
    }
    throw new Error('La traducción solo está disponible en la aplicación de escritorio');
  }

  public async exportTranslation(gameName: string, gamePath: string, path: string): Promise<string> {
    if (this.useTauri) {
      return this.invokeTauri<string>('export_translation', { gameName, gamePath, path });
    }
    throw new Error('La traducción solo está disponible en la aplicación de escritorio');
  }

  public async importTranslation(gameName: string, gamePath: string, path: string): Promise<TranslationView> {
    if (this.useTauri) {
      return this.invokeTauri<TranslationView>('import_translation', { gameName, gamePath, path });
    }
    throw new Error('La traducción solo está disponible en la aplicación de escritorio');
  }

  public async getGlossary(): Promise<Record<string, string>> {
    if (this.useTauri) {
      return this.invokeTauri<Record<string, string>>('get_glossary');
    }
    return {};
  }

  public async saveGlossary(entries: Record<string, string>): Promise<number> {
    if (this.useTauri) {
      return this.invokeTauri<number>('save_glossary', { entries });
    }
    throw new Error('La traducción solo está disponible en la aplicación de escritorio');
  }

  public async autoTranslate(gameName: string, originals: string[], targetLang: string, gamePath?: string): Promise<AutoTranslateResult> {
    if (this.useTauri) {
      return this.invokeTauri<AutoTranslateResult>('auto_translate', {
        gameName,
        originals,
        targetLang,
        gamePath: gamePath ?? null,
      });
    }
    throw new Error('La traducción solo está disponible en la aplicación de escritorio');
  }

  // SSE Events (HTTP only - Tauri uses different mechanism)
  public listenEvents(callbacks: {
    onProgress?: (data: any) => void;
    onServerStarted?: (data: any) => void;
    onServerStopped?: (data: any) => void;
    onSyncComplete?: (data: any) => void;
    onGameLaunched?: (data: any) => void;
    onTranslationProgress?: (data: any) => void;
    onRuntimeProgress?: (data: any) => void;
  }): () => void {
    if (this.useTauri) {
      // Eventos nativos de Tauri (el backend usa app.emit)
      let unlisteners: Array<() => void> = [];
      let cancelled = false;
      import('@tauri-apps/api/event').then(async ({ listen }) => {
        const reg = async (name: string, cb?: (data: any) => void) => {
          if (!cb) return;
          const un = await listen(name, (e: any) => cb(e.payload));
          if (cancelled) un(); else unlisteners.push(un);
        };
        await reg('extraction_progress', callbacks.onProgress);
        await reg('server_started', callbacks.onServerStarted);
        await reg('server_stopped', callbacks.onServerStopped);
        await reg('sync_complete', callbacks.onSyncComplete);
        await reg('game_launched', callbacks.onGameLaunched);
        await reg('translation_progress', callbacks.onTranslationProgress);
        await reg('runtime_progress', callbacks.onRuntimeProgress);
      }).catch(() => {});
      return () => {
        cancelled = true;
        unlisteners.forEach((un) => un());
        unlisteners = [];
      };
    }
    if (!this.baseUrl) {
      return () => {};
    }

    const sse = new EventSource(`${this.baseUrl}/api/events`);
    
    sse.addEventListener('extraction_progress', (e) => {
      callbacks.onProgress?.(JSON.parse(e.data));
    });
    sse.addEventListener('server_started', (e) => {
      callbacks.onServerStarted?.(JSON.parse(e.data));
    });
    sse.addEventListener('server_stopped', (e) => {
      callbacks.onServerStopped?.(JSON.parse(e.data));
    });
    sse.addEventListener('sync_complete', (e) => {
      callbacks.onSyncComplete?.(JSON.parse(e.data));
    });
    sse.addEventListener('game_launched', (e) => {
      callbacks.onGameLaunched?.(JSON.parse(e.data));
    });
    sse.addEventListener('translation_progress', (e) => {
      callbacks.onTranslationProgress?.(JSON.parse(e.data));
    });

    return () => sse.close();
  }
}

export const api = new ApiClient();
