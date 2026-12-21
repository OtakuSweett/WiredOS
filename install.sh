#!/usr/bin/env bash
set -euo pipefail

# End-to-end portable, idempotent installer for WiredOS (fork of Ambxst) on Arch/CachyOS.
# Never modifies personal dotfiles or restarts active display-manager sessions.

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/wiredos"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/wiredos"
SYSTEMD_USER_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
OCR_DIR="${DATA_DIR}/ocr"

DRY_RUN=0
ASSUME_YES=0
SKIP_DEPS=0
SKIP_BUILD=0
SKIP_SERVICES=0
WITH_OPTIONAL=0
ENABLE_DM=0
WITH_OCR_MODELS="none"
COMPOSITOR_MODE=""
SKIP_COMPOSITOR_CONFIG=0
UNINSTALL=0
PURGE_DATA=0

REQUIRED_PKGS=(
  rust
  gtk4
  gtk4-layer-shell
  cairo
  wayland
  libpipewire
  dbus
  xdg-utils
  pkgconf
)

OPTIONAL_PKGS=(
  noto-fonts-cjk
  keepassxc
  flatpak
)

# Verified SHA256 checksums for the validated PP-OCRv3/v4 ONNX models.
declare -A OCR_SHA256=(
  ["det_v3.onnx"]="ee40e80071ba3a320d4efda75f3e22047a7d049e9bf7bcaaf9daea23fc21b935"
  ["latin_rec.onnx"]="614ffc2d6d3902d360fad7f1b0dd455ee45e877069d14c4e51a99dc4ef144409"
  ["latin_config.json"]="a92969e2bc218a167c4456f68da586c77756c7441c5742399c6a1538e3ff40eb"
  ["latin_dict.txt"]="3c0a8a79b612653c25f765271714f71281e4e955962c153e272b7b8c1d2b13ff"
  ["japan_rec.onnx"]="bb0f23444c059d27a615c1a426414240bbd02d3658900d0455e007dc47d3e4a4"
  ["japan_dict.txt"]="2a0842e81ef31d6a99d811a36fc12c33e37aa9406667ef1bd9b468f9108a66bf"
)

BINARIES=(
  wiredos-shell
  wiredos-daemon
  wiredos-boot
  wiredos-install
  wiredos-greeter
  wiredos-helper
  wiredos-wallpaper
  wiredos-dm
)

usage() {
  cat <<EOF
Usage: ./install.sh [OPTIONS]

Options:
  --dry-run                Print actions without modifying the system
  --yes                    Skip interactive confirmation prompts
  --skip-deps              Skip pacman dependency installation
  --with-optional          Also install optional pacman packages (noto-fonts-cjk, keepassxc, flatpak)
  --skip-build             Skip cargo build --release --workspace
  --skip-services          Skip systemd user unit generation and enablement
  --enable-dm              Print opt-in instructions for wiredos-dm.service (never auto-started)
  --with-ocr-models=MODE   Verify/fetch OCR models: none | latin | jp | all (default: none)
  --compositor=MODE        Install drop-in config: ask | auto | hyprland | sway | niri | all | none
  --skip-compositor-config Alias for --compositor=none
  --prefix=DIR             Install binaries into DIR (default: \$XDG_BIN_HOME or ~/.local/bin)
  --uninstall              Disable/remove systemd user units and installed binaries
  --purge-data             With --uninstall, also remove OCR models and data dir
  -h, --help               Show this help

Environment:
  WIREDOS_OCR_BASE_URL     Base URL hosting verified OCR model files (optional)
EOF
}

run_cmd() {
  if [[ "$DRY_RUN" -eq 1 ]]; then
    printf '[dry-run] %q' "$1"
    shift
    for arg in "$@"; do printf ' %q' "$arg"; done
    printf '\n'
  else
    "$@"
  fi
}

backup_if_exists() {
  local target="$1"
  if [[ -e "$target" ]]; then
    local ts
    ts="$(date +%Y%m%d-%H%M%S)"
    run_cmd cp -a "$target" "${target}.bak.${ts}"
  fi
}

install_deps() {
  echo "==> Checking Arch/CachyOS packages"
  if ! command -v pacman >/dev/null 2>&1; then
    echo "    [warn] pacman not found; skipping automatic package installation."
    return 0
  fi

  local pkgs=()
  for pkg in "${REQUIRED_PKGS[@]}"; do
    if [[ "$pkg" == "rust" ]] && ( (command -v cargo >/dev/null 2>&1 && command -v rustc >/dev/null 2>&1) || pacman -Q rustup >/dev/null 2>&1 ); then
      echo "    [info] Rust toolchain already present (skipping pacman package 'rust')."
      continue
    fi
    pkgs+=("$pkg")
  done
  if [[ "$WITH_OPTIONAL" -eq 1 ]]; then
    pkgs+=("${OPTIONAL_PKGS[@]}")
  else
    echo "    [info] Optional packages (pass --with-optional): ${OPTIONAL_PKGS[*]}"
  fi

  local pacman_flags=(-S --needed)
  if [[ "$ASSUME_YES" -eq 1 ]]; then
    pacman_flags+=(--noconfirm)
  fi

  run_cmd sudo pacman "${pacman_flags[@]}" "${pkgs[@]}"
}

check_toolchain() {
  echo "==> Checking Rust toolchain"
  for tool in cargo rustc; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      echo "Error: missing required tool '$tool'" >&2
      exit 1
    fi
  done
  echo "    $(rustc --version)"
}

install_binaries() {
  if [[ "$SKIP_BUILD" -eq 0 ]]; then
    echo "==> Building release workspace"
    run_cmd cargo build --workspace --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
  else
    echo "==> Skipping build (--skip-build)"
  fi

  echo "==> Installing binaries to $PREFIX"
  run_cmd mkdir -p "$PREFIX"
  for bin in "${BINARIES[@]}"; do
    local src="${SCRIPT_DIR}/target/release/${bin}"
    local dst="${PREFIX}/${bin}"
    if [[ "$DRY_RUN" -eq 1 ]]; then
      run_cmd install -m 0755 "$src" "$dst"
    elif [[ -f "$src" ]]; then
      backup_if_exists "$dst"
      run_cmd install -m 0755 "$src" "$dst"
    else
      echo "    [skip] $bin (not built)"
    fi
  done

  if [[ ":$PATH:" != *":$PREFIX:"* ]]; then
    echo "    [note] Add $PREFIX to your PATH if not already present."
  fi
}

render_daemon_unit() {
  cat <<EOF
[Unit]
Description=WiredOS Background Daemon
After=graphical-session.target
PartOf=graphical-session.target

[Service]
Type=simple
Environment=GSK_RENDERER=cairo
ExecStart=${PREFIX}/wiredos-daemon
Restart=on-failure
RestartSec=2

[Install]
WantedBy=graphical-session.target
EOF
}

install_services() {
  echo "==> Installing generic systemd user unit"
  local unit_path="${SYSTEMD_USER_DIR}/wiredos-daemon.service"
  run_cmd mkdir -p "$SYSTEMD_USER_DIR"
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] write $unit_path:"
    render_daemon_unit | sed 's/^/    /'
  else
    backup_if_exists "$unit_path"
    render_daemon_unit > "$unit_path"
    systemctl --user daemon-reload
    systemctl --user enable wiredos-daemon.service
  fi
}

verify_or_fetch_ocr_models() {
  local mode="$1"
  [[ "$mode" == "none" ]] && return 0
  local files=()
  case "$mode" in
    latin) files=(det_v3.onnx latin_rec.onnx latin_config.json latin_dict.txt) ;;
    jp)    files=(det_v3.onnx japan_rec.onnx japan_dict.txt) ;;
    all)   files=(det_v3.onnx latin_rec.onnx latin_config.json latin_dict.txt japan_rec.onnx japan_dict.txt) ;;
    *)
      echo "Error: invalid --with-ocr-models mode '$mode' (expected none|latin|jp|all)" >&2
      exit 1
      ;;
  esac

  echo "==> Checking OCR models in $OCR_DIR (mode: $mode)"
  run_cmd mkdir -p "$OCR_DIR"

  for f in "${files[@]}"; do
    local dest="${OCR_DIR}/${f}"
    local expected="${OCR_SHA256[$f]}"
    if [[ -f "$dest" ]]; then
      local actual
      actual="$(sha256sum "$dest" | awk '{print $1}')"
      if [[ "$actual" == "$expected" ]]; then
        echo "    [ok] $f (SHA256 verified)"
        continue
      else
        echo "    [warn] $f checksum mismatch (expected $expected, got $actual)"
      fi
    fi

    if [[ -n "${WIREDOS_OCR_BASE_URL:-}" ]]; then
      local url="${WIREDOS_OCR_BASE_URL%/}/${f}"
      echo "    [fetch] $url -> $dest"
      if [[ "$DRY_RUN" -eq 0 ]]; then
        local tmp
        tmp="$(mktemp "${OCR_DIR}/.${f}.XXXXXX")"
        curl -fL --retry 3 -o "$tmp" "$url"
        local dl_sum
        dl_sum="$(sha256sum "$tmp" | awk '{print $1}')"
        if [[ "$dl_sum" != "$expected" ]]; then
          rm -f "$tmp"
          echo "Error: SHA256 mismatch for downloaded $f" >&2
          exit 1
        fi
        mv -f "$tmp" "$dest"
      fi
    else
      echo "    [missing] $f (expected SHA256: $expected)"
      echo "              Set WIREDOS_OCR_BASE_URL or place the verified file in $OCR_DIR"
    fi
  done
}

remove_marked_block() {
  local file="$1" start_marker="$2" end_marker="$3"
  [[ -f "$file" ]] || return 0
  if ! grep -Fq "$start_marker" "$file"; then
    return 0
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] remove WiredOS block from $file"
    return 0
  fi
  local tmp
  tmp="$(mktemp "${file}.tmp.XXXXXX")"
  awk -v s="$start_marker" -v e="$end_marker" '
    $0 == s { skip = 1; next }
    $0 == e { skip = 0; next }
    !skip { print }
  ' "$file" > "$tmp"
  mv -f "$tmp" "$file"
}

append_marked_block() {
  local file="$1" start_marker="$2" end_marker="$3" body="$4"
  if [[ -f "$file" ]] && grep -Fq "$start_marker" "$file"; then
    echo "    [ok] WiredOS block already present in $file"
    return 0
  fi
  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "[dry-run] ensure WiredOS block in $file:"
    printf '    %s\n    %s\n    %s\n' "$start_marker" "$body" "$end_marker"
    return 0
  fi
  mkdir -p "$(dirname "$file")"
  if [[ -f "$file" ]]; then
    backup_if_exists "$file"
    printf '\n%s\n%s\n%s\n' "$start_marker" "$body" "$end_marker" >> "$file"
  else
    printf '%s\n%s\n%s\n' "$start_marker" "$body" "$end_marker" > "$file"
  fi
  echo "    [ok] Updated $file"
}

detect_compositor() {
  if [[ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" ]]; then echo "hyprland"; return; fi
  if [[ -n "${SWAYSOCK:-}" ]]; then echo "sway"; return; fi
  if [[ -n "${NIRI_SOCKET:-}" ]]; then echo "niri"; return; fi
  case "${XDG_CURRENT_DESKTOP:-}" in
    *Hyprland*|*hyprland*) echo "hyprland" ;;
    *sway*|*Sway*) echo "sway" ;;
    *niri*|*Niri*) echo "niri" ;;
    *) echo "none" ;;
  esac
}

resolve_compositors() {
  local mode="$COMPOSITOR_MODE"
  if [[ "$SKIP_COMPOSITOR_CONFIG" -eq 1 ]]; then
    echo "none"
    return
  fi
  if [[ -z "$mode" ]]; then
    if [[ "$ASSUME_YES" -eq 0 && "$DRY_RUN" -eq 0 && -t 0 ]]; then
      mode="ask"
    else
      mode="auto"
    fi
  fi
  case "$mode" in
    ask)
      echo "Select compositor config to install as a non-destructive drop-in:" >&2
      echo "  1) Hyprland (full support, recommended)" >&2
      echo "  2) Sway / SwayFX (partial: keybinds & floating rules)" >&2
      echo "  3) Niri (partial: keybinds & floating rule)" >&2
      echo "  4) All of the above" >&2
      echo "  5) None (skip compositor config)" >&2
      local choice=""
      read -r -p "Choice [1-5]: " choice
      case "$choice" in
        1) echo "hyprland" ;;
        2) echo "sway" ;;
        3) echo "niri" ;;
        4) echo "all" ;;
        *) echo "none" ;;
      esac
      ;;
    auto)
      local detected
      detected="$(detect_compositor)"
      if [[ "$detected" == "none" ]]; then
        echo "    [info] No compositor detected; skipping compositor config." >&2
      fi
      echo "$detected"
      ;;
    hyprland|sway|niri|all|none) echo "$mode" ;;
    *)
      echo "Error: invalid --compositor mode '$mode'" >&2
      exit 1
      ;;
  esac
}

install_hyprland_ext() {
  local cfg_root="${XDG_CONFIG_HOME:-$HOME/.config}"
  local dropin="${cfg_root}/hypr/wiredos.conf"
  local main_cfg="${cfg_root}/hypr/hyprland.conf"
  local src="${SCRIPT_DIR}/examples/hyprland-wiredos.conf"
  echo "==> Installing Hyprland drop-in: $dropin"
  run_cmd mkdir -p "${cfg_root}/hypr"
  if [[ -f "$dropin" && "$DRY_RUN" -eq 0 ]] && ! cmp -s "$src" "$dropin"; then
    backup_if_exists "$dropin"
  fi
  run_cmd cp -f "$src" "$dropin"
  append_marked_block "$main_cfg" "# >>> wiredos" "# <<< wiredos" "source = ${dropin}"
}

install_sway_ext() {
  local cfg_root="${XDG_CONFIG_HOME:-$HOME/.config}"
  local dropin="${cfg_root}/sway/config.d/wiredos.conf"
  local main_cfg="${cfg_root}/sway/config"
  local src="${SCRIPT_DIR}/examples/sway-wiredos.conf"
  echo "==> Installing Sway drop-in: $dropin"
  run_cmd mkdir -p "${cfg_root}/sway/config.d"
  if [[ -f "$dropin" && "$DRY_RUN" -eq 0 ]] && ! cmp -s "$src" "$dropin"; then
    backup_if_exists "$dropin"
  fi
  run_cmd cp -f "$src" "$dropin"
  if [[ -f "$main_cfg" ]] && grep -Eq '^[[:space:]]*include[[:space:]].*config\.d/' "$main_cfg"; then
    echo "    [ok] $main_cfg already includes config.d/*"
  else
    append_marked_block "$main_cfg" "# >>> wiredos" "# <<< wiredos" "include ${dropin}"
  fi
}

install_niri_ext() {
  local cfg_root="${XDG_CONFIG_HOME:-$HOME/.config}"
  local dropin="${cfg_root}/niri/wiredos.kdl"
  local main_cfg="${cfg_root}/niri/config.kdl"
  local src="${SCRIPT_DIR}/examples/niri-wiredos.kdl"
  echo "==> Installing Niri drop-in: $dropin"
  run_cmd mkdir -p "${cfg_root}/niri"
  if [[ -f "$dropin" && "$DRY_RUN" -eq 0 ]] && ! cmp -s "$src" "$dropin"; then
    backup_if_exists "$dropin"
  fi
  run_cmd cp -f "$src" "$dropin"
  append_marked_block "$main_cfg" "// >>> wiredos" "// <<< wiredos" "include \"wiredos.kdl\""
}

install_compositor_configs() {
  local selection
  selection="$(resolve_compositors)"
  case "$selection" in
    hyprland) install_hyprland_ext ;;
    sway)     install_sway_ext ;;
    niri)     install_niri_ext ;;
    all)      install_hyprland_ext; install_sway_ext; install_niri_ext ;;
    none)     echo "==> Skipping compositor config (--compositor=none)" ;;
  esac
}

uninstall_all() {
  local cfg_root="${XDG_CONFIG_HOME:-$HOME/.config}"
  echo "==> Removing WiredOS compositor drop-ins"
  remove_marked_block "${cfg_root}/hypr/hyprland.conf" "# >>> wiredos" "# <<< wiredos"
  run_cmd rm -f "${cfg_root}/hypr/wiredos.conf"
  remove_marked_block "${cfg_root}/sway/config" "# >>> wiredos" "# <<< wiredos"
  run_cmd rm -f "${cfg_root}/sway/config.d/wiredos.conf"
  remove_marked_block "${cfg_root}/niri/config.kdl" "// >>> wiredos" "// <<< wiredos"
  run_cmd rm -f "${cfg_root}/niri/wiredos.kdl"

  echo "==> Removing WiredOS systemd user unit"
  local unit_path="${SYSTEMD_USER_DIR}/wiredos-daemon.service"
  if [[ "$DRY_RUN" -eq 0 ]]; then
    systemctl --user disable --now wiredos-daemon.service >/dev/null 2>&1 || true
    rm -f "$unit_path"
    systemctl --user daemon-reload >/dev/null 2>&1 || true
  else
    run_cmd systemctl --user disable --now wiredos-daemon.service
    run_cmd rm -f "$unit_path"
    run_cmd systemctl --user daemon-reload
  fi

  echo "==> Removing WiredOS binaries from $PREFIX"
  for bin in "${BINARIES[@]}"; do
    local dst="${PREFIX}/${bin}"
    if [[ -e "$dst" || "$DRY_RUN" -eq 1 ]]; then
      run_cmd rm -f "$dst"
    fi
  done

  if [[ "$PURGE_DATA" -eq 1 ]]; then
    echo "==> Purging data directory $DATA_DIR"
    run_cmd rm -rf "$DATA_DIR"
  else
    echo "==> Data preserved ($DATA_DIR). Pass --purge-data to remove OCR models."
  fi
}

for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    --yes) ASSUME_YES=1 ;;
    --skip-deps) SKIP_DEPS=1 ;;
    --with-optional) WITH_OPTIONAL=1 ;;
    --skip-build) SKIP_BUILD=1 ;;
    --skip-services) SKIP_SERVICES=1 ;;
    --enable-dm) ENABLE_DM=1 ;;
    --with-ocr-models=*) WITH_OCR_MODELS="${arg#*=}" ;;
    --compositor=*) COMPOSITOR_MODE="${arg#*=}" ;;
    --skip-compositor-config) SKIP_COMPOSITOR_CONFIG=1 ;;
    --prefix=*) PREFIX="${arg#*=}" ;;
    --uninstall) UNINSTALL=1 ;;
    --purge-data) PURGE_DATA=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown option: $arg" >&2; usage; exit 1 ;;
  esac
done

if [[ "$UNINSTALL" -eq 1 ]]; then
  uninstall_all
  exit 0
fi

if [[ "$SKIP_DEPS" -eq 0 ]]; then
  install_deps
fi

check_toolchain

if [[ "$ASSUME_YES" -eq 0 && "$DRY_RUN" -eq 0 && -t 0 ]]; then
  read -r -p "Install WiredOS release binaries and systemd user unit to $PREFIX? [y/N] " reply
  [[ "$reply" =~ ^[Yy]$ ]] || { echo "Aborted."; exit 0; }
fi

install_binaries

if [[ "$SKIP_SERVICES" -eq 0 ]]; then
  install_services
fi

verify_or_fetch_ocr_models "$WITH_OCR_MODELS"

install_compositor_configs

if [[ "$ENABLE_DM" -eq 1 ]]; then
  echo "==> wiredos-dm opt-in (not enabled or restarted automatically):"
  echo "    sudo systemctl enable wiredos-dm.service"
fi

echo "==> Done. Sample Hyprland integration: examples/hyprland-wiredos.conf"
