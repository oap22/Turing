#!/usr/bin/env bash
# Idempotent installer for Run Viewer (world-models-job-viewer) on Cthulhu (aarch64 WSL2).
# Installs Rust (rustup in ~/.cargo) and Node 22 LTS (in ~/.local/opt/node-v22),
# builds the frontend and Rust binary, installs ~/.local/bin/runviewer, writes default
# config if missing, and sets up ~/.config/systemd/user/runviewer.service.
#
# Usage:
#   ./scripts/install.sh                 # full install + enable/start systemd user service
#   ./scripts/install.sh --toolchains    # install Rust and Node only
#   ./scripts/install.sh --no-service    # build & install binary/config/unit, do not enable/start service
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd -P)"
LOCAL_BIN="$HOME/.local/bin"
LOCAL_OPT="$HOME/.local/opt"
CONFIG_DIR="$HOME/.config/runviewer"
STATE_DIR="$HOME/.local/state/runviewer"
CACHE_DIR="$HOME/.cache/runviewer/mp4"
UNIT_DIR="$HOME/.config/systemd/user"

TOOLCHAINS_ONLY=0
NO_SERVICE=0
for arg in "$@"; do
  case "$arg" in
    --toolchains) TOOLCHAINS_ONLY=1 ;;
    --no-service) NO_SERVICE=1 ;;
    -h|--help)
      sed -n '2,10p' "$0"
      exit 0
      ;;
    *) echo "Unknown flag: $arg" >&2; exit 2 ;;
  esac
done

mkdir -p "$LOCAL_BIN" "$LOCAL_OPT"

echo "==> Checking C compiler and architecture"
command -v cc >/dev/null || { echo "error: cc not found (required by Rust linker)" >&2; exit 1; }
cc --version | head -n 1
ARCH="$(uname -m)"
case "$ARCH" in
  aarch64|arm64) NODE_ARCH="arm64" ;;
  x86_64)        NODE_ARCH="x64" ;;
  *) echo "error: unsupported architecture: $ARCH" >&2; exit 1 ;;
esac

echo "==> Checking Rust toolchain (~/.cargo)"
export PATH="$HOME/.cargo/bin:$LOCAL_BIN:$PATH"
if ! command -v rustc >/dev/null || ! command -v cargo >/dev/null; then
  echo "Installing rustup (stable, minimal profile) into ~/.cargo..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --default-toolchain stable --profile minimal --no-modify-path
  export PATH="$HOME/.cargo/bin:$PATH"
fi
rustc --version
cargo --version

echo "==> Checking Node 22 LTS (~/.local/opt)"
need_node=1
if command -v node >/dev/null && command -v npm >/dev/null; then
  node_major="$(node -v | sed 's/^v\([0-9]*\).*/\1/')"
  if [ "$node_major" -ge 22 ]; then
    need_node=0
  fi
fi

if [ "$need_node" -eq 1 ]; then
  echo "Installing Node 22 LTS (linux-${NODE_ARCH}) into $LOCAL_OPT..."
  shasums="$(curl -fsSL https://nodejs.org/dist/latest-v22.x/SHASUMS256.txt)"
  tarball="$(printf '%s\n' "$shasums" | awk -v a="$NODE_ARCH" '$2 ~ "^node-v22\\.[0-9]+\\.[0-9]+-linux-" a "\\.tar\\.xz$" {print $2; exit}')"
  expected_sha="$(printf '%s\n' "$shasums" | awk -v f="$tarball" '$2 == f {print $1; exit}')"
  [ -n "$tarball" ] && [ -n "$expected_sha" ] || { echo "error: failed to resolve Node 22 LTS tarball" >&2; exit 1; }
  node_dir="${tarball%.tar.xz}"
  tmp_tar="$(mktemp /tmp/node22.XXXXXX.tar.xz)"
  trap 'rm -f "$tmp_tar"' EXIT
  curl -fsSL "https://nodejs.org/dist/latest-v22.x/$tarball" -o "$tmp_tar"
  actual_sha="$(sha256sum "$tmp_tar" | awk '{print $1}')"
  if [ "$actual_sha" != "$expected_sha" ]; then
    echo "error: SHA256 mismatch for $tarball" >&2
    exit 1
  fi
  rm -rf "${LOCAL_OPT:?}/${node_dir}"
  tar -xJf "$tmp_tar" -C "$LOCAL_OPT"
  ln -sfn "$LOCAL_OPT/$node_dir" "$LOCAL_OPT/node"
  ln -sfn "$LOCAL_OPT/node/bin/node" "$LOCAL_BIN/node"
  ln -sfn "$LOCAL_OPT/node/bin/npm" "$LOCAL_BIN/npm"
  ln -sfn "$LOCAL_OPT/node/bin/npx" "$LOCAL_BIN/npx"
  rm -f "$tmp_tar"
  trap - EXIT
fi
node --version
npm --version

if [ "$TOOLCHAINS_ONLY" -eq 1 ]; then
  echo "==> Toolchains ready."
  exit 0
fi

echo "==> Building frontend (web/)"
cd "$REPO_DIR/web"
if [ -f package-lock.json ]; then
  nice -n 19 npm ci --no-audit --no-fund
else
  nice -n 19 npm install --no-audit --no-fund
fi
nice -n 19 npm run build

echo "==> Building Rust release binary (nice -n 19, -j 6)"
cd "$REPO_DIR"
nice -n 19 cargo build --release -j 6 --bin runviewer

echo "==> Installing binary to $LOCAL_BIN/runviewer"
install -m 0755 "$REPO_DIR/target/release/runviewer" "$LOCAL_BIN/runviewer.new"
mv -f "$LOCAL_BIN/runviewer.new" "$LOCAL_BIN/runviewer"

echo "==> Ensuring config, state, and cache directories"
mkdir -p "$CONFIG_DIR" "$STATE_DIR" "$CACHE_DIR" "$UNIT_DIR"
if [ ! -f "$CONFIG_DIR/config.toml" ]; then
  cat > "$CONFIG_DIR/config.toml" <<'EOF'
[server]
port = 7878
bind_tailnet = true

[display]
timezone = "America/Chicago"

[[source]]
adapter = "world_models"
root = "/home/owen/code/research/world-models"
EOF
  echo "Created default config at $CONFIG_DIR/config.toml"
fi

echo "==> Writing systemd user unit ($UNIT_DIR/runviewer.service)"
cat > "$UNIT_DIR/runviewer.service" <<'EOF'
[Unit]
Description=Run Viewer (training monitor)
[Service]
ExecStart=%h/.local/bin/runviewer
Restart=on-failure
RestartSec=5s
Nice=10
IOSchedulingClass=idle
CPUWeight=20
MemoryMax=512M
OOMScoreAdjust=500
[Install]
WantedBy=default.target
EOF

if [ "$NO_SERVICE" -eq 0 ]; then
  echo "==> Enabling and starting runviewer.service"
  systemctl --user daemon-reload
  systemctl --user enable --now runviewer.service
  systemctl --user status --no-pager runviewer.service || true
else
  echo "==> Skipping systemd enable/start (--no-service)."
fi

echo "==> Done."
