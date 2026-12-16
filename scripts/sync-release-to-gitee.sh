#!/usr/bin/env bash
# Sync a GitHub Release (tag + installers) to a Gitee Release.
#
# Required env:
#   GITEE_ACCESS_TOKEN  personal access token with projects/releases write
#   TAG                 e.g. v0.1.0
#
# Optional:
#   GITEE_OWNER         default: chinesejar
#   GITEE_REPO          default: scidata-studio
#   ASSET_DIR           directory of files to attach (default: packages)
#   TARGET_COMMITISH    branch/sha for the Gitee tag (default: master, then main)
#   RELEASE_NAME        release title (default: TAG)
#   RELEASE_BODY        release notes
#
# Note: GitHub-hosted runners → gitee.com uploads are often ~20–40 KB/s.
# A 20 MiB installer can take 10–20+ minutes. Prefer speed-limit abort over
# hanging forever when the connection stalls.
set -euo pipefail

: "${GITEE_ACCESS_TOKEN:?GITEE_ACCESS_TOKEN is required}"
: "${TAG:?TAG is required}"

GITEE_OWNER="${GITEE_OWNER:-chinesejar}"
GITEE_REPO="${GITEE_REPO:-scidata-studio}"

ASSET_DIR="${ASSET_DIR:-packages}"
API="https://gitee.com/api/v5"
AUTH="access_token=${GITEE_ACCESS_TOKEN}"

# Abort if transfer drops below 1 KiB/s for 3 minutes (stalled).
# No hard max-time: a 20 MiB file at ~30 KiB/s needs ~12 minutes.
SPEED_LIMIT="${GITEE_SPEED_LIMIT:-1024}"
SPEED_TIME="${GITEE_SPEED_TIME:-180}"
CONNECT_TIMEOUT="${GITEE_CONNECT_TIMEOUT:-30}"
MAX_ATTEMPTS="${GITEE_UPLOAD_ATTEMPTS:-3}"

json_get() {
  python3 -c 'import json,sys; d=json.load(sys.stdin); print(d'"$1"')'
}

curl_api() {
  curl --http1.1 --fail --silent --show-error \
    --connect-timeout "$CONNECT_TIMEOUT" \
    --max-time 120 \
    --retry 3 --retry-delay 5 --retry-all-errors \
    "$@"
}

echo "[gitee] owner=${GITEE_OWNER} repo=${GITEE_REPO} tag=${TAG}"

if [[ -z "${TARGET_COMMITISH:-}" ]]; then
  if curl_api "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/branches/master?${AUTH}" >/dev/null 2>&1; then
    TARGET_COMMITISH=master
  else
    TARGET_COMMITISH=main
  fi
fi
echo "[gitee] target_commitish=${TARGET_COMMITISH}"

RELEASE_NAME="${RELEASE_NAME:-$TAG}"
RELEASE_BODY="${RELEASE_BODY:-SciData Studio ${TAG} installers (mirrored from GitHub Releases).}"

RELEASE_JSON="$(curl_api "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/releases/tags/${TAG}?${AUTH}" 2>/dev/null || true)"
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
  CREATE_JSON="$(curl_api -X POST \
    -H 'Content-Type: application/json;charset=UTF-8' \
    -d "$PAYLOAD" \
    "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/releases?${AUTH}")"
  RELEASE_ID="$(printf '%s' "$CREATE_JSON" | json_get "['id']")"
  echo "[gitee] created release id=${RELEASE_ID}"
else
  echo "[gitee] reuse release id=${RELEASE_ID}"
fi

list_existing() {
  curl_api "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/releases/${RELEASE_ID}/attach_files?${AUTH}&per_page=100" \
    | python3 -c 'import json,sys; print("\n".join(a.get("name","") for a in json.load(sys.stdin)))' 2>/dev/null || true
}

EXISTING="$(list_existing)"

mapfile -t FILES < <(find "$ASSET_DIR" -type f \( \
  -name '*.deb' -o -name '*.rpm' -o -name '*.dmg' -o -name '*-setup.exe' \
\) | sort)

if [[ ${#FILES[@]} -eq 0 ]]; then
  echo "[gitee] no installer files under ${ASSET_DIR}" >&2
  exit 1
fi

echo "[gitee] ${#FILES[@]} installer(s) to sync (overseas upload is often ~30KB/s)"
ok=0
fail=0

for f in "${FILES[@]}"; do
  name="$(basename "$f")"
  size_h="$(du -h "$f" | awk '{print $1}')"
  if printf '%s\n' "$EXISTING" | grep -Fxq -- "$name"; then
    echo "[gitee] skip existing ${name}"
    ok=$((ok + 1))
    continue
  fi

  uploaded=0
  for attempt in $(seq 1 "$MAX_ATTEMPTS"); do
    echo "[gitee] uploading ${name} (${size_h}) attempt ${attempt}/${MAX_ATTEMPTS}"
    out="/tmp/gitee-attach-${name}.json"
    err="/tmp/gitee-attach-${name}.err"
    rm -f "$out" "$err"
    # Progress to stderr so Actions logs show movement; abort if stalled.
    if curl --http1.1 --fail --show-error \
      --connect-timeout "$CONNECT_TIMEOUT" \
      --speed-limit "$SPEED_LIMIT" \
      --speed-time "$SPEED_TIME" \
      --progress-bar \
      -X POST \
      -F "access_token=${GITEE_ACCESS_TOKEN}" \
      -F "file=@${f}" \
      "${API}/repos/${GITEE_OWNER}/${GITEE_REPO}/releases/${RELEASE_ID}/attach_files" \
      -o "$out" 2>"$err"
    then
      url="$(python3 -c 'import json; print(json.load(open("'"$out"'")).get("browser_download_url",""))' 2>/dev/null || true)"
      echo "[gitee] uploaded ${name}${url:+ -> $url}"
      uploaded=1
      ok=$((ok + 1))
      EXISTING="$(printf '%s\n%s\n' "$EXISTING" "$name")"
      break
    fi
    echo "[gitee] upload failed for ${name} (attempt ${attempt}):" >&2
    sed -n '1,20p' "$err" >&2 || true
    # A timed-out request may still have landed; refresh and skip if present.
    EXISTING="$(list_existing)"
    if printf '%s\n' "$EXISTING" | grep -Fxq -- "$name"; then
      echo "[gitee] ${name} appeared after failed attempt; treating as uploaded"
      uploaded=1
      ok=$((ok + 1))
      break
    fi
    sleep $((attempt * 10))
  done

  if [[ "$uploaded" -eq 0 ]]; then
    echo "[gitee] giving up on ${name}" >&2
    fail=$((fail + 1))
  fi
done

echo "[gitee] summary: ok=${ok} fail=${fail}"
echo "[gitee] done: https://gitee.com/${GITEE_OWNER}/${GITEE_REPO}/releases/tag/${TAG}"
if [[ "$fail" -gt 0 ]]; then
  exit 1
fi
