#!/usr/bin/env bash
#
# release.sh — cut a GlassHome release: build + sign the universal APK,
# checksum it, commit + tag, and publish a GitHub Release.
#
# Prereqs:
#   - keystore:  GLASSHOME_KEYSTORE + GLASSHOME_KEYSTORE_PASS
#     (defaults below; the keystore lives outside the repo and the
#     passphrase in a sidecar file next to it)
#   - GitHub:    a one-shot PAT in $PAT_FILE (never committed, never
#     echoed) with repo+workflow scope; used via URL auth, not the
#     `gh` CLI keyring.
#
# Usage:
#   bash scripts/release.sh [version]   # default: v0.2.0
#
set -euo pipefail

VERSION="${1:-v0.2.0}"
cd "$(dirname "$0")/.."

KEYSTORE="${GLASSHOME_KEYSTORE:-C:/Users/bunra/.t3/userdata/secrets/glasshome-release.jks}"
KEY_PASS_FILE="${GLASSHOME_KEYSTORE_PASS:-C:/Users/bunra/.t3/userdata/secrets/glasshome-release.jks.pass}"
PAT_FILE="${GLASSHOME_PAT:-C:/Users/bunra/.t3/userdata/secrets/files/aa9f473dd547ca911879a52a0ec362e4}"
REPO_URL="https://github.com/bunrat7/glass-home.git"
REPO_API="https://api.github.com/repos/bunrat7/glass-home"

[ -f "$KEYSTORE" ] || { echo "missing keystore $KEYSTORE" >&2; exit 1; }
PASS="$(cat "$KEY_PASS_FILE")"

# ---------------------------------------------------------------- build
# Reuse the existing universal APK if present (APK assembly is
# non-deterministic, so the checksum we publish must come from the exact
# artifact). Only build when the artifact is missing.
APK=app/android/build/universal/GlassHome-universal.apk
if [ ! -f "$APK" ]; then
  GLASSHOME_KEYSTORE="$KEYSTORE" \
  GLASSHOME_KEYSTORE_ALIAS="${GLASSHOME_KEYSTORE_ALIAS:-glasshome}" \
  GLASSHOME_KEYSTORE_PASS="$PASS" \
  bash app/android/build-apk.sh universal
fi
[ -f "$APK" ] || { echo "build did not produce $APK" >&2; exit 1; }

# ---------------------------------------------------------------- verify
BT="$(ls -d "C:/Users/bunra/AppData/Local/Android/sdk/build-tools/"*/ | sort -V | tail -1)"
WIN_APK="$(cygpath -w "$APK")"
powershell -NoProfile -Command "& '$(cygpath -w "${BT%/}/apksigner.bat")' verify --print-certs '$WIN_APK'" \
  || { echo "signature check failed" >&2; exit 1; }

ASSET_NAME="$(basename "$APK")"
CHECKSUMS="$(printf '%s  %s\n' "$(sha256sum "$APK" | awk '{print $1}')" "$ASSET_NAME")"
echo "==> checksum: $CHECKSUMS"

# ---------------------------------------------------------------- notes
NOTES_FILE="docs/releases/${VERSION}.md"
[ -f "$NOTES_FILE" ] || { echo "missing release notes $NOTES_FILE" >&2; exit 1; }
# Sync the notes' checksum to the exact artifact being published:
python - "$NOTES_FILE" "$CHECKSUMS" <<'PY'
import re, sys
path, new_line = sys.argv[1], sys.argv[2]
text = open(path, encoding="utf-8").read()
# Replace the single checksum line (64-hex digest + .apk filename).
text = re.sub(r"^[0-9a-f]{64}\s+\S+\.apk\s*$",
              lambda m: new_line, text, flags=re.M)
open(path, "w", encoding="utf-8").write(text)
print("notes checksum ->", new_line)
PY

# ---------------------------------------------------------------- commit
git add -A
git commit -m "release ${VERSION}: universal signed APK + truthful onboarding"

# ---------------------------------------------------------------- tag + push
git tag "$VERSION" 2>/dev/null || git tag -f "$VERSION"
AUTH_URL="https://x-access-token:$(tr -d '[:space:]' < "$PAT_FILE")@github.com/bunrat7/glass-home.git"
git push "$AUTH_URL" master --tags
unset AUTH_URL

# ---------------------------------------------------------------- publish
echo "==> publishing GitHub release ${VERSION}"
RELEASE_JSON="$(curl -sfS -X POST \
  -H "Authorization: token $(tr -d '[:space:]' < "$PAT_FILE")" \
  -H "Content-Type: application/json" \
  -d "$(python - "$VERSION" <<'PY'
import json, sys
version = sys.argv[1]
notes = open('docs/releases/%s.md' % version, encoding='utf-8').read()
print(json.dumps({
  "tag_name": version,
  "target_commitish": "master",
  "name": version,
  "body": notes,
  "draft": False,
  "prerelease": True,
}))
PY
)" \
  "$REPO_API/releases")"
# The upload_url is a JSON:API template: .../releases/{id}/assets{?name,label}
# Expand it to a concrete asset URL by appending ?name=<basename>.
UPLOAD_URL="$(python - "$RELEASE_JSON" "$ASSET_NAME" <<'PY'
import json, re, sys
tpl = json.loads(sys.argv[1])['upload_url']
name  = sys.argv[2]
base  = tpl.split('{', 1)[0]                       # drop the {…} template
print(f"{base}?name={name}")
PY
)"
echo "==> uploading $APK as release asset"
curl -sfS -X POST \
  -H "Authorization: token $(tr -d '[:space:]' < "$PAT_FILE")" \
  -H "Content-Type: application/octet-stream" \
  --data-binary @"$APK" \
  "$UPLOAD_URL"
unset PAT_FILE

echo "==> ${VERSION} published (pre-release). Assets:"
curl -sfS \
  -H "Authorization: token $(tr -d '[:space:]' < "$PAT_FILE")" \
  "$REPO_API/releases/tags/$VERSION" \
  | python -c "import json,sys; r=json.load(sys.stdin); [print(' ', a['name'], a['size']) for a in r['assets']]"
unset PAT_FILE

echo "==> done: tag ${VERSION} pushed, release published, asset uploaded."
echo "Verify CI: https://github.com/bunrat7/glass-home/actions"
