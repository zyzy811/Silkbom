#!/usr/bin/env bash
# Silkbom build / verify driver.
#
# Compilation and verification are SEPARATE entry points so a stuck run can be
# attributed immediately. Modes (first positional token):
#   --compile      compile release CLI + sync exe to dist/
#   --build        default: --compile + parse/project/preview export
#   --quick        Rust fmt + clippy + test only
#   --verify       all available gates (incl. GUI tests), NO release recompile
#   --build-gui    compile release GUI + sync exe to dist/
#   --test-gui     build CLI, run GUI tests (incl. CLI parity) + fmt (standalone)
#   --sync-bin     sync an already-built release exe into dist/
#   --audit-git    repository exclusion audit
#   --env          print environment capability table and exit
#
# Verify gates are grouped by external dependency: rust, cli, samples, data
# (Python/jsonschema), js (node/acorn), ui (Python/playwright), gui (cargo +
# GUI test harness, builds a debug CLI for parity). A missing group is skipped
# with a warning; pass --strict to make it a hard error (CI).
# `bash build.sh --verify data` runs only that group; groups compose by the
# dependency order above.
#
# Performance profiling is NOT a build.sh gate: it is a manual, on-demand
# Rust example (see docs/VERIFY.md).
# Force a from-scratch Rust build with BUILD_FRESH=1 (see docs/VERIFY.md).
set -euo pipefail
cd "$(dirname "$0")"

ROOT="$(pwd)"

# --- CLI arguments --------------------------------------------------------
# MODE is the first positional token. A second positional token optionally
# selects one verify group. Options may appear in any order.
MODE=""
ENV_FILTER=""
STRICT=0
ENV_ONLY=0
for arg in "$@"; do
  case "$arg" in
    --strict) STRICT=1 ;;
    --env) ENV_ONLY=1; [[ -z "$MODE" ]] && MODE="--env" ;;
    -h|--help) MODE="--help" ;;
    --compile|--build|--verify|--quick|--build-gui|--test-gui|--sync-bin|--audit-git|--fingerprint)
      [[ -z "$MODE" ]] && MODE="$arg" ;;
    --*) ;;  # mode-specific flags are validated by the mode itself
    *) [[ -z "$ENV_FILTER" ]] && ENV_FILTER="$arg" ;;
  esac
done

# ---------------------------------------------------------------------------
# Rust target dir: cargo honours ~/.cargo/config.toml `[build] target-dir`
# (this repo's environment redirects it to %TEMP%\silkbom-work\target to dodge
# AV file-locks), so never assume $ROOT/target. Resolve it the same way
# cargo does: CARGO_TARGET_DIR env > cargo metadata > target fallback.
# ---------------------------------------------------------------------------
if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
  RUST_TARGET_DIR="$CARGO_TARGET_DIR"
else
  RUST_TARGET_DIR="$(cargo metadata --manifest-path "$ROOT/Cargo.toml" --no-deps --format-version 1 2>/dev/null \
    | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
  [[ -n "$RUST_TARGET_DIR" ]] || RUST_TARGET_DIR="$ROOT/target"
fi
export CARGO_TARGET_DIR="$RUST_TARGET_DIR"
SILKBOM="$RUST_TARGET_DIR/release/silkbom_cli"
[[ -x "$SILKBOM.exe" ]] && SILKBOM="$SILKBOM.exe"
GUI_BIN="$RUST_TARGET_DIR/release/silkbom"
[[ -x "$GUI_BIN.exe" ]] && GUI_BIN="$GUI_BIN.exe"


# ---------------------------------------------------------------------------
# Observability: per-phase wall-clock timing + stuck-process detection.
# Every phase is appended to <silkbom-work>/logs/build_timings.csv. Thresholds
# are deliberately generous (~2x warn, ~3x fail); exceeding them means the
# toolchain is unhealthy, not merely slow. See docs/VERIFY.md.
# ---------------------------------------------------------------------------
TEMP_BASE="$(cygpath -u "${TEMP:-${TMPDIR:-/tmp}}" 2>/dev/null || echo "${TMPDIR:-/tmp}")"
WORK="${SILKBOM_WORK:-$TEMP_BASE/silkbom-work}"
LOG_DIR="$WORK/logs"
mkdir -p "$LOG_DIR"
TIMING_LOG="$LOG_DIR/build_timings.csv"
[ -f "$TIMING_LOG" ] || printf 'timestamp,phase,ms,rc,status\n' > "$TIMING_LOG"

now_ms() { date +%s%3N; }

log_timing() {
  printf '%s,%s,%s,%s,%s\n' "$1" "$2" "$3" "$4" "$5" >> "$TIMING_LOG"
}

# run_timed <phase> <warn_ms> <fail_ms> -- <command> [args...]
run_timed() {
  local phase="$1" warn="$2" fail="$3"
  shift 3
  [[ "${1:-}" == "--" ]] && shift
  local t0 t1 ms rc=0 status="OK"
  t0="$(now_ms)"
  "$@" || rc=$?
  t1="$(now_ms)"
  ms=$((t1 - t0))
  if   (( rc != 0 )); then status="ERROR"
  elif (( ms > fail )); then status="SLOW-FAIL"
  elif (( ms > warn )); then status="WARN"; fi
  printf '[timing] %-30s %7dms  warn>%d fail>%d  %s (rc=%d)\n' \
    "$phase" "$ms" "$warn" "$fail" "$status" "$rc"
  log_timing "$(date -Iseconds)" "$phase" "$ms" "$rc" "$status"
  return "$rc"
}

# A hung cargo almost always leaves a cargo.exe/rustc.exe holding the target
# file lock. Detect BEFORE building; never kill repeatedly (that corrupts the
# incremental cache). Recovery is documented, not automated away.
detect_stuck() {
  local procs
  procs="$(tasklist 2>/dev/null | grep -iE '^(cargo|rustc)\.exe' || true)"
  if [[ -n "$procs" ]]; then
    echo "[stuck]残留构建进程，可能持有 target 文件锁:" >&2
    echo "$procs" >&2
    echo "[stuck]请先手动结束残留 cargo/rustc 进程；恢复 SOP 见 docs/VERIFY.md" >&2
    return 1
  fi
  return 0
}

# ---------------------------------------------------------------------------
# Standalone modes that need neither compile nor sample resolution.
# ---------------------------------------------------------------------------
if [[ "$MODE" == "--audit-git" ]]; then
  echo "[git] working tree status"
  git status -s
  echo "[git] all tracked + untracked-but-not-ignored files"
  FILES="$(git ls-files --cached --others --exclude-standard)"
  echo "$FILES" | wc -l | xargs echo "  count:"
  echo "$FILES" | head -60
  echo "[git] files >300KB (only golden snapshots expected)"
  echo "$FILES" | while read -r f; do
    if [ -f "$f" ]; then
      sz=$(stat -c%s "$f" 2>/dev/null || echo 0)
      [ "$sz" -gt 300000 ] && echo "  $sz $f"
    fi
    true
  done | sort -rn || true
  echo "[git] nested-repo / big-dependency leak check"
  if echo "$FILES" | grep -Eqi "^(deps/|toolchain/|dist/|data/)"; then
    echo "  WARN: leak detected!"
    exit 1
  else
    echo "  OK: clean"
  fi
  exit 0
fi

# Two Python interpreters are required because their dependencies are split:
#   PY_DATA -> data venv (jsonschema for contract/schema/oracle gates)
#   PY_UI   -> UI interpreter (playwright for the frontend behavior gate)
# They are NOT interchangeable; see docs/VERIFY.md. An explicit PY_DATA/PY_UI
# always wins; otherwise use a repo-local venv if present, then python3.
if [[ -z "${PY_DATA:-}" ]]; then
  for candidate in \
    "$ROOT/toolchain/ibomenv/Scripts/python.exe" "$ROOT/toolchain/ibomenv/bin/python" \
    "$ROOT/.venv/Scripts/python.exe" "$ROOT/.venv/bin/python"
  do
    if [[ -x "$candidate" ]]; then PY_DATA="$candidate"; break; fi
  done
  [[ -n "${PY_DATA:-}" ]] || PY_DATA="python3"
fi
PY_UI="${PY_UI:-python3}"
export SILKBOM_BIN="$SILKBOM"
OUT="$ROOT/dist"
mkdir -p "$OUT"

# ---------------------------------------------------------------------------
# Delivery binary sync. The cargo target dir lives under %TEMP% (AV file-lock
# workaround), so dist/ is the documented drop point for a runnable exe.
# Cargo has no post-link hook (build.rs runs before the final exe exists), so a
# bare `cargo build --release` cannot do this itself — always go through
# build.sh, or use --sync-bin to sync an exe you already built with cargo.
# dist/ is gitignored; this is a local convenience copy, never a source
# artifact. Skip when byte-identical to avoid touching a locked/running exe.
# ---------------------------------------------------------------------------
sync_binary() {
  local dst="$OUT/$(basename "$SILKBOM")"
  if [[ ! -f "$SILKBOM" ]]; then
    echo "[sync] MISSING: $SILKBOM (run build.sh --compile first)" >&2
    return 1
  fi
  if [[ -f "$dst" ]] && cmp -s "$SILKBOM" "$dst"; then
    echo "[sync] already current: ${dst#"$ROOT"/}"
    return 0
  fi
  if ! cp -f "$SILKBOM" "$dst"; then
    echo "[sync] FAILED to copy -> $dst (exe running or file locked?)" >&2
    return 1
  fi
  echo "[sync] synced -> ${dst#"$ROOT"/}"
}

# GUI exe sync: same target-dir/drop-point story as sync_binary(). Resolve the
# exe name at call time because on Windows it only appears after the build.
sync_gui_binary() {
  local src="$GUI_BIN"
  local dst="$OUT/silkbom.exe"
  if [[ ! -f "$src" ]]; then
    echo "[sync-gui] MISSING: $src (cargo build produced no GUI exe)" >&2
    return 1
  fi
  if [[ -f "$dst" ]] && cmp -s "$src" "$dst"; then
    echo "[sync-gui] already current: ${dst#"$ROOT"/}"
    return 0
  fi
  if ! cp -f "$src" "$dst"; then
    echo "[sync-gui] FAILED to copy -> $dst (exe running or file locked?)" >&2
    return 1
  fi
  echo "[sync-gui] synced -> ${dst#"$ROOT"/}"
}

# ---------------------------------------------------------------------------
# Freshness by CONTENT fingerprint, not mtime.
# Each deliverable declares its own dependency set: editing GUI code must not
# invalidate the CLI, while a real change in assets/ibom or src must. A bare
# `touch` changes nothing, and a fresh checkout needs no manual timestamp hacks.
# Records are written by build.sh next to dist/ so a manual `cargo build`
# cannot silently satisfy --verify.
# ---------------------------------------------------------------------------
freshness_file() { printf '%s/.freshness/%s.sha256' "$OUT" "$1"; }

fingerprint() {
  local kind="$1" paths abs=() p
  case "$kind" in
    cli) paths=(src assets/ibom Cargo.toml Cargo.lock build.rs build.sh dev/build-tools) ;;
    gui) paths=(crates/silkbom-gui src assets/ibom Cargo.toml Cargo.lock build.rs build.sh dev/build-tools) ;;
    *) echo "unknown freshness kind: $kind" >&2; return 1 ;;
  esac
  for p in "${paths[@]}"; do abs+=("$ROOT/$p"); done
  # Stream each file through a loop: xargs -0 can fail on Windows when the
  # inherited environment is close to the exec size limit.
  find "${abs[@]}" -type f -print0 2>/dev/null \
    | sort -z \
    | while IFS= read -r -d '' f; do sha256sum "$f"; done \
    | sha256sum | cut -d' ' -f1
}

record_fresh() {
  local kind="$1" fp
  fp="$(fingerprint "$kind")" || return 1
  mkdir -p "$OUT/.freshness"
  printf '%s\n' "$fp" > "$(freshness_file "$kind")"
}

# up_to_date <kind>: content matches the last recorded build.
up_to_date() {
  local kind="$1" f fp
  f="$(freshness_file "$kind")"
  [[ -f "$f" ]] || return 1
  fp="$(fingerprint "$kind")" || return 1
  [[ "$(cat "$f")" == "$fp" ]]
}

check_fresh() {
  local kind="$1" binary="$2" f fp
  [[ -f "$binary" || -f "$binary.exe" ]] || {
    echo "[verify] MISSING $kind binary: $binary" >&2
    return 1
  }
  f="$(freshness_file "$kind")"
  if [[ ! -f "$f" ]]; then
    echo "[verify] NO FRESHNESS RECORD for $kind (run build.sh --compile / --build-gui once)" >&2
    return 1
  fi
  fp="$(fingerprint "$kind")" || return 1
  if [[ "$(cat "$f")" != "$fp" ]]; then
    echo "[verify] STALE $kind: dependency content changed since the last build" >&2
    echo "[verify] rebuild with 'bash build.sh --compile' (CLI) or '--build-gui' (GUI)" >&2
    return 1
  fi
}

# --- --fingerprint: print the content fingerprint for a deliverable --------
if [[ "$MODE" == "--fingerprint" ]]; then
  fingerprint "${ENV_FILTER:-cli}"
  exit $?
fi

# --- --sync-bin: sync an already-built release exe (no compile) ------------
if [[ "$MODE" == "--sync-bin" ]]; then
  sync_binary
  exit $?
fi

# --- --build-gui: compile release GUI, then sync its exe to dist/ ------
if [[ "$MODE" == "--build-gui" ]]; then
  echo "[build-gui] Rust authoritative: silkbom (GUI release)"
  if [[ "${BUILD_FRESH:-0}" == "1" ]] || ! up_to_date gui || [[ ! -f "$GUI_BIN" && ! -f "$GUI_BIN.exe" ]]; then
    run_timed "build-gui/rust-release" 180000 600000 -- \
      cargo build --release --manifest-path "$ROOT/Cargo.toml" -p silkbom-gui --bin silkbom
    record_fresh gui
  else
    echo "[build-gui] up to date (fingerprint unchanged); skipping cargo"
  fi
  sync_gui_binary
  exit $?
fi

# --- --test-gui: CLI parity + GUI tests + fmt (GUI dependency graph) -------
if [[ "$MODE" == "--test-gui" ]]; then
  echo "[test-gui] ensure CLI binary exists (debug)"
  run_timed "gui/cli-build" 60000 180000 -- \
    cargo build --manifest-path "$ROOT/Cargo.toml" --bin silkbom_cli

  CLI_DEBUG="$RUST_TARGET_DIR/debug/silkbom_cli"
  [[ -x "$CLI_DEBUG.exe" ]] && CLI_DEBUG="$CLI_DEBUG.exe"
  if [[ ! -f "$CLI_DEBUG" ]]; then
    echo "[test-gui] MISSING: $CLI_DEBUG (cargo build --bin silkbom_cli produced nothing)" >&2
    exit 1
  fi

  echo "[test-gui] run GUI tests with SILKBOM_BIN=$CLI_DEBUG"
  run_timed "gui/test" 180000 600000 -- \
    env SILKBOM_BIN="$CLI_DEBUG" cargo test --manifest-path "$ROOT/Cargo.toml" -p silkbom-gui

  echo "[test-gui] rustfmt check (all workspace members)"
  run_timed "gui/fmt" 30000 90000 -- \
    cargo fmt --manifest-path "$ROOT/Cargo.toml" --all -- --check

  echo "[test-gui] OK: GUI tests + fmt passed"
  exit 0
fi

# Sample registry: `silkbom samples` is the single query implementation.
# Every lookup goes through the binary; no shell/Python here-doc duplication.
MANIFEST="$ROOT/tests/samples_manifest.json"
samples_query() {
  "$SILKBOM" samples --manifest "$MANIFEST" --root "$ROOT" "$@"
}
sample_by_role() {
  local path
  path="$(samples_query --role "$1" --field path --absolute)" || return 1
  [ -n "$path" ] || { echo "no sample with role=$1 in $MANIFEST" >&2; return 1; }
  printf '%s\n' "$path"
}
sample_by_name() {
  local path
  path="$(samples_query --name "$1" --field path --absolute)" || return 1
  [ -n "$path" ] || { echo "no sample named/aliased $1 in $MANIFEST" >&2; return 1; }
  printf '%s\n' "$path"
}
primary_field() {
  local value
  value="$(samples_query --role primary --field "$1")" || return 1
  [ -n "$value" ] || { echo "no sample with role=primary in $MANIFEST" >&2; return 1; }
  printf '%s\n' "$value"
}
supported_sample_names() { samples_query --supported --field name; }

resolve_primary_samples() {
  PRIMARY_BRD="$(sample_by_role primary)"
  PRIMARY_NAME="$(primary_field name)"
  PRIMARY_GOLDEN_NAME="$(primary_field golden-name)"
  [ -f "$PRIMARY_BRD" ] || { echo "primary sample missing: $PRIMARY_BRD" >&2; return 1; }
  echo "[samples] primary = ${PRIMARY_BRD#"$ROOT"/} (name=$PRIMARY_NAME)"
}

# ---------------------------------------------------------------------------
# Environment groups. Every verify gate declares the group it needs. One probe
# pass builds a status table; a missing group is skipped with a warning unless
# STRICT=1 (CI). ENV_FILTER restricts --verify / --env to a single group.
# Requires bash 4+ (Git Bash on Windows qualifies).
# ---------------------------------------------------------------------------
declare -A ENV_READY=()
declare -A ENV_REASON=()

probe_env_group() {
  local group="$1" reason="" p
  case "$group" in
    rust)
      command -v cargo >/dev/null 2>&1 || reason="cargo not on PATH"
      ;;
    cli)
      [[ -f "$SILKBOM" || -f "$SILKBOM.exe" ]] || reason="release CLI missing (run --compile)"
      ;;
    samples)
      [[ "${ENV_READY[cli]:-0}" == 1 ]] || reason="requires cli group"
      if [[ -z "$reason" ]]; then
        p="$(samples_query --role primary --field path --absolute 2>/dev/null)" || p=""
        [[ -n "$p" && -f "$p" ]] || reason="primary .brd missing (see tests/samples_manifest.json)"
      fi
      ;;
    data)
      "$PY_DATA" -c 'import jsonschema' >/dev/null 2>&1 || \
        reason="$PY_DATA lacks jsonschema"
      ;;
    js)
      if ! command -v node >/dev/null 2>&1; then
        reason="node not on PATH"
      elif ! node -e "require('acorn')" >/dev/null 2>&1; then
        reason="node lacks acorn (run npm install)"
      fi
      ;;
    ui)
      "$PY_UI" -c 'import playwright' >/dev/null 2>&1 || \
        reason="$PY_UI lacks playwright"
      ;;
    gui)
      command -v cargo >/dev/null 2>&1 || reason="cargo not on PATH"
      ;;
    *) reason="unknown group: $group" ;;
  esac
  if [[ -z "$reason" ]]; then ENV_READY[$group]=1; else ENV_READY[$group]=0; fi
  ENV_REASON[$group]="$reason"
}

probe_env() {
  local groups=("$@") g
  [[ ${#groups[@]} -gt 0 ]] || groups=(rust cli samples data js ui gui)
  for g in "${groups[@]}"; do probe_env_group "$g"; done
  echo "[env] capability table"
  for g in "${groups[@]}"; do
    if [[ "${ENV_READY[$g]}" == 1 ]]; then
      printf '  %-8s READY\n' "$g"
    else
      printf '  %-8s MISSING: %s\n' "$g" "${ENV_REASON[$g]}"
    fi
  done
}

# run_gated <group> <run_timed args...>: skip (or fail under --strict) when the
# group is unavailable or when ENV_FILTER selects another group.
run_gated() {
  local group="$1"
  shift
  if [[ -n "$ENV_FILTER" && "$ENV_FILTER" != "$group" ]]; then
    return 0
  fi
  if [[ "${ENV_READY[$group]:-0}" != 1 ]]; then
    if [[ "$STRICT" == 1 ]]; then
      echo "[FAIL] $group missing: ${ENV_REASON[$group]:-unknown}" >&2
      return 1
    fi
    echo "[SKIP] $group missing: ${ENV_REASON[$group]:-unknown}" >&2
    return 0
  fi
  run_timed "$@"
}

# --env: capability table only, no gates
if [[ "$MODE" == "--env" || "$ENV_ONLY" == 1 ]]; then
  if [[ -n "$ENV_FILTER" ]]; then probe_env "$ENV_FILTER"; else probe_env; fi
  exit 0
fi

# --- --quick: Rust-only local gate -----------------------------------------
if [[ "$MODE" == "--quick" ]]; then
  run_timed "quick/fmt"    30000 90000 -- cargo fmt --manifest-path "$ROOT/Cargo.toml" -- --check
  run_timed "quick/clippy" 60000 180000 -- cargo clippy --manifest-path "$ROOT/Cargo.toml" --all-targets --all-features -- -D warnings
  # Unit tests live in one lib test binary: cargo test is much faster there
  # (no per-test process startup). Integration and bin tests span many binaries,
  # where nextest's cross-binary parallelism wins. Keep the same total coverage.
  if command -v cargo-nextest >/dev/null 2>&1; then
    run_timed "quick/test-lib" 60000 180000 -- cargo test --manifest-path "$ROOT/Cargo.toml" --lib --quiet
    run_timed "quick/test-integrations" 180000 240000 -- cargo nextest run --manifest-path "$ROOT/Cargo.toml" -E 'kind(test) | kind(bin)' --no-fail-fast
  else
    run_timed "quick/test"   60000 180000 -- cargo test --manifest-path "$ROOT/Cargo.toml"
  fi
  echo "[quick] OK: fmt + clippy + test passed"
  exit 0
fi

# ---------------------------------------------------------------------------
# Compile phase (shared by --compile and --build). No tests, no export.
# ---------------------------------------------------------------------------
do_compile() {
  detect_stuck || return 1
  echo "[compile] Rust authoritative: silkbom_cli (release)"
  local cargo_args=(build --release --manifest-path "$ROOT/Cargo.toml" --quiet --bin silkbom_cli)
  if [[ "${BUILD_FRESH:-0}" == "1" ]]; then
    echo "  [fresh] removing $RUST_TARGET_DIR before build (BUILD_FRESH=1)"
    rm -rf "$RUST_TARGET_DIR"
    run_timed "compile/rust-release" 90000 180000 -- cargo "${cargo_args[@]}"
  elif up_to_date cli && [[ -f "$SILKBOM" || -f "$SILKBOM.exe" ]]; then
    echo "[compile] up to date (fingerprint unchanged); skipping cargo"
  else
    run_timed "compile/rust-release" 90000 180000 -- cargo "${cargo_args[@]}"
  fi
  record_fresh cli
  # Keep a runnable copy beside the delivered artifacts (shared with --sync-bin).
  sync_binary
  echo "[compile] OK: Rust binary ready"
}

# --- --compile: compile only -----------------------------------------------
if [[ "$MODE" == "--compile" ]]; then
  do_compile
  exit $?
fi

# --- --verify: verification only, never recompiles -------------------------
do_verify() {
  local groups=(rust cli samples data js ui gui)
  if [[ -n "$ENV_FILTER" ]]; then
    case "$ENV_FILTER" in
      rust|cli|samples|data|js|ui|gui) groups=("$ENV_FILTER") ;;
      *) echo "unknown verify group: $ENV_FILTER (expected rust|cli|samples|data|js|ui|gui)" >&2; return 2 ;;
    esac
  fi
  probe_env "${groups[@]}"

  # Filtered-out gates still expand their arguments; keep `set -u` happy.
  : "${PRIMARY_NAME:=}"
  : "${PRIMARY_GOLDEN_NAME:=}"

  # Only delivery groups need the release CLI + samples; `--verify rust` and
  # `--verify gui` run standalone (GUI builds its own debug CLI for parity).
  local need_cli=1
  [[ "$ENV_FILTER" == "rust" || "$ENV_FILTER" == "gui" ]] && need_cli=0
  if [[ "$need_cli" == 1 ]]; then
    # Preflight: --verify never recompiles. Every delivery gate consumes the IR
    # exported below, so the CLI and primary sample are mandatory here.
    echo "[verify] preflight: required binaries"
    [[ -x "$SILKBOM" || -f "$SILKBOM.exe" ]] || {
      echo "  MISSING: $SILKBOM (run build.sh --compile first)" >&2
      return 1
    }
    check_fresh cli "$SILKBOM" || return 1
    resolve_primary_samples || return 1

    echo "[verify 0] export primary board (Rust delivery)"
    # Delivery export is the shared input for data/js/ui gates: never filter it.
    run_timed "verify0/primary-ir"   60000 180000 -- "$SILKBOM" parse "$PRIMARY_BRD" "$OUT/board_ir_rust.json"
    run_timed "verify0/primary-ibom" 60000 180000 -- "$SILKBOM" project "$OUT/board_ir_rust.json" "$OUT/${PRIMARY_NAME}.ibom.json"
    # Cross-sample robustness. Names resolved via the manifest, no hardcoded paths.
    while read -r name; do
      name="${name%$'\r'}"
      [[ -z "$name" || "$name" == "$PRIMARY_NAME" ]] && continue
      S_BRD="$(sample_by_name "$name" 2>/dev/null || true)"
      if [[ -n "$S_BRD" && -f "$S_BRD" ]]; then
        echo "[verify 0] export extra sample $name (Rust)"
        run_timed "verify0/$name-rust" 60000 180000 -- "$SILKBOM" parse "$S_BRD" "$OUT/${name}_rust.json"
      else
        echo "[verify 0] extra sample $name not present"
      fi
    done < <(supported_sample_names)

    export PRIMARY_BRD="$PRIMARY_BRD"
    # BoardIR 1.0.0 has one fixed nm unit; all official oracles reuse verify0's
    # single IR and convert nm SVG numbers to mil locally.
    export SILKBOM_IR="$OUT/board_ir_rust.json"
    export SILKBOM_TEST_IR="$OUT/board_ir_rust.json"
  fi
  run_gated data "verify/1-exportjson"  60000 180000 -- env PRIMARY_NAME="$PRIMARY_NAME" "$PY_DATA" "$ROOT/tests/python/compare_exportjson.py"
  # Template pure helpers are browser globals; Node's VM tests run the exact
  # injected files, so they belong on the delivery gate beside the DOM suite.
  run_gated js "verify/1-js-unit"     30000  90000 -- node --test "$ROOT/tests/js/unit"/*.js
  run_gated data "verify/1-ibom-split"  30000  90000 -- "$PY_DATA" "$ROOT/tests/python/check_ibom_split.py"
  # Compile-time comment stripping must match acorn's AST view. The snapshot is
  # produced by --compile, so a missing one skips the gate (fails under --strict).
  STRIPPED_JS=""
  if [[ -d "$RUST_TARGET_DIR/release/build" ]]; then
    STRIPPED_JS="$(find "$RUST_TARGET_DIR/release/build" -path '*/out/ibom_min/ibom-entry.js' -print -quit 2>/dev/null || true)"
  fi
  if [[ -n "$STRIPPED_JS" ]]; then
    run_gated js "verify/1-js-strip"  30000  90000 -- node "$ROOT/tests/check_js_strip.mjs" "${STRIPPED_JS%/ibom-entry.js}" "$ROOT/assets/ibom"
  else
    if [[ "$STRICT" == 1 ]]; then
      echo "[FAIL] stripped JS snapshot missing (run --compile)" >&2
      return 1
    fi
    echo "[SKIP] js-strip: no stripped JS snapshot (run --compile)" >&2
  fi
  # HTML generation needs only the CLI and is the shared input for the UI gate.
  if [[ "$need_cli" == 1 ]]; then
    run_timed "verify/2-frontend-gen" 60000 180000 -- env BOARD="$PRIMARY_GOLDEN_NAME" bash "$ROOT/dev/scripts/gen_verify_html.sh"
  fi
  run_gated ui "verify/2-frontend-regress" 90000 240000 -- env BOARD="$PRIMARY_GOLDEN_NAME" PY_UI="$PY_UI" "$PY_UI" "$ROOT/tests/python/test_html_frontend_regression.py"
  # Unit tests share one lib binary; cross-binary tests use nextest in parallel.
  if command -v cargo-nextest >/dev/null 2>&1; then
    run_gated rust "verify/3-rust-lib" 60000 180000 -- cargo test --manifest-path "$ROOT/Cargo.toml" --lib --quiet
    run_gated rust "verify/3-rust-gate" 180000 240000 -- cargo nextest run --manifest-path "$ROOT/Cargo.toml" -E 'kind(test) | kind(bin)' --no-fail-fast
  else
    run_gated rust "verify/3-rust-gate" 90000 240000 -- cargo test --manifest-path "$ROOT/Cargo.toml" --quiet
  fi
  run_gated rust "verify/3-clippy"      60000 180000 -- cargo clippy --manifest-path "$ROOT/Cargo.toml" --all-targets --all-features -- -D warnings
  run_gated rust "verify/3-fmt"         30000 90000  -- cargo fmt --manifest-path "$ROOT/Cargo.toml" -- --check
  # GUI tests need a debug CLI for parity; building it does not touch the
  # release deliverable, so --verify still never recompiles dist artifacts.
  if [[ "${ENV_READY[gui]:-0}" == 1 ]]; then
    run_gated gui "verify/3-gui-cli" 60000 180000 -- \
      cargo build --manifest-path "$ROOT/Cargo.toml" --bin silkbom_cli
    local gui_cli="$RUST_TARGET_DIR/debug/silkbom_cli"
    [[ -x "$gui_cli.exe" ]] && gui_cli="$gui_cli.exe"
    if [[ -f "$gui_cli" ]]; then
      run_gated gui "verify/3-gui-test" 180000 600000 -- \
        env SILKBOM_BIN="$gui_cli" cargo test --manifest-path "$ROOT/Cargo.toml" -p silkbom-gui
    elif [[ -z "$ENV_FILTER" || "$ENV_FILTER" == "gui" ]]; then
      echo "[verify] GUI CLI missing: $gui_cli (cargo build failed)" >&2
      return 1
    fi
  fi
  run_gated data "verify/4-multi"       90000 240000 -- env PRIMARY_NAME="$PRIMARY_NAME" "$PY_DATA" "$ROOT/tests/python/test_multi_sample.py" "$OUT"
  # The three official oracles read the shared BoardIR 1.0.0 from verify0.
  run_gated data "verify/5-zone-geom"   60000 180000 -- "$PY_DATA" "$ROOT/tests/python/test_zone_geometry.py"
  run_gated data "verify/6-zone-oracle" 60000 180000 -- "$PY_DATA" "$ROOT/tests/python/test_zone_oracle_equivalence.py"
  run_gated data "verify/7-value-oracle" 60000 180000 -- "$PY_DATA" "$ROOT/tests/python/test_value_oracle_equivalence.py"
  echo "[verify] OK: available gates passed"
}

if [[ "$MODE" == "--verify" ]]; then
  do_verify
  exit $?
fi

# ---------------------------------------------------------------------------
# Default --build: compile, then export BoardIR/IBOM and the demo HTML.
# ---------------------------------------------------------------------------
if [[ "$MODE" == "--help" || ( "$MODE" != "--build" && -n "$MODE" ) ]]; then
  [[ "$MODE" == "--help" ]] || echo "unknown mode: $MODE" >&2
  echo "usage: build.sh [--compile|--build|--verify [group]|--quick|--build-gui|--test-gui|--env]" >&2
  echo "       build.sh [--sync-bin|--audit-git|--fingerprint cli|gui] [--strict]" >&2
  echo "  build gates: --compile --build --verify --quick" >&2
  echo "  GUI gates:   --build-gui --test-gui (also inside default --verify)" >&2
  echo "  maintenance: --sync-bin --audit-git --env" >&2
  echo "  verify groups: rust cli samples data js ui gui (default: all available)" >&2
  echo "  freshness: content fingerprints in dist/.freshness (no touch needed);" >&2
  echo "             BUILD_FRESH=1 forces a from-scratch cargo build" >&2
  echo "  --strict: missing environment fails instead of skip+warn (for CI)" >&2
  if [[ "$MODE" == "--help" ]]; then exit 0; else exit 2; fi
fi

do_compile || exit $?
resolve_primary_samples || exit 1

echo "[export 1/3] .brd -> BoardIR (Rust)"
run_timed "export/parse" 60000 180000 -- "$SILKBOM" parse "$PRIMARY_BRD" "$OUT/board_ir_rust.json"

echo "[export 2/3] BoardIR -> IBOM (Rust)"
run_timed "export/project" 60000 180000 -- "$SILKBOM" project "$OUT/board_ir_rust.json" "$OUT/${PRIMARY_NAME}.ibom.json"

# The delivered HTML must use `preview` (BRD in-memory): pad numbers live in
# the BRD-only `padnumbersGz` side channel, which the file-I/O `render` chain
# deliberately injects as null to keep the official pcbdata schema strict.
echo "[export 3/3] BRD -> interactive HTML (Rust preview, with pad numbers)"
run_timed "export/preview" 60000 180000 -- "$SILKBOM" preview "$PRIMARY_BRD" "$OUT/${PRIMARY_NAME}_bom.html"

HTML="$OUT/${PRIMARY_NAME}_bom.html"
echo "DONE: $HTML"
