#!/usr/bin/env bash
#
# RPG Maker Launcher - instalación de dependencias y runtimes
#
# Instala:
#   1. Dependencias del sistema (python3-tk, unzip, SDL, herramientas de build)
#   2. EasyRPG Player        (RPG Maker 2000 / 2003)
#   3. mkxp-z compilado      (RPG Maker XP / VX / VX Ace)
#   4. Acceso directo de la app en el escritorio Linux / Chrome OS
#
# Uso:  ./install.sh
#

set -euo pipefail

BASEDIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUNTIMES="$BASEDIR/runtimes"
WORKDIR="${RPGMAKER_BUILD_DIR:-/tmp/rpgmaker-build}"
OBS_BASE="https://download.opensuse.org/repositories/home:/easyrpg/Debian_13/amd64"
EASYRPG_VER="0.8.1.1-3+14.3"
LIBLCF_VER="0.8.1-3+14.3"
JOBS="$(nproc)"

c_log()  { printf '\033[1;34m[install]\033[0m EN: %s\n\033[1;34m[install]\033[0m ES: %s\n' "$1" "$2"; }
c_ok()   { printf '\033[1;32m[ok]     \033[0m EN: %s\n\033[1;32m[ok]     \033[0m ES: %s\n' "$1" "$2"; }
c_warn() { printf '\033[1;33m[warn]   \033[0m EN: %s\n\033[1;33m[aviso]  \033[0m ES: %s\n' "$1" "$2"; }
c_err()  { printf '\033[1;31m[error]  \033[0m EN: %s\n\033[1;31m[error]  \033[0m ES: %s\n' "$1" "$2"; }

need_sudo() {
  if [ "$(id -u)" -eq 0 ]; then
    SUDO=""
  elif command -v sudo >/dev/null 2>&1; then
    SUDO="sudo"
  else
    c_err "You need root privileges. Run with sudo or from a sudo-enabled account." \
          "Necesitas privilegios de root. Ejecuta con sudo o desde una cuenta con sudo."
    exit 1
  fi
}

die() { c_err "$1" "$2"; exit 1; }

# ---------------------------------------------------------------- requisitos
need_sudo
[ -x "$(command -v apt-get)" ] || die "Only Debian/Ubuntu systems (apt) are supported." \
                                      "Solo se soportan sistemas Debian/Ubuntu (apt)."

# ----------------------------------------------------- dependencias del sistema
c_log "Installing system dependencies (apt)..." \
      "Instalando dependencias del sistema (apt)..."
$SUDO apt-get update -qq
$SUDO apt-get install -y --no-install-recommends \
  unzip ca-certificates wget curl git \
  build-essential cmake pkg-config ninja-build meson \
  ruby-dev \
  libsdl2-dev libsdl2-image-dev libsdl2-ttf-dev libsdl2-mixer-dev \
  libopenal-dev libphysfs-dev libgl1-mesa-dev libfluidsynth-dev \
  libpng-dev zlib1g-dev libtheora-dev libvorbis-dev libogg-dev \
  libfreetype-dev libpixman-1-dev libuchardet-dev libbz2-dev \
  libmp3lame-dev libmpg123-dev libjack-jackd2-dev libsndfile1-dev
c_ok "System dependencies installed." \
     "Dependencias del sistema instaladas."

# ------------------------------------------------------------- EasyRPG Player
if command -v easyrpg-player >/dev/null 2>&1; then
  c_ok "easyrpg-player is already installed ($(easyrpg-player --version 2>/dev/null | head -1 || echo '?'))." \
       "easyrpg-player ya está instalado ($(easyrpg-player --version 2>/dev/null | head -1 || echo '?'))."
else
  c_log "Installing EasyRPG Player (2000/2003)..." \
        "Instalando EasyRPG Player (2000/2003)..."
  mkdir -p "$WORKDIR"
  wget -q -O "$WORKDIR/liblcf0.deb"  "$OBS_BASE/liblcf0_${LIBLCF_VER}_amd64.deb"
  wget -q -O "$WORKDIR/easyrpg.deb"  "$OBS_BASE/easyrpg-player_${EASYRPG_VER}_amd64.deb"
  $SUDO apt-get install -y --no-install-recommends "$WORKDIR/liblcf0.deb" "$WORKDIR/easyrpg.deb"
  c_ok "easyrpg-player installed (${EASYRPG_VER})." \
       "easyrpg-player instalado (${EASYRPG_VER})."
fi

# ------------------------------------------------------------------ mkxp-z
if [ -x "$RUNTIMES/mkxp-z" ]; then
  c_ok "mkxp-z already installed at $RUNTIMES/mkxp-z." \
       "mkxp-z ya está instalado en $RUNTIMES/mkxp-z."
else
  c_log "Downloading mkxp-z (XP/VX/VX Ace)..." \
        "Descargando mkxp-z (XP/VX/VX Ace)..."
  [ "$(uname -m)" = "x86_64" ] || c_warn "Prebuilt mkxp-z is for x86_64." \
                                   "El binario precompilado de mkxp-z es para x86_64."
  mkdir -p "$WORKDIR/mkxp" "$RUNTIMES"
  MKXPZ_URL="https://nightly.link/mkxp-z/mkxp-z/actions/runs/44971132051/mkxp-z.linux.ubuntu.xenial.x86_64.dev-a8f9d9e.zip"
  if wget -q -O "$WORKDIR/mkxp/mkxp-z.zip" "$MKXPZ_URL" \
     && unzip -o -q "$WORKDIR/mkxp/mkxp-z.zip" -d "$WORKDIR/mkxp"; then
    MKXPZ_BIN="$(find "$WORKDIR/mkxp" -maxdepth 1 -type f -name 'mkxp-z*' | head -1)"
    if [ -n "$MKXPZ_BIN" ]; then
      install -m755 "$MKXPZ_BIN" "$RUNTIMES/mkxp-z"
      c_ok "mkxp-z installed at $RUNTIMES/mkxp-z." \
           "mkxp-z instalado en $RUNTIMES/mkxp-z."
    else
      c_warn "mkxp-z binary not found in the download." \
             "No se encontró el binario mkxp-z en la descarga."
    fi
  else
    c_warn "Could not download mkxp-z. The launcher retries on first use." \
           "No se pudo descargar mkxp-z. El lanzador lo reintenta al primer uso."
  fi
fi

# ------------------------------------------------------ acceso directo de la app
c_log "Generating the app shortcut..." \
      "Generando acceso directo..."
mkdir -p "$HOME/.local/share/applications"
sed "s|__BASEDIR__|$BASEDIR|g" "$RUNTIMES/rpgmaker-launcher.desktop" \
  > "$HOME/.local/share/applications/rpgmaker-launcher.desktop"
if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "$HOME/.local/share/applications/rpgmaker-launcher.desktop" || true
fi
c_ok "Shortcut created: RPG Maker Launcher." \
     "Acceso directo creado: RPG Maker Launcher."

# ---------------------------------------------------------------------- fin
cat <<EOF

------------------------------------------------------------------
  RPG Maker Launcher installed. / RPG Maker Launcher instalado.

  EN:
  - Add your games as .zip (or folders) inside:
        $HOME/Games
  - Open the "RPG Maker Launcher" app from your Linux desktop's
    application menu.
  - From the terminal:
        rpgmaker-launcher
  - Web games (MZ/MV) open in the lightweight WebKit viewer
    (uses less memory than a full browser).
  - On Chrome OS the shortcut appears in chrome://apps
    (if it does not, restart the Linux container or log out/in).

  ES:
  - Añade tus juegos como .zip (o carpetas) dentro de:
        $HOME/Games
  - Abre la app "RPG Maker Launcher" desde el menú de aplicaciones
    de tu escritorio Linux.
  - Desde terminal:
        rpgmaker-launcher
  - Los juegos web (MZ/MV) usan el visor WebKit ligero,
    que consume menos memoria.
  - En Chrome OS, el acceso directo aparece en chrome://apps
    (si no sale, reinicia el contenedor Linux o cierra sesión).

  Remember / Recuerda: this launcher does NOT include games. Put only
  games you legally own and respect each author's license.
------------------------------------------------------------------
EOF