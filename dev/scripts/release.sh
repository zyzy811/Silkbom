#!/usr/bin/env bash
# Silkbom 发布产物构建入口。
#
# 产出（全部落在 dist/release/，gitignore）：
#   Silkbom-<ver>-windows-x86_64-setup.exe   Inno Setup 安装包
#   Silkbom-<ver>-windows-x86_64-portable.zip 绿色版（GUI + CLI）
#   latest.json                              GUI 检查更新读取的清单（内含 sha256）
#   latest-gitee.json                        同一清单，资产 URL 指向 Gitee 附件
#
# 用法：
#   bash dev/scripts/release.sh --dry-run       # 本地构建 + 校验，不上传
#   bash dev/scripts/release.sh --upload        # 构建 + 上传 GitHub Release
#   bash dev/scripts/release.sh --upload-gitee  # 上传 Gitee Release + 推送代码/tag
#   bash dev/scripts/release.sh --verify-only   # 按 latest.json 校验已有产物
#
# 设计要点：
# - 版本从 workspace Cargo.toml 读取，单一真值；.iss 通过 /D 注入，不硬编码。
# - 只发布安装包与绿色包两种成品；裸 exe 不上传，避免用户拿错版本。
# - sha256 只做下载完整性校验（传输损坏/断点续传），不是来源认证；
#   摘要写在清单里供 GUI 与本地校验复用，Release 平台自身也提供 digest，
#   因此不再单独产出 SHA256SUMS.txt（开发阶段、无外部用户）。
# - 双源：GitHub 为上游，Gitee 为国内镜像；清单 URL 各指向本源附件，
#   GUI 先读 Gitee 再回退 GitHub。两份清单由同一份产物生成，摘要一致。
# - --upload 需要 gh CLI；--upload-gitee 需要 Git Credential Manager 有 gitee.com 凭据。

set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$(pwd)"
RELEASE="$ROOT/dist/release"
ISCC="${ISCC:-/c/Program Files/Inno Setup 7/ISCC.exe}"
GITEE_OWNER="${GITEE_OWNER:-zy811}"
GITEE_REPO="${GITEE_REPO:-Silkbom}"

MODE="--dry-run"
for arg in "$@"; do
  case "$arg" in
    --dry-run|--upload|--upload-gitee|--verify-only) MODE="$arg" ;;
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
if [[ "$MODE" == "--upload-gitee" ]]; then
  git remote get-url gitee >/dev/null 2>&1 || { echo "MISSING: git remote 'gitee'" >&2; exit 1; }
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

# ---------- latest.json / latest-gitee.json ----------
PUB_DATE="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
GH_RELEASE_URL="https://github.com/zyzy811/Silkbom/releases/download/$TAG"
GT_RELEASE_URL="https://gitee.com/$GITEE_OWNER/$GITEE_REPO/releases/download/$TAG"
python3 - "$RELEASE" "$VERSION" "$PUB_DATE" "$GH_RELEASE_URL" "$GT_RELEASE_URL" "$BASE" <<'PY'
import hashlib, json, pathlib, sys

out_dir = pathlib.Path(sys.argv[1])
version = sys.argv[2]
pub_date = sys.argv[3]
gh_url = sys.argv[4]
gt_url = sys.argv[5]
base = sys.argv[6]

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
        "gh_url": f"{gh_url}/{filename}",
        "gt_url": f"{gt_url}/{filename}",
        "size": path.stat().st_size,
        "sha256": sha256(path),
    })

common = {
    "schema": 1,
    "version": version,
    "pub_date": pub_date,
    "channel": "stable",
}
for out_name, url_key in [("latest.json", "gh_url"), ("latest-gitee.json", "gt_url")]:
    manifest = dict(common)
    manifest["assets"] = [
        {k: v for k, v in a.items() if k != "gh_url" and k != "gt_url"} | {"url": a[url_key]}
        for a in assets
    ]
    (out_dir / out_name).write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"[release] wrote {out_name}")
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
  echo "[release] OK: uploaded GitHub"
fi

# ---------- Gitee 上传 ----------
if [[ "$MODE" == "--upload-gitee" ]]; then
  echo "[release] syncing code and tag to Gitee ..."
  # Gitee 的 schannel 后端在代理环境下易握手失败，显式用 openssl + HTTP/1.1。
  git -c http.sslBackend=openssl -c http.version=HTTP/1.1 push gitee main
  git -c http.sslBackend=openssl -c http.version=HTTP/1.1 push gitee "$TAG"

  echo "[release] publishing manifest + assets to Gitee ..."
  python3 - "$RELEASE" "$GITEE_OWNER" "$GITEE_REPO" "$VERSION" "$TAG" <<'PY'
import base64, json, os, pathlib, subprocess, sys, urllib.error, urllib.parse, urllib.request, uuid

out = pathlib.Path(sys.argv[1])
owner, repo, version, tag = sys.argv[2:6]
token = subprocess.run(
    ["git", "credential", "fill"],
    input="protocol=https\nhost=gitee.com\n\n",
    text=True, capture_output=True, check=True,
).stdout
for line in token.splitlines():
    if line.startswith("password="):
        token = line[len("password="):]
        break
else:
    raise SystemExit("MISSING: gitee.com credential")

BASE = "https://gitee.com/api/v5/repos"
def call(path, method="GET", data=None, raw_body=None, content_type=None):
    url = f"{BASE}/{owner}/{repo}{path}"
    sep = "&" if "?" in path else "?"
    url += sep + "access_token=" + urllib.parse.quote(token)
    body = raw_body if raw_body is not None else (urllib.parse.urlencode(data).encode() if data else None)
    req = urllib.request.Request(url, data=body, method=method)
    if content_type:
        req.add_header("Content-Type", content_type)
    try:
        with urllib.request.urlopen(req, timeout=300) as r:
            payload = r.read()
            return json.loads(payload) if payload else None
    except urllib.error.HTTPError as e:
        raise SystemExit(f"Gitee API {method} {path}: HTTP {e.code} {e.read().decode()[:300]}")

def upsert_file(path, data, message):
    existing = None
    try:
        existing = call(f"/contents/{path}?ref=main")
    except SystemExit:
        pass
    payload = {
        "content": base64.b64encode(data).decode(),
        "message": message,
        "branch": "main",
        "encoding": "base64",
    }
    if isinstance(existing, dict) and "sha" in existing:
        payload["sha"] = existing["sha"]
        method = "PUT"
    else:
        method = "POST"
    url = f"{BASE}/{owner}/{repo}/contents/{path}?access_token=" + urllib.parse.quote(token)
    req = urllib.request.Request(url, data=urllib.parse.urlencode(payload).encode(), method=method)
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            json.load(r)
        print(f"[release] {method} repo file: {path}")
    except urllib.error.HTTPError as e:
        raise SystemExit(f"Gitee contents {method} {path}: HTTP {e.code} {e.read().decode()[:300]}")

# Gitee 没有 releases/latest 别名；清单以仓库根文件发布，raw URL 与 tag 无关。
upsert_file("latest.json", (out / "latest-gitee.json").read_bytes(),
            f"chore: publish update manifest for {tag}")

release = call(f"/releases/tags/{tag}")
if not release:
    release = call("/releases", method="POST", data={
        "tag_name": tag, "name": f"Silkbom {version}",
        "body": "See CHANGELOG.md", "target_commitish": "main", "prerelease": False,
    })
release_id = release["id"]
print(f"[release] Gitee release id={release_id}")

assets = call(f"/releases/{release_id}/attach_files") or []
existing = {a["name"]: a["id"] for a in assets}
# 清单 URL 已按 Gitee 重写，必须以 latest.json 为名上传 Gitee 副本。
uploads = {
    f"Silkbom-{version}-windows-x86_64-setup.exe": out / f"Silkbom-{version}-windows-x86_64-setup.exe",
    f"Silkbom-{version}-windows-x86_64-portable.zip": out / f"Silkbom-{version}-windows-x86_64-portable.zip",
    "latest.json": out / "latest-gitee.json",
}
for name, path in uploads.items():
    if name in existing:
        call(f"/releases/{release_id}/attach_files/{existing[name]}", method="DELETE")
        print(f"[release] replaced: {name}")
    boundary = "----silkbom" + uuid.uuid4().hex
    body = b""
    body += f"--{boundary}\r\n".encode()
    body += f'Content-Disposition: form-data; name="file"; filename="{name}"\r\n'.encode()
    body += b"Content-Type: application/octet-stream\r\n\r\n"
    body += path.read_bytes() + b"\r\n"
    body += f"--{boundary}--\r\n".encode()
    result = call(
        f"/releases/{release_id}/attach_files", method="POST", raw_body=body,
        content_type=f"multipart/form-data; boundary={boundary}",
    )
    print(f"[release] uploaded: {name} -> {result['browser_download_url']}")
print("[release] OK: uploaded Gitee")
PY
fi
