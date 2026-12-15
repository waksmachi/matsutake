#!/usr/bin/env bash
# Makes the GitHub release of the data that the app ships, from content.db and the Tatoeba sentence
# bundle in app/assets, for tool/fetch_data.sh. It prints the SHA-256 of each file; a new release of
# the data puts its tag and those checksums in fetch_data.sh.
#
#   app/tool/publish_data.sh data-2026-12-15
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 <tag>" >&2
  exit 2
fi
tag=$1
files=(assets/content.db assets/bundles/tatoeba.db)

cd "$(dirname "$0")/.."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for file in "${files[@]}"; do
  gzip -9 -c "$file" >"$work/$(basename "$file").gz"
done

# The data is no release of the app, so it is never the latest release.
gh release create "$tag" "$work"/*.gz \
  --repo waksmachi/matsutake \
  --title "Data $tag" \
  --latest=false \
  --notes "The data that the builds of the app ship: content.db, and the sentence bundle of \
Tatoeba (https://tatoeba.org, CC BY 2.0 FR). app/tool/fetch_data.sh downloads it."

for file in "${files[@]}"; do
  shasum -a 256 "$file"
done
