#!/bin/sh
set -eu

here=$(cd "$(dirname "$0")" && pwd)
. "$here/versions.env"

command -v docker >/dev/null 2>&1 || { echo "managed-spike: docker is needed; run this on a Linux host" >&2; exit 2; }

stamp=$(date -u +%Y%m%dT%H%M%SZ)
out=${SPIKE_RESULTS:-$here/results}/$stamp
ctx=$(mktemp -d "${TMPDIR:-/tmp}/managed-spike-ctx.XXXXXX")
trap 'rm -rf "$ctx"' EXIT
mkdir -p "$ctx/managed-spike" "$ctx/agent-e2e" "$out"
cp -R "$here/Dockerfile" "$here/lib" "$here/container" "$ctx/managed-spike/"
cp "$here/../agent-e2e/stub-model.mjs" "$ctx/agent-e2e/stub-model.mjs"

image=cyber-managed-spike:$stamp
docker build -q -f "$ctx/managed-spike/Dockerfile" \
  --build-arg NODE_VERSION="$NODE_VERSION" --build-arg NODE_SHA256="$NODE_SHA256" \
  --build-arg CLAUDE_CODE_VERSION="$CLAUDE_CODE_VERSION" \
  --build-arg CODEX_VERSION="$CODEX_VERSION" --build-arg CODEX_SHA256="$CODEX_SHA256" \
  -t "$image" "$ctx" >/dev/null

docker run --rm --network none -e SPIKE_ONLY="${SPIKE_ONLY:-}" -v "$out:/out" "$image"
echo "managed-spike: results in $out"
