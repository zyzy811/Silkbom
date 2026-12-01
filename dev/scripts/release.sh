#!/usr/bin/env bash
# Silkbom 发布产物构建入口。
#
# 产出（全部落在 dist/release/，gitignore）：
#   Silkbom-<ver>-windows-x86_64-setup.exe   Inno Setup 安装包
#   Silkbom-<ver>-windows-x86_64-portable.zip 绿色版（GUI + CLI）
#   latest.json                              GUI 检查更新读取的清单（内含 sha256）
#
# 用法：
#   bash dev/scripts/release.sh --dry-run     # 本地构建 + 校验，不上传
#   bash dev/scripts/release.sh --upload      # 构建 + 上传 GitHub Release
#   bash dev/scripts/release.sh --verify-only # 按 latest.json 校验已有产物
#
# 设计要点：
# - 版本从 workspace Cargo.toml 读取，单一真值；.iss 通过 /D 注入，不硬编码。
# - 只发布安装包与绿色包两种成品；裸 exe 不上传，避免用户拿错版本。
# - sha256 只做下载完整性校验（传输损坏/断点续传），不是来源认证；
#   摘要写在 latest.json 里供 GUI 与本地校验复用，GitHub Release 自身也提供 digest，
#   因此不再单独产出 SHA256SUMS.txt（开发阶段、无外部用户）。
# - --upload 需要 gh CLI 已登录；缺失时报错退出，不静默跳过。

set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$(pwd)"
RELEASE="$ROOT/dist/release"
ISCC="${ISCC:-/c/Program Files/Inno Setup 7/ISCC.exe}"

MODE="--dry-run"
for arg in "$@"; do
  case "$arg" in
    --dry-run|--upload|--verify-only) MODE="$arg" ;;
    -h|--help)
      sed -n '2,20p' "$0"
      exit 0 ;;
    *) echo "unknown arg: $arg" >&2; exit 2 ;;
  esac
done

# ---------- 版本与标签 ----------
VERSION="$(cargo metadata --manifest-path "$ROOT/Cargo.toml" --no-deps --format-version 1 \
  | python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')"
TAG="v$VERSION"
BASE="Silkbom-$VERSION-windows-x86_64"
echo "[release] version=$VERSION tag=$TAG mode=$MODE"

if [[ "$MODE" == "--verify-only" ]]; then
  [[ -f "$RELEASE/latest.json" ]] || { echo "MISSING: latest.json" >&2; exit 1; }
  python3 - "$RELEASE" <<'PY'
import hashlib, json, pathlib, sys

out = pathlib.Path(sys.argv[1])
manifest = json.loads((out / "latest.json").read_text(encoding="utf-8"))
for asset in manifest["assets"]:
    path = out / asset["name"]
    if not path.is_file():
        raise SystemExit(f"MISSING: {asset['name']}")
    data = path.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    if len(data) != asset["size"] or digest != asset["sha256"]:
        raise SystemExit(f"MISMATCH: {asset['name']} size={len(data)} sha256={digest}")
    print(f"{asset['name']}: OK")
print("all checksums verified against latest.json")
PY
  echo "[release] OK: all checksums verified"
  exit 0
fi

# ---------- 工具检查 ----------
[[ -x "$ISCC" ]] || { echo "MISSING: ISCC.exe at $ISCC (set ISCC env var)" >&2; exit 1; }
command -v python3 >/dev/null || { echo "MISSING: python3" >&2; exit 1; }
if [[ "$MODE" == "--upload" ]]; then
  command -v gh >/dev/null || { echo "MISSING: gh CLI (install and 'gh auth login' first)" >&2; exit 1; }
fi

# ---------- 构建两个 exe ----------
echo "[release] building CLI + GUI (release)..."
bash "$ROOT/build.sh" --compile
bash "$ROOT/build.sh" --build-gui

GUI_SRC="$ROOT/dist/silkbom.exe"
CLI_SRC="$ROOT/dist/silkbom_cli.exe"
[[ -f "$GUI_SRC" ]] || { echo "MISSING: $GUI_SRC" >&2; exit 1; }
[[ -f "$CLI_SRC" ]] || { echo "MISSING: $CLI_SRC" >&2; exit 1; }

rm -rf "$RELEASE"
mkdir -p "$RELEASE"

GUI_OUT="$RELEASE/$BASE-gui.exe"
CLI_OUT="$RELEASE/$BASE-cli.exe"
cp -f "$GUI_SRC" "$GUI_OUT"
cp -f "$CLI_SRC" "$CLI_OUT"

# ---------- Inno Setup ----------
# ISCC 是 Windows 程序；用 powerhsell 调用避免 Git Bash 的 /D 参数转义问题。
ISCC_WIN="$(cygpath -w "$ISCC")"
ISS_WIN="$(cygpath -w "$ROOT/dev/installer/Silkbom.iss")"
SRC_WIN="$(cygpath -w "$RELEASE")"
echo "[release] compiling Setup.exe ..."
powershell.exe -NoProfile -NonInteractive -Command \
  "& '$ISCC_WIN' '/DAppVersion=$VERSION' \"/DSourceDir=$SRC_WIN\" \
    '/DGuiFileName=$BASE-gui.exe' '/DCliFileName=$BASE-cli.exe' '$ISS_WIN'" \
  | tail -5
SETUP_OUT="$RELEASE/$BASE-setup.exe"
[[ -f "$SETUP_OUT" ]] || { echo "MISSING: setup exe after ISCC" >&2; exit 1; }

# ---------- 绿色 zip ----------
# Inno Setup 内建 /PORTABLE=1 是安装器模式；绿色版另打 zip。
# GNU tar 的 -a 在本机不按扩展名选 zip（实测写出 tar），用 python zipfile 保证格式正确。
ZIP_OUT="$RELEASE/$BASE-portable.zip"
python3 - "$RELEASE" "$BASE" <<'PY'
import pathlib, sys, zipfile

out_dir = pathlib.Path(sys.argv[1])
base = sys.argv[2]
zip_path = out_dir / f"{base}-portable.zip"
with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=6) as zf:
    for name in (f"{base}-gui.exe", f"{base}-cli.exe"):
        zf.write(out_dir / name, arcname=name)
print("[release] wrote portable zip")
PY
[[ -f "$ZIP_OUT" ]] || { echo "MISSING: portable zip" >&2; exit 1; }
unzip -t "$ZIP_OUT" >/dev/null || { echo "INVALID: portable zip" >&2; exit 1; }

# ---------- latest.json ----------
PUB_DATE="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
RELEASE_URL="https://github.com/zyzy811/Silkbom/releases/download/$TAG"
python3 - "$RELEASE" "$VERSION" "$PUB_DATE" "$RELEASE_URL" "$BASE" <<'PY'
import hashlib, json, pathlib, sys

out_dir = pathlib.Path(sys.argv[1])
version = sys.argv[2]
pub_date = sys.argv[3]
base_url = sys.argv[4]
base = sys.argv[5]

def sha256(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()

assets = []
for kind, filename in [
    ("setup", f"{base}-setup.exe"),
    ("portable", f"{base}-portable.zip"),
]:
    path = out_dir / filename
    assets.append({
        "kind": kind,
        "name": filename,
        "url": f"{base_url}/{filename}",
        "size": path.stat().st_size,
        "sha256": sha256(path),
    })

manifest = {
    "schema": 1,
    "version": version,
    "pub_date": pub_date,
    "channel": "stable",
    "assets": assets,
}
(out_dir / "latest.json").write_text(
    json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
)
print("[release] wrote latest.json")
PY

echo "[release] OK: dry-run artifacts ready in ${RELEASE#"$ROOT"/}"

# ---------- 上传 ----------
if [[ "$MODE" == "--upload" ]]; then
  echo "[release] uploading to GitHub Release $TAG ..."
  # 先确保 tag 与 Release 存在；已有则复用，不删旧资产（同名资产 gh 会覆盖）。
  if ! gh release view "$TAG" >/dev/null 2>&1; then
    gh release create "$TAG" --title "Silkbom $VERSION" --notes "See CHANGELOG.md" \
      --target "$(git rev-parse HEAD)"
  fi
  gh release upload "$TAG" \
    "$SETUP_OUT" "$ZIP_OUT" "$RELEASE/latest.json" --clobber
  echo "[release] OK: uploaded"
fi
