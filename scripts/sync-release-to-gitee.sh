#!/usr/bin/env bash
# Sync a GitHub Release (tag + installers) to a Gitee Release.
#
# Required env:
#   GITEE_ACCESS_TOKEN  personal access token with projects/releases write
#   GITEE_OWNER         e.g. chinesejar (optional; default chinesejar)
#   GITEE_REPO          e.g. scidata-studio (optional; default scidata-studio)
#   TAG                 e.g. v0.1.0
#
# Optional:
#   ASSET_DIR           directory of files to attach (default: packages)
#   TARGET_COMMITISH    branch/sha for the Gitee tag (default: master, then main)
#   RELEASE_NAME        release title (default: TAG)
#   RELEASE_BODY        release notes (default: mirrored from GitHub / short text)
#
# Gitee does not import GitHub Release attachments; this script creates the
# Release via API and uploads each installer with attach_files.
set -euo pipefail

: "${GITEE_ACCESS_TOKEN:?GITEE_ACCESS_TOKEN is required}"
: "${TAG:?TAG is required}"

# Default mirror: https://gitee.com/chinesejar/scidata-studio
GITEE_OWNER="${GITEE_OWNER:-chinesejar}"
GITEE_REPO="${GITEE_REPO:-scidata-studio}"

ASSET_DIR="${ASSET_DIR:-packages}"
API="https://gitee.com/api/v5"
AUTH="access_token=${GITEE_ACCESS_TOKEN}"

json_get() {
  python3 -c 'import json,sys; d=json.load(sys.stdin); print(d'"$1"')'
}

echo "[gitee] owner=${GITEE_OWNER} repo=${GITEE_REPO} tag=${TAG}"

# Resolve target commitish: prefer explicit, else master, else main.
if [[ -z "${TARGET_COMMITISH:-}" ]]; then
  if curl -fsS "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/branches/master?${AUTH}" >/dev/null 2>&1; then
    TARGET_COMMITISH=master
  else
    TARGET_COMMITISH=main
  fi
fi
echo "[gitee] target_commitish=${TARGET_COMMITISH}"

RELEASE_NAME="${RELEASE_NAME:-$TAG}"
RELEASE_BODY="${RELEASE_BODY:-SciData Studio ${TAG} installers (mirrored from GitHub Releases).}"

# Find existing release by tag.
RELEASE_JSON="$(curl -fsS "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/releases/tags/${TAG}?${AUTH}" 2>/dev/null || true)"
RELEASE_ID=""
if [[ -n "$RELEASE_JSON" ]]; then
  RELEASE_ID="$(printf '%s' "$RELEASE_JSON" | json_get "['id']" 2>/dev/null || true)"
fi

if [[ -z "$RELEASE_ID" || "$RELEASE_ID" == "None" ]]; then
  echo "[gitee] creating release ${TAG}"
  PAYLOAD="$(
    TAG="$TAG" RELEASE_NAME="$RELEASE_NAME" RELEASE_BODY="$RELEASE_BODY" \
    TARGET_COMMITISH="$TARGET_COMMITISH" python3 - <<'PY'
import json, os
print(json.dumps({
    "tag_name": os.environ["TAG"],
    "name": os.environ["RELEASE_NAME"],
    "body": os.environ["RELEASE_BODY"] or os.environ["TAG"],
    "target_commitish": os.environ["TARGET_COMMITISH"],
    "prerelease": False,
}, ensure_ascii=False))
PY
  )"
  CREATE_JSON="$(curl -fsS -X POST \
    -H 'Content-Type: application/json;charset=UTF-8' \
    -d "$PAYLOAD" \
    "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/releases?${AUTH}")"
  RELEASE_ID="$(printf '%s' "$CREATE_JSON" | json_get "['id']")"
  echo "[gitee] created release id=${RELEASE_ID}"
else
  echo "[gitee] reuse release id=${RELEASE_ID}"
fi

# Existing attachment names (skip re-upload when present).
EXISTING="$(curl -fsS "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/releases/${RELEASE_ID}/attach_files?${AUTH}&per_page=100" \
  | python3 -c 'import json,sys; print("\n".join(a.get("name","") for a in json.load(sys.stdin)))' 2>/dev/null || true)"

mapfile -t FILES < <(find "$ASSET_DIR" -type f \( \
  -name '*.deb' -o -name '*.rpm' -o -name '*.dmg' -o -name '*-setup.exe' \
\) | sort)

if [[ ${#FILES[@]} -eq 0 ]]; then
  echo "[gitee] no installer files under ${ASSET_DIR}" >&2
  exit 1
fi

for f in "${FILES[@]}"; do
  name="$(basename "$f")"
  if printf '%s\n' "$EXISTING" | grep -Fxq -- "$name"; then
    echo "[gitee] skip existing ${name}"
    continue
  fi
  echo "[gitee] uploading ${name} ($(du -h "$f" | awk '{print $1}'))"
  curl -fsS -X POST \
    -F "file=@${f}" \
    "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/releases/${RELEASE_ID}/attach_files?${AUTH}" \
    -o /tmp/gitee-attach-${name}.json
  url="$(python3 -c 'import json; print(json.load(open("'"/tmp/gitee-attach-${name}.json"'")).get("browser_download_url",""))' 2>/dev/null || true)"
  echo "[gitee] uploaded ${name}${url:+ -> $url}"
done

echo "[gitee] done: https://gitee.com/${GITEE_OWNER}/${GITEE_REPO}/releases/tag/${TAG}"
