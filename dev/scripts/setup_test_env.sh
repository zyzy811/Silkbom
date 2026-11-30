#!/usr/bin/env bash
# Local, offline-friendly bootstrap for verification dependencies.
# It only creates gitignored environments; no source file is modified.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$(pwd)"
BASE_PY="${PYTHON:-python3}"
DATA_VENV="$ROOT/toolchain/ibomenv"

venv_python() {
  local p
  for p in "$1/Scripts/python.exe" "$1/bin/python"; do
    [[ -x "$p" ]] && { printf '%s\n' "$p"; return 0; }
  done
  return 1
}

if ! DATA_PY="$(venv_python "$DATA_VENV")"; then
  echo "[setup] creating data venv: ${DATA_VENV#"$ROOT"/}"
  "$BASE_PY" -m venv "$DATA_VENV"
  DATA_PY="$(venv_python "$DATA_VENV")"
fi

echo "[setup] installing PY_DATA requirements"
"$DATA_PY" -m pip install --disable-pip-version-check -r "$ROOT/requirements-test.txt"

echo "[setup] installing JS test dependencies"
npm --prefix "$ROOT" ci --ignore-scripts --no-audit --no-fund

if "$BASE_PY" -c 'import playwright' >/dev/null 2>&1; then
  echo "[setup] UI READY: PY_UI=$BASE_PY"
else
  echo "[setup] UI MISSING: install with '$BASE_PY -m pip install -r requirements-ui.txt'" >&2
  echo "[setup] then re-run: PY_UI=<ui-python> bash build.sh --env" >&2
fi

echo "[setup] done; verify with: PY_DATA=$DATA_PY bash build.sh --env"
