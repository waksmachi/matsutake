#!/usr/bin/env bash
# Downloads the data that the app ships, content.db and the Tatoeba sentence bundle, from the GitHub
# release that holds it, into app/assets. CI and the release workflow run it, so that each build ships
# the same data, and none builds content.db again. It needs gh, and GH_TOKEN in a workflow.
#
# tool/publish_data.sh makes the release. A new release of the data changes TAG and the checksums.
set -euo pipefail

TAG=data-2026-12-15
REPO=waksmachi/matsutake

cd "$(dirname "$0")/.."

sha256() {
  if command -v sha256sum >/dev/null; then
    sha256sum "$1" | cut -d ' ' -f 1
  else
    shasum -a 256 "$1" | cut -d ' ' -f 1
  fi
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
gh release download "$TAG" --repo "$REPO" --dir "$work" --pattern '*.gz'

# The SHA-256 of each file, before gzip; the name of its file in the release; and its place.
while read -r hash name destination; do
  gunzip -c "$work/$name.gz" >"$work/$name"
  actual=$(sha256 "$work/$name")
  if [[ $actual != "$hash" ]]; then
    echo "$name of $TAG has the SHA-256 $actual, not $hash" >&2
    exit 1
  fi
  mkdir -p "$(dirname "$destination")"
  mv "$work/$name" "$destination"
  echo "$destination"
done <<'EOF'
d6f6156db6804a7a9fdfa0e223b45f0f33ad84877201fd0ced04be5ecff489e9 content.db assets/content.db
fda3d551fc46936949649f75d1dcdc6f41cbf9449f8aa65988de7682bb5a82de tatoeba.db assets/bundles/tatoeba.db
EOF
