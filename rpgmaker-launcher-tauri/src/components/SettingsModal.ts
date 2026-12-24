import { api } from '../api';
import { t } from '../i18n';
import { toasts } from './Toasts';

const isTauri = Boolean((window as any).__TAURI_INTERNALS__);
async function pickFolder(): Promise<string | null> {
  if (!isTauri) return null;
  const { open } = await import('@tauri-apps/plugin-dialog');
  const sel = (await open({ directory: true, multiple: false, title: t('settingsTitle') })) as unknown as string | string[] | null;
  if (typeof sel === 'string') return sel;
  if (Array.isArray(sel) && sel.length > 0) return sel[0];
  return null;
}

export class SettingsModal {
  private folder: string = '';
  private rtpFolder: string = '';
  private modalEl: HTMLElement | null = null;

  constructor(private onClose?: () => void) {}

  public async open(): Promise<void> {
    this.modalEl = document.createElement('div');
    this.modalEl.className = 'fixed inset-0 z-50 flex items-center justify-center p-4 bg-background/80 select-none';

    this.modalEl.innerHTML = `
      <div class="relative w-full max-w-[620px] bg-surface-container border border-border rounded-xl shadow-2xl overflow-hidden flex flex-col max-h-[calc(100vh-1.5rem)] animate-in fade-in zoom-in-95 duration-200">
        <!-- Header -->
        <div class="px-6 py-4 border-b border-border bg-surface-container-low shrink-0">
          <div class="flex justify-between items-center mb-2">
            <div class="flex items-center gap-2.5">
              <span class="material-symbols-outlined text-primary text-[24px]">settings</span>
              <h2 class="font-bold text-headline-md text-text-primary">${t('settingsTitle')}</h2>
            </div>
            <button class="btn-close w-8 h-8 rounded-lg flex items-center justify-center hover:bg-surface-container-highest text-text-muted hover:text-text-primary transition-colors">
              <span class="material-symbols-outlined text-[20px]">close</span>
            </button>
          </div>
          <p class="text-[11px] text-text-muted">
            ${t('settingsDesc')}
          </p>

          <!-- Games folder bar -->
          <div class="flex items-center gap-2 mt-3 p-2 rounded-lg bg-surface border border-border">
            <span class="text-[11px] font-bold text-text-faint uppercase shrink-0">${t('settingsGamesFolder')}</span>
            <input
              id="input-games-folder"
              class="flex-1 min-w-0 bg-transparent border-none text-body-md text-primary font-mono focus:outline-none truncate"
              placeholder="${t('settingsDefaultFolder', '')}"
              type="text"
            />
            <button id="btn-pick-folder" class="${isTauri ? 'flex' : 'hidden'} items-center gap-1 px-2.5 py-1 rounded bg-surface-container hover:bg-surface-container-high text-label-md font-semibold border border-border text-on-surface transition-colors shrink-0">
              <span class="material-symbols-outlined text-[16px] text-primary">drive_folder_upload</span>
              <span>${t('btnChangeFolder')}</span>
            </button>
            <button id="btn-open-folder" class="p-1.5 rounded bg-surface-container hover:bg-surface-container-high text-text-muted hover:text-primary border border-border transition-colors disabled:opacity-40 disabled:pointer-events-none" title="${t('btnOpenFolder')}" disabled>
              <span class="material-symbols-outlined text-[16px]">folder_open</span>
            </button>
          </div>

          <!-- RTP folder bar -->
          <div class="flex items-center gap-2 mt-2 p-2 rounded-lg bg-surface border border-border">
            <span class="text-[11px] font-bold text-text-faint uppercase shrink-0">${t('settingsRtpFolder')}</span>
            <input
              id="input-rtp-folder"
              class="flex-1 min-w-0 bg-transparent border-none text-body-md text-primary font-mono focus:outline-none truncate"
              placeholder="${t('settingsRtpPlaceholder')}"
              type="text"
            />
            <button id="btn-pick-rtp" class="${isTauri ? 'flex' : 'hidden'} items-center gap-1 px-2.5 py-1 rounded bg-surface-container hover:bg-surface-container-high text-label-md font-semibold border border-border text-on-surface transition-colors shrink-0">
              <span class="material-symbols-outlined text-[16px] text-primary">drive_folder_upload</span>
              <span>${t('btnChangeFolder')}</span>
            </button>
            <button id="btn-open-rtp" class="p-1.5 rounded bg-surface-container hover:bg-surface-container-high text-text-muted hover:text-primary border border-border transition-colors disabled:opacity-40 disabled:pointer-events-none" title="${t('btnOpenFolder')}" disabled>
              <span class="material-symbols-outlined text-[16px]">folder_open</span>
            </button>
          </div>
          <p class="text-[10px] text-text-muted mt-1.5 leading-snug">${t('settingsRtpHint')}</p>

          <!-- Runtimes bar -->
          <div class="flex items-center gap-2 mt-2 p-2 rounded-lg bg-surface border border-border">
            <span class="text-[11px] font-bold text-text-faint uppercase shrink-0">${t('settingsRuntimes')}</span>
            <div id="runtime-status" class="flex-1 min-w-0 text-[11px] text-text-muted font-mono truncate">...</div>
            <button id="btn-install-runtimes" class="flex items-center gap-1 px-2.5 py-1 rounded bg-surface-container hover:bg-surface-container-high text-label-md font-semibold border border-border text-on-surface transition-colors shrink-0 disabled:opacity-50">
              <span class="material-symbols-outlined text-[16px] text-primary">download</span>
              <span>${t('btnInstallRuntimes')}</span>
            </button>
          </div>
          <p class="text-[10px] text-text-muted mt-1.5 leading-snug">${t('settingsRuntimesHint')}</p>
        </div>

        <!-- Footer Actions -->
        <div class="px-6 py-3 border-t border-border bg-surface-container-low flex items-center justify-end gap-2 shrink-0">
          <button id="btn-settings-close" class="px-4 py-1.5 rounded-lg bg-surface hover:bg-surface-container-high text-primary border border-border text-label-md font-semibold transition-colors">
            ${t('btnClose')}
          </button>
        </div>
      </div>
    `;

    document.body.appendChild(this.modalEl);

    // Bind close
    this.modalEl.querySelectorAll('.btn-close, #btn-settings-close').forEach((btn) => {
      btn.addEventListener('click', () => this.close());
    });
    this.modalEl.addEventListener('click', (e) => {
      if (e.target === this.modalEl) this.close();
    });

    const folderInput = this.modalEl.querySelector('#input-games-folder') as HTMLInputElement;
    folderInput?.addEventListener('change', () => {
      this.folder = folderInput.value.trim();
      void this.persistFolder();
      this.updateFolderUi();
    });

    const rtpInput = this.modalEl.querySelector('#input-rtp-folder') as HTMLInputElement;
    rtpInput?.addEventListener('change', () => {
      this.rtpFolder = rtpInput.value.trim();
      void this.persistRtpFolder();
      this.updateFolderUi();
    });

    // Selector nativo de carpetas (plugin dialog de Tauri)
    this.modalEl.querySelector('#btn-pick-folder')?.addEventListener('click', async () => {
      try {
        const dir = await pickFolder();
        if (!dir) return;
        this.folder = dir;
        if (folderInput) folderInput.value = dir;
        await this.persistFolder();
        this.updateFolderUi();
      } catch (err: any) {
        toasts.show(`${t('settingsTitle')}: ${err.message}`, 'error');
      }
    });

    this.modalEl.querySelector('#btn-open-folder')?.addEventListener('click', async () => {
      if (!this.folder) return;
      try {
        await api.openTarget(this.folder);
      } catch (err: any) {
        toasts.show(`${t('settingsTitle')}: ${err.message}`, 'error');
      }
    });

    // Selector de carpeta RTP
    this.modalEl.querySelector('#btn-pick-rtp')?.addEventListener('click', async () => {
      try {
        const dir = await pickFolder();
        if (!dir) return;
        this.rtpFolder = dir;
        if (rtpInput) rtpInput.value = dir;
        await this.persistRtpFolder();
        this.updateFolderUi();
      } catch (err: any) {
        toasts.show(`${t('settingsTitle')}: ${err.message}`, 'error');
      }
    });

    this.modalEl.querySelector('#btn-open-rtp')?.addEventListener('click', async () => {
      if (!this.rtpFolder) return;
      try {
        await api.openTarget(this.rtpFolder);
      } catch (err: any) {
        toasts.show(`${t('settingsTitle')}: ${err.message}`, 'error');
      }
    });

    this.modalEl.querySelector('#btn-install-runtimes')?.addEventListener('click', async () => {
      const btn = this.modalEl?.querySelector('#btn-install-runtimes') as HTMLButtonElement | null;
      const label = btn?.querySelector('span:last-child') as HTMLElement | null;
      if (btn) btn.disabled = true;
      if (label) label.textContent = t('runtimesDownloading');
      try {
        const res = await api.ensureRuntimes();
        const msg = res.messages.join(' · ');
        toasts.show(msg || t('btnInstallRuntimes'), res.mkxpz || res.easyrpg ? 'success' : 'warning', 5000);
      } catch (err: any) {
        toasts.show(`Runtimes: ${err.message}`, 'error');
      } finally {
        if (btn) btn.disabled = false;
        if (label) label.textContent = t('btnInstallRuntimes');
        await this.loadRuntimeStatus();
      }
    });

    await this.loadData();
    this.updateFolderUi();
    await this.loadRuntimeStatus();
  }

  private async loadRuntimeStatus(): Promise<void> {
    if (!this.modalEl) return;
    const el = this.modalEl.querySelector('#runtime-status') as HTMLElement | null;
    if (!el) return;
    try {
      const st = await api.getRuntimes();
      const mark = (ok: boolean) => (ok ? '✓' : '✗');
      el.textContent = `${t('runtimeMkxpz')} ${mark(st.mkxpz)} · ${t('runtimeEasyrpg')} ${mark(st.easyrpg)} · ${t('runtimeWine')} ${mark(st.wine)}`;
      el.title = st.dir;
    } catch (_) {
      el.textContent = '—';
    }
  }

  private updateFolderUi(): void {
    if (!this.modalEl) return;
    const openBtn = this.modalEl.querySelector('#btn-open-folder') as HTMLButtonElement;
    if (openBtn) openBtn.disabled = !this.folder;
    const openRtpBtn = this.modalEl.querySelector('#btn-open-rtp') as HTMLButtonElement;
    if (openRtpBtn) openRtpBtn.disabled = !this.rtpFolder;
  }

  private async persistRtpFolder(): Promise<void> {
    try {
      const cfg = await api.getConfig();
      if (this.rtpFolder) {
        cfg.general = { ...cfg.general, rtp_dir: this.rtpFolder };
      } else {
        cfg.general = { ...cfg.general };
        delete cfg.general.rtp_dir;
      }
      await api.updateConfig(cfg);
      toasts.show(t('settingsRtpFolder'), 'info', 2000);
      await this.loadData();
      this.updateFolderUi();
    } catch (err: any) {
      toasts.show(`Error: ${err.message}`, 'error');
    }
  }

  private async persistFolder(): Promise<void> {
    try {
      const cfg = await api.getConfig();
      cfg.general = { ...cfg.general, games_dir: this.folder };
      await api.updateConfig(cfg);
      toasts.show('Carpeta de juegos guardada', 'info', 2000);
      await this.loadData();
      this.updateFolderUi();
    } catch (err: any) {
      toasts.show(`Error al guardar carpeta: ${err.message}`, 'error');
    }
  }

  private async loadData(): Promise<void> {
    try {
      const cfg = await api.getConfig();
      this.folder = (cfg.general?.games_dir || '').trim();
      const folderInput = this.modalEl?.querySelector('#input-games-folder') as HTMLInputElement;
      if (folderInput) {
        folderInput.value = this.folder;
      }
      this.rtpFolder = (cfg.general?.rtp_dir || '').trim();
      const rtpInput = this.modalEl?.querySelector('#input-rtp-folder') as HTMLInputElement;
      if (rtpInput) {
        rtpInput.value = this.rtpFolder;
      }
      await this.renderPlaceholder();
    } catch (err: any) {
      toasts.show(`Error al cargar config: ${err.message}`, 'error');
    }
  }

  private async renderPlaceholder(): Promise<void> {
    if (!this.modalEl) return;
    const folderInput = this.modalEl.querySelector('#input-games-folder') as HTMLInputElement;
    if (!folderInput) return;
    const { api } = await import('../api');
    const defaultGamesDir = api.getBaseUrl().replace('/api', '') + '/games'; // fallback visual
    folderInput.placeholder = t('settingsDefaultFolder', defaultGamesDir);
  }

  public close(): void {
    this.modalEl?.remove();
    this.modalEl = null;
    this.onClose?.();
  }
}