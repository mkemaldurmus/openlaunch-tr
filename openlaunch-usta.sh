#!/usr/bin/env bash
# OpenLaunch Usta — Linux masaüstü başlatıcı / desktop launcher.
#
# Repo kökünü bu betiğin kendi konumundan çözer, gerekirse release ikilisini
# derler, 127.0.0.1 üzerinde boş bir port bulur, yerel web arayüzünü başlatır
# ve /usta sayfasını bağımsız bir uygulama penceresinde açar.
#
# Kullanım / Usage:
#   ./openlaunch-usta.sh [--no-browser] [--port <n>] [--mode sim|real]
#                        [--allow-clear-dtc] [--allow-write]
#
# Ortam değişkenleri / Environment:
#   OPENLAUNCH_USTA_PORT=<n>             Portu sabitle (--port önceliklidir)
#   OPENLAUNCH_USTA_NO_BROWSER=1         Tarayıcı açma; URL'i yaz ve bekle
#   OPENLAUNCH_USTA_REBUILD=1            Release ikilisini zorla yeniden derle
#   OPENLAUNCH_USTA_PROFILE_DIR=<dir>    Chrome/Chromium --user-data-dir yolu
#   OPENLAUNCH_USTA_STARTUP_TIMEOUT=<s>  Hazır olma zaman aşımı (varsayılan 30)

set -u

usage() {
  cat <<'EOF'
OpenLaunch Usta — Linux başlatıcı / launcher

Kullanım / Usage:
  openlaunch-usta.sh [seçenekler / options]

Seçenekler / Options:
  --no-browser         Tarayıcı açmadan sunucuyu çalıştır (URL yazdırılır) / Run server without opening a browser
  --port <n>           127.0.0.1 için port (1-65535; varsayılan: boş port) / Loopback port
  --mode sim|real      CLI güvenlik modu (varsayılan: simülasyon, bayrak yok) / CLI safety mode
  --allow-clear-dtc    RealClearDtc'ye izin ver (CLI'ya aynen geçirilir; ön yedek zorunlu) / Pass through
  --allow-write        RealWrite'a izin ver (CLI'ya aynen geçirilir; yedek + KOEO ön kontrol) / Pass through
  -h, --help           Bu yardımı göster / Show this help

Ortam / Environment:
  OPENLAUNCH_USTA_PORT, OPENLAUNCH_USTA_NO_BROWSER=1,
  OPENLAUNCH_USTA_REBUILD=1, OPENLAUNCH_USTA_PROFILE_DIR,
  OPENLAUNCH_USTA_STARTUP_TIMEOUT
EOF
}

die() {
  printf 'Hata / Error: %s\n' "$*" >&2
  exit 1
}

validate_port() {
  local p="$1"
  case "$p" in
    ''|*[!0-9]*) return 1 ;;
  esac
  [ "${#p}" -le 5 ] || return 1
  p=$((10#$p))
  [ "$p" -ge 1 ] && [ "$p" -le 65535 ]
}

# --- Argümanları ayrıştır / Parse arguments ---------------------------------
NO_BROWSER="${OPENLAUNCH_USTA_NO_BROWSER:-0}"
PORT_ARG=""
MODE=""
ALLOW_CLEAR=0
ALLOW_WRITE=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --no-browser)
      NO_BROWSER=1
      shift
      ;;
    --port)
      [ "$#" -ge 2 ] || die "--port için değer gerekli / --port requires a value"
      PORT_ARG="$2"
      shift 2
      ;;
    --port=*)
      PORT_ARG="${1#*=}"
      shift
      ;;
    --mode)
      [ "$#" -ge 2 ] || die "--mode için değer gerekli / --mode requires a value"
      MODE="$2"
      shift 2
      ;;
    --mode=*)
      MODE="${1#*=}"
      shift
      ;;
    --allow-clear-dtc)
      ALLOW_CLEAR=1
      shift
      ;;
    --allow-write)
      ALLOW_WRITE=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    --)
      shift
      break
      ;;
    *)
      printf 'Bilinmeyen argüman / Unknown argument: %s\n\n' "$1" >&2
      usage >&2
      exit 2
      ;;
  esac
done
if [ "$#" -gt 0 ]; then
  printf 'Beklenmeyen argüman / Unexpected argument: %s\n\n' "$1" >&2
  usage >&2
  exit 2
fi

if [ -n "$MODE" ]; then
  case "$MODE" in
    sim|real) ;;
    *) die "--mode yalnızca 'sim' veya 'real' olabilir / --mode must be sim or real (got: $MODE)" ;;
  esac
fi

if [ "$MODE" = "sim" ] && { [ "$ALLOW_CLEAR" = "1" ] || [ "$ALLOW_WRITE" = "1" ]; }; then
  die "--mode sim ile --allow-clear-dtc / --allow-write birlikte kullanılamaz (CLI kuralı) / cannot combine --mode sim with --allow-clear-dtc or --allow-write"
fi

# Port: CLI --port > OPENLAUNCH_USTA_PORT > otomatik boş port
PORT=""
if [ -n "$PORT_ARG" ]; then
  PORT="$PORT_ARG"
elif [ -n "${OPENLAUNCH_USTA_PORT:-}" ]; then
  PORT="$OPENLAUNCH_USTA_PORT"
fi
if [ -n "$PORT" ]; then
  validate_port "$PORT" || die "Geçersiz port / Invalid port: '$PORT' (1-65535 bekleniyor / expected)"
  PORT=$((10#$PORT))
fi

# --- Repo kökünü betiğin kendi yolundan çöz / Resolve repo root --------------
SOURCE="${BASH_SOURCE[0]}"
while [ -L "$SOURCE" ]; do
  LINK_DIR="$(cd -P -- "$(dirname -- "$SOURCE")" >/dev/null 2>&1 && pwd)" || die "Betik konumu çözülemedi / Cannot resolve script directory"
  SOURCE="$(readlink -- "$SOURCE")" || die "Sembolik bağlantı okunamadı / Cannot read symlink: $SOURCE"
  case "$SOURCE" in
    /*) ;;
    *) SOURCE="$LINK_DIR/$SOURCE" ;;
  esac
done
ROOT="$(cd -P -- "$(dirname -- "$SOURCE")" >/dev/null 2>&1 && pwd)" || die "Proje kökü bulunamadı / Cannot locate repository root"
cd -- "$ROOT" || die "Proje köküne girilemedi / Cannot cd to repository root: $ROOT"
BIN="$ROOT/target/release/openlaunch-cli"

# --- Release ikilisi gerekirse derle / Build release binary if missing ------
if [ "${OPENLAUNCH_USTA_REBUILD:-0}" = "1" ] || [ ! -x "$BIN" ]; then
  if ! command -v cargo >/dev/null 2>&1; then
    die "cargo bulunamadı; Rust kurun ya da ikiliyi derleyin / cargo not found; install Rust or build target/release/openlaunch-cli first"
  fi
  printf 'OpenLaunch ikilisi derleniyor (release, offline, locked)... / Building release binary...\n' >&2
  if ! cargo build --release --offline --locked --bin openlaunch-cli; then
    die "cargo build başarısız / cargo build failed"
  fi
fi
if [ ! -x "$BIN" ]; then
  die "İkili bulunamadı veya çalıştırılabilir değil / Binary missing or not executable: $BIN"
fi

# --- Boş loopback portu bul / Find a free loopback port ----------------------
find_free_port_python() {
  command -v python3 >/dev/null 2>&1 || return 1
  python3 - <<'PY' 2>/dev/null
import socket

s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
try:
    s.bind(("127.0.0.1", 0))
    print(s.getsockname()[1])
finally:
    s.close()
PY
}

find_free_port_bash() {
  local p
  for ((p = 18080; p <= 18180; p++)); do
    if ! (exec 3<>"/dev/tcp/127.0.0.1/$p") >/dev/null 2>&1; then
      printf '%s\n' "$p"
      return 0
    fi
  done
  return 1
}

if [ -z "$PORT" ]; then
  PORT="$(find_free_port_python || true)"
  if ! validate_port "$PORT"; then
    PORT="$(find_free_port_bash || true)"
  fi
  if ! validate_port "$PORT"; then
    die "Boş loopback portu bulunamadı / Could not find a free loopback port on 127.0.0.1"
  fi
  PORT=$((10#$PORT))
fi

# --- Geçici log dosyası / Temporary log file --------------------------------
make_log_file() {
  local dir="/tmp"
  if [ -d /tmp/opencode ] && [ -w /tmp/opencode ]; then
    dir="/tmp/opencode"
  fi
  mktemp "$dir/openlaunch-usta.XXXXXX.log" 2>/dev/null
}

LOG_FILE="$(make_log_file || true)"
if [ -z "$LOG_FILE" ]; then
  LOG_FILE="$(mktemp /tmp/openlaunch-usta.XXXXXX.log 2>/dev/null || true)"
fi
[ -n "$LOG_FILE" ] || die "Geçici log dosyası oluşturulamadı / Could not create temporary log file"

# --- Temizlik / Cleanup traps ------------------------------------------------
SERVER_PID=""

cleanup() {
  local rc=$?
  trap - EXIT INT TERM HUP
  if [ -n "${SERVER_PID:-}" ] && kill -0 "$SERVER_PID" 2>/dev/null; then
    kill "$SERVER_PID" 2>/dev/null || true
    local i=0
    while [ "$i" -lt 30 ] && kill -0 "$SERVER_PID" 2>/dev/null; do
      sleep 0.1
      i=$((i + 1))
    done
    if kill -0 "$SERVER_PID" 2>/dev/null; then
      kill -9 "$SERVER_PID" 2>/dev/null || true
    fi
  fi
  if [ -n "${SERVER_PID:-}" ]; then
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  if [ -n "${LOG_FILE:-}" ] && [ -f "$LOG_FILE" ]; then
    rm -f -- "$LOG_FILE" 2>/dev/null || true
  fi
  exit "$rc"
}

trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

# --- CLI bayrakları / CLI flags ----------------------------------------------
CLI_FLAGS=()
if [ -n "$MODE" ]; then
  CLI_FLAGS+=("--mode" "$MODE")
fi
if [ "$ALLOW_CLEAR" = "1" ]; then
  CLI_FLAGS+=("--allow-clear-dtc")
fi
if [ "$ALLOW_WRITE" = "1" ]; then
  CLI_FLAGS+=("--allow-write")
fi

# --- Sunucuyu arka planda başlat / Start server in background ----------------
"$BIN" ${CLI_FLAGS[@]+"${CLI_FLAGS[@]}"} web "127.0.0.1:$PORT" >"$LOG_FILE" 2>&1 &
SERVER_PID=$!

# --- Port hazır olana kadar bekle / Wait for port readiness ------------------
port_ready() {
  if command -v python3 >/dev/null 2>&1; then
    python3 - "$PORT" <<'PY' >/dev/null 2>&1
import socket
import sys

s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
s.settimeout(0.5)
try:
    s.connect(("127.0.0.1", int(sys.argv[1])))
except OSError:
    sys.exit(1)
finally:
    s.close()
sys.exit(0)
PY
    return $?
  fi
  (exec 3<>"/dev/tcp/127.0.0.1/$PORT") >/dev/null 2>&1
}

STARTUP_TIMEOUT="${OPENLAUNCH_USTA_STARTUP_TIMEOUT:-30}"
case "$STARTUP_TIMEOUT" in
  ''|*[!0-9]*) STARTUP_TIMEOUT=30 ;;
esac
STARTUP_TIMEOUT=$((10#$STARTUP_TIMEOUT))
[ "$STARTUP_TIMEOUT" -ge 1 ] || STARTUP_TIMEOUT=30

printf 'OpenLaunch Usta sunucusu başlatılıyor / starting local server: http://127.0.0.1:%s/usta\n' "$PORT" >&2

READY=0
SECONDS=0
while [ "$SECONDS" -lt "$STARTUP_TIMEOUT" ]; do
  if ! kill -0 "$SERVER_PID" 2>/dev/null; then
    rc=0
    wait "$SERVER_PID" 2>/dev/null || rc=$?
    SERVER_PID=""
    printf '\nSunucu erken kapandı / Server exited early (kod/code %s). Log:\n' "$rc" >&2
    [ -f "$LOG_FILE" ] && cat -- "$LOG_FILE" >&2
    printf 'Log dosyası / Log file: %s\n' "$LOG_FILE" >&2
    LOG_FILE=""
    exit 1
  fi
  if port_ready; then
    READY=1
    break
  fi
  sleep 0.2
done

if [ "$READY" != "1" ]; then
  printf '\nSunucu %s saniyede hazır olmadı / Server did not become ready within %ss. Log:\n' "$STARTUP_TIMEOUT" "$STARTUP_TIMEOUT" >&2
  [ -f "$LOG_FILE" ] && cat -- "$LOG_FILE" >&2
  printf 'Log dosyası / Log file: %s\n' "$LOG_FILE" >&2
  LOG_FILE=""
  exit 1
fi

# --- Bilgilendirme / Status message ------------------------------------------
URL="http://127.0.0.1:$PORT/usta"

MODE_LABEL="Simulation (varsayılan / default; simülasyon)"
if [ "$ALLOW_WRITE" = "1" ]; then
  MODE_LABEL="RealWrite (--allow-write; yedek + KOEO ön kontrol / backup + preflight)"
elif [ "$ALLOW_CLEAR" = "1" ]; then
  MODE_LABEL="RealClearDtc (--allow-clear-dtc; zorunlu JSON yedek / mandatory backup)"
elif [ "$MODE" = "real" ]; then
  MODE_LABEL="RealReadOnly (--mode real; salt-okunur / read-only)"
elif [ "$MODE" = "sim" ]; then
  MODE_LABEL="Simulation (--mode sim; simülasyon)"
fi

printf '\n'
printf 'OpenLaunch Usta hazır / ready\n'
printf '  URL       : %s\n' "$URL"
printf '  Mod / Mode: %s\n' "$MODE_LABEL"
printf '  Log       : %s\n' "$LOG_FILE"
printf '\n'

wait_for_server() {
  local rc=0
  wait "$SERVER_PID" || rc=$?
  SERVER_PID=""
  if [ "$rc" -ne 0 ]; then
    printf '\nSunucu kapandı / Server exited (kod/code %s). Log:\n' "$rc" >&2
    [ -f "$LOG_FILE" ] && cat -- "$LOG_FILE" >&2
    printf 'Log dosyası / Log file: %s\n' "$LOG_FILE" >&2
    LOG_FILE=""
    exit 1
  fi
  exit 0
}

if [ "$NO_BROWSER" = "1" ]; then
  printf 'Tarayıcı açılmadı (--no-browser). Durdurmak için Ctrl+C / Press Ctrl+C to stop.\n' >&2
  wait_for_server
fi

# --- Tarayıcı / uygulama penceresini aç / Open browser app window -----------
if command -v google-chrome-stable >/dev/null 2>&1; then
  BROWSER="google-chrome-stable"
elif command -v chromium >/dev/null 2>&1; then
  BROWSER="chromium"
elif command -v chromium-browser >/dev/null 2>&1; then
  BROWSER="chromium-browser"
elif command -v google-chrome >/dev/null 2>&1; then
  BROWSER="google-chrome"
elif command -v firefox >/dev/null 2>&1; then
  BROWSER="firefox"
elif command -v xdg-open >/dev/null 2>&1; then
  BROWSER="xdg-open"
else
  BROWSER=""
fi

DEFAULT_PROFILE_DIR="${HOME:-/tmp}/.local/share/openlaunch-usta/chrome-profile"
PROFILE_DIR="${OPENLAUNCH_USTA_PROFILE_DIR:-$DEFAULT_PROFILE_DIR}"

BROWSER_RC=0
case "$BROWSER" in
  google-chrome-stable|chromium|chromium-browser|google-chrome)
    mkdir -p -- "$PROFILE_DIR" 2>/dev/null || true
    printf 'Tarayıcı uygulama penceresi açılıyor / Opening app window (%s)...\n' "$BROWSER" >&2
    "$BROWSER" \
      --user-data-dir="$PROFILE_DIR" \
      --app="$URL" \
      --no-first-run \
      --no-default-browser-check \
      >/dev/null 2>&1 || BROWSER_RC=$?
    ;;
  firefox)
    printf 'Firefox penceresi açılıyor / Opening Firefox window...\n' >&2
    firefox --new-window "$URL" >/dev/null 2>&1 || BROWSER_RC=$?
    ;;
  xdg-open)
    printf 'Varsayılan tarayıcı açılıyor / Opening default browser (xdg-open)...\n' >&2
    xdg-open "$URL" >/dev/null 2>&1 || BROWSER_RC=$?
    ;;
  *)
    printf 'Tarayıcı bulunamadı / No supported browser found (Chrome, Chromium, Firefox, xdg-open).\n' >&2
    printf 'URL adresini elle açın / Open this URL manually: %s\n' "$URL" >&2
    printf 'Durdurmak için Ctrl+C / Press Ctrl+C to stop.\n' >&2
    wait_for_server
    ;;
esac

if [ "$BROWSER_RC" -ne 0 ]; then
  printf 'Tarayıcı hata ile kapandı / Browser exited with code %s (URL: %s)\n' "$BROWSER_RC" "$URL" >&2
  exit "$BROWSER_RC"
fi
exit 0
