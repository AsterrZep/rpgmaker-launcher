export type Lang = 'es' | 'en';

export const translations = {
  es: {
    appTitle: "RPG Maker Launcher",
    subtitle: "Lanzador de juegos de RPG Maker & Ren'Py",
    library: "Mi Biblioteca",
    gamesInstalled: "juegos instalados",
    lastSync: "Última sincronización",
    searchPlaceholder: "Buscar juegos...",
    filter: "Filtrar",
    emptyLibrary: "No hay juegos todavía.\nColoca los archivos .zip junto al lanzador y pulsa Actualizar.",
    dragDropZip: "¡Suelta los archivos .zip aquí para añadirlos!",
    
    // Nav & Actions
    navPlay: "Biblioteca",
    navPlugins: "Plugins",
    navSaves: "Partidas",
    navData: "Datos",
    navMods: "Mods",
    navSync: "Sync",
    navDecrypt: "Descifrar",
    navShortcuts: "Atajos",
    navQuit: "Salir",
    navSettings: "Configuración",
    navTranslation: "Traducción",

    btnPlay: "Jugar",
    btnStopServer: "Detener servidor",
    btnRefresh: "Actualizar",
    btnSave: "Guardar Cambios",
    btnCancel: "Cancelar",
    btnClose: "Cerrar",
    btnBackup: "Copia de seguridad",
    btnRestore: "Restaurar",
    btnExport: "Exportar",
    btnDelete: "Borrar",
    btnEnableAll: "Todo ON",
    btnDisableAll: "Todo OFF",
    btnPush: "Enviar al destino →",
    btnPull: "← Traer del destino",
    btnChangeFolder: "Cambiar...",
    btnOpenFolder: "Abrir carpeta",

    // Header toggles & update
    toggleWebKit: "WebKit",
    toggleDelZip: "Borrar .zip",
    toggleWebKitTip: "Usar el visor WebKit (más ligero) en vez del navegador",
    toggleDelZipTip: "Eliminar el .zip tras extraerlo",
    updateChipTip: "Nueva versión disponible. Clic para ver las releases.",
    modsReadyToast: "Carpeta de mods lista y abierta. Cada .js se inyecta al arrancar; recarga con F5.",
    quitTip: "Cerrar el lanzador",

    // Settings
    settingsTitle: "Configuración",
    settingsDesc: "Elige la carpeta donde se guardarán los juegos y archivos .zip.",
    settingsGamesFolder: "Carpeta de juegos:",
    settingsDefaultFolder: "Por defecto: %s",
    settingsRtpFolder: "Carpeta RTP:",
    settingsRtpPlaceholder: "Opcional: carpeta con Standard, RPGVX o RPGVXAce",
    settingsRtpHint: "Los RTP son recursos compartidos de XP/VX/VX Ace. También puedes copiarlos en la carpeta rtp del lanzador.",

    // RTP notice & guide
    rtpMissingTitle: "Faltan recursos RTP",
    rtpMissingBody: "Este juego pide %s y no se encontró. Copia la carpeta del RTP en %s o elige su ubicación en Configuración.",
    rtpGuideBtn: "Guía RTP",
    rtpGuideTitle: "Cómo instalar los RTP",
    rtpGuideDesc: "Los RTP son recursos compartidos de RPG Maker (gráficos y sonidos). Usa el de la versión del juego: Standard (XP), RPGVX (VX) o RPGVXAce (VX Ace).",
    rtpGuideStep1: "1. Descarga el paquete RTP oficial de tu versión de RPG Maker.",
    rtpGuideStep2: "2. Extrae el instalador con innoextract o ejecútalo con Wine.",
    rtpGuideStep3: "3. Copia la carpeta que contiene Audio y Graphics, con el nombre Standard, RPGVX o RPGVXAce, dentro de:",
    rtpGuideStep4: "4. También puedes indicar su carpeta en Configuración; el lanzador la usará al iniciar con mkxp-z.",
    rtpGuideOpenSite: "Abrir página oficial",
    rtpGuideClose: "Cerrar",
    rtpGuideWine: "En Windows: %s",

    // Cards
    playedHours: "jugado",
    playedNow: "Jugado ahora",
    playedMin: "Jugado hace %d min",
    playedHoursAgo: "Jugado hace %d h",
    playedDaysAgo: "Jugado hace %d d",
    neverPlayed: "Sin jugar aún",
    incompleteBadge: "Incompleto",
    incompleteNotice: "Descarga incompleta (faltan archivos)",
    
    // Status Bar
    serverActive: "Servidor activo:",
    serverPort: "Puerto",
    serverStopped: "Servidor detenido",
    runtimeReady: "RPG Maker Engine Runtime v{version}",

    // Modals
    pluginsTitle: "Plugins",
    pluginsDesc: "Gestión y análisis de compatibilidad de scripts WebKit/nw.js",
    savesTitle: "Gestor de Partidas",
    savesDesc: "Copias de seguridad, restauración y edición de partidas",
    saveEditorTitle: "Editor de Partidas",
    saveEditorWarning: "⚠ Cierra el juego antes de editar: si está abierto, su autoguardado puede sobrescribir tus cambios.",
    saveEditorGold: "Oro del Grupo",
    saveEditorItems: "Objetos",
    saveEditorVariables: "Variables",
    saveEditorSwitches: "Interruptores (Switches)",
    saveEditorGeneral: "General",
    dataTitle: "Navegador de Base de Datos",
    syncTitle: "Sincronización de Partidas",
    syncDestFolder: "Carpeta de destino:",
    syncAutoToggle: "Sincronizar automáticamente al cerrar una partida",
    decryptTitle: "Herramienta de Descifrado",
    decryptNotice: "Descifra archivos .rgssad/.rgss2a/.rgss3a o assets cifrados de RPG Maker MV/MZ.",
    shortcutsTitle: "Atajos de Teclado y Preferencias",
    
    // Toasts
    toastServerStarted: "Servidor iniciado en puerto %d",
    toastServerStopped: "Servidor detenido (%d seg jugados)",
    toastSaved: "Partida guardada con éxito",
    toastSyncDone: "Sincronización completada",
    toastBackupDone: "Copia de seguridad creada",

    // Traducción
    translationTitle: "Traducción de Textos",
    translationDesc: "Extrae los textos del juego y tradúcelos a mano o con IA. No modifica los archivos originales.",
    translationUnsupported: "Este juego no tiene textos JSON de RPG Maker MV/MZ.",
    translationSearch: "Buscar texto original o traducción...",
    translationAll: "Todos",
    translationPending: "Sin traducir",
    translationTranslated: "Traducidos",
    translationLang: "Idioma destino",
    translationSave: "Guardar",
    translationSaved: "Traducción guardada. Si el juego está abierto, se actualiza en vivo.",
    translationImport: "Importar",
    translationExport: "Exportar",
    translationAuto: "Auto-traducir (IA)",
    translationClear: "Borrar traducciones",
    translationClearConfirm: "¿Borrar todas las traducciones guardadas de este juego?",
    translationShowMore: "Mostrar más",
    translationEmpty: "No hay textos que coincidan.",
    translationNoPending: "No hay textos sin traducir.",
    translationStats: "%d de %d traducidos",
    translationCount: "%d apariciones",
    translationUnsaved: "Cambios sin guardar",
    translationProgress: "Traduciendo lote %d/%d...",
    translationDone: "Traducción terminada",
    translationReused: "Reutilizadas de otros juegos: %d",
    translationGlossary: "Glosario (términos fijos para la IA)",
    translationGlossaryHint: "Un término por línea: original = traducción. Se incluye en el prompt de la IA. También se reutilizan traducciones de otros juegos al mismo idioma.",
    translationGlossarySave: "Guardar glosario",
    translationGlossarySaved: "Glosario guardado",
    translationAiTitle: "Ajustes de IA (OpenAI, Ollama, LM Studio...)",
    translationAiBaseUrl: "URL base",
    translationAiKey: "Clave API (vacía para local)",
    translationAiModel: "Modelo",
    translationAiSave: "Guardar ajustes IA",
    translationAiSaved: "Ajustes de IA guardados",
    translationOriginal: "Texto original",
    translationTarget: "Traducción",
    translationApplyNote: "La traducción se aplica en vivo si el juego está abierto; el engranaje de arriba a la derecha la vuelve a aplicar.",
  },
  en: {
    appTitle: "RPG Maker Launcher",
    subtitle: "RPG Maker & Ren'Py Game Launcher",
    library: "My Library",
    gamesInstalled: "installed games",
    lastSync: "Last sync",
    searchPlaceholder: "Search games...",
    filter: "Filter",
    emptyLibrary: "No games yet.\nPlace .zip files next to the launcher and click Refresh.",
    dragDropZip: "Drop .zip files here to add them!",
    
    // Nav & Actions
    navPlay: "Library",
    navPlugins: "Plugins",
    navSaves: "Saves",
    navData: "Data",
    navMods: "Mods",
    navSync: "Sync",
    navDecrypt: "Decrypt",
    navShortcuts: "Shortcuts",
    navQuit: "Quit",
    navSettings: "Settings",
    navTranslation: "Translation",

    btnPlay: "Play",
    btnStopServer: "Stop Server",
    btnRefresh: "Refresh",
    btnSave: "Save Changes",
    btnCancel: "Cancel",
    btnClose: "Close",
    btnBackup: "Backup",
    btnRestore: "Restore",
    btnExport: "Export",
    btnDelete: "Delete",
    btnEnableAll: "All ON",
    btnDisableAll: "All OFF",
    btnPush: "Push to Destination →",
    btnPull: "← Pull from Destination",
    btnChangeFolder: "Change...",
    btnOpenFolder: "Open Folder",

    // Header toggles & update
    toggleWebKit: "WebKit",
    toggleDelZip: "Delete .zip",
    toggleWebKitTip: "Use the WebKit viewer (lighter) instead of the browser",
    toggleDelZipTip: "Delete the .zip after extracting",
    updateChipTip: "New version available. Click to view releases.",
    modsReadyToast: "Mods folder ready and opened. Every .js is injected on launch; reload with F5.",
    quitTip: "Close the launcher",

    // Settings
    settingsTitle: "Settings",
    settingsDesc: "Choose the folder where games and .zip files will be stored.",
    settingsGamesFolder: "Games folder:",
    settingsDefaultFolder: "Default: %s",
    settingsRtpFolder: "RTP folder:",
    settingsRtpPlaceholder: "Optional: folder with Standard, RPGVX or RPGVXAce",
    settingsRtpHint: "RTPs are shared XP/VX/VX Ace resources. You can also copy them into the launcher's rtp folder.",

    // RTP notice & guide
    rtpMissingTitle: "Missing RTP resources",
    rtpMissingBody: "This game requests %s and it was not found. Copy the RTP folder into %s or pick its location in Settings.",
    rtpGuideBtn: "RTP Guide",
    rtpGuideTitle: "How to install RTPs",
    rtpGuideDesc: "RTPs are shared RPG Maker resources (graphics and sounds). Use the one for the game version: Standard (XP), RPGVX (VX) or RPGVXAce (VX Ace).",
    rtpGuideStep1: "1. Download the official RTP package for your RPG Maker version.",
    rtpGuideStep2: "2. Extract the installer with innoextract or run it with Wine.",
    rtpGuideStep3: "3. Copy the folder that contains Audio and Graphics, named Standard, RPGVX or RPGVXAce, into:",
    rtpGuideStep4: "4. You can also pick its folder in Settings; the launcher will use it when starting with mkxp-z.",
    rtpGuideOpenSite: "Open official page",
    rtpGuideClose: "Close",
    rtpGuideWine: "On Windows: %s",

    // Cards
    playedHours: "played",
    playedNow: "Played just now",
    playedMin: "Played %d min ago",
    playedHoursAgo: "Played %d h ago",
    playedDaysAgo: "Played %d d ago",
    neverPlayed: "Not played yet",
    incompleteBadge: "Incomplete",
    incompleteNotice: "Incomplete download (missing files)",

    // Status Bar
    serverActive: "Active Server:",
    serverPort: "Port",
    serverStopped: "Server stopped",
    runtimeReady: "RPG Maker Engine Runtime v{version}",

    // Modals
    pluginsTitle: "Plugins",
    pluginsDesc: "Manage and analyze WebKit / nw.js compatibility",
    savesTitle: "Save Manager",
    savesDesc: "Backups, snapshots, and save editing",
    saveEditorTitle: "Save Editor",
    saveEditorWarning: "⚠ Close the game before editing: autosaves might overwrite your changes.",
    saveEditorGold: "Party Gold",
    saveEditorItems: "Items",
    saveEditorVariables: "Variables",
    saveEditorSwitches: "Switches",
    saveEditorGeneral: "General",
    dataTitle: "Database Browser",
    syncTitle: "Save Sync",
    syncDestFolder: "Destination folder:",
    syncAutoToggle: "Automatically sync saves when closing a game",
    decryptTitle: "Decryption Tool",
    decryptNotice: "Decrypts .rgssad/.rgss2a/.rgss3a and RPG Maker MV/MZ encrypted assets.",
    shortcutsTitle: "Shortcuts & Preferences",

    // Toasts
    toastServerStarted: "Server started on port %d",
    toastServerStopped: "Server stopped (%d sec played)",
    toastSaved: "Save file updated successfully",
    toastSyncDone: "Sync completed",
    toastBackupDone: "Backup created",

    // Translation
    translationTitle: "Text Translation",
    translationDesc: "Extract the game texts and translate them manually or with AI. Original files are not modified.",
    translationUnsupported: "This game has no RPG Maker MV/MZ JSON texts.",
    translationSearch: "Search original text or translation...",
    translationAll: "All",
    translationPending: "Untranslated",
    translationTranslated: "Translated",
    translationLang: "Target language",
    translationSave: "Save",
    translationSaved: "Translation saved. If the game is open, it updates live.",
    translationImport: "Import",
    translationExport: "Export",
    translationAuto: "Auto-translate (AI)",
    translationClear: "Clear translations",
    translationClearConfirm: "Clear all saved translations for this game?",
    translationShowMore: "Show more",
    translationEmpty: "No matching texts.",
    translationNoPending: "No texts left to translate.",
    translationStats: "%d of %d translated",
    translationCount: "%d occurrences",
    translationUnsaved: "Unsaved changes",
    translationProgress: "Translating batch %d/%d...",
    translationDone: "Translation finished",
    translationReused: "Reused from other games: %d",
    translationGlossary: "Glossary (fixed terms for AI)",
    translationGlossaryHint: "One term per line: original = translation. It is included in the AI prompt. Translations from other games in the same language are also reused.",
    translationGlossarySave: "Save glossary",
    translationGlossarySaved: "Glossary saved",
    translationAiTitle: "AI settings (OpenAI, Ollama, LM Studio...)",
    translationAiBaseUrl: "Base URL",
    translationAiKey: "API key (empty for local)",
    translationAiModel: "Model",
    translationAiSave: "Save AI settings",
    translationAiSaved: "AI settings saved",
    translationOriginal: "Original text",
    translationTarget: "Translation",
    translationApplyNote: "Translation is applied live when the game is open; the gear at the top right applies it again.",
  }
};

let currentLang: Lang = 'es';

export function getLang(): Lang {
  return currentLang;
}

export function setLang(lang: Lang): void {
  currentLang = lang;
  document.documentElement.lang = lang;
}

export function t(key: keyof typeof translations.es, ...args: (string | number)[]): string {
  const dict = translations[currentLang] || translations.es;
  let text = dict[key] || translations.es[key] || key;
  if (args.length > 0) {
    args.forEach(arg => {
      text = text.replace(/%[ds]/, String(arg));
    });
  }
  return text;
}
