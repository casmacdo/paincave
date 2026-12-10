#!/usr/bin/env bash
set -euo pipefail
umask 077

case "$(uname -sm):$(getconf LONG_BIT)" in
  'Linux aarch64:64') target=aarch64-unknown-linux-gnu ;;
  'Linux armv7l:32'|'Linux aarch64:32') target=armv7-unknown-linux-gnueabihf ;;
  *) echo 'Unsupported Raspberry Pi platform.' >&2; exit 1 ;;
esac

repo=casmacdo/paincave
archive="trainer-bridge-$target.tar.gz"
state_dir="${XDG_STATE_HOME:-$HOME/.local/state}/paincave"
installed="$state_dir/installed-bridge-release"
mkdir -p "$state_dir"
exec 9>"$state_dir/bridge-update.lock"
flock -n 9 || exit 0
stage=$(mktemp -d "$state_dir/update.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT

download() { curl -fsSL --proto '=https' --retry 2 --max-time 120 -o "$2" "$1"; }
download "https://api.github.com/repos/$repo/releases?per_page=100" "$stage/releases.json"
tag=$(python3 - "$stage/releases.json" "$archive" <<'PY'
import json
import re
import sys

path, archive = sys.argv[1:]
with open(path) as response:
    releases = json.load(response)
tags = []
for release in releases:
    if release['draft'] or release['prerelease']:
        continue
    tag = release['tag_name']
    match = re.fullmatch(r'bridge-([0-9]+)-([0-9]+)', tag)
    if match and {archive, archive + '.sha256'} <= {a['name'] for a in release['assets']}:
        tags.append((tuple(map(int, match.groups())), tag))
if tags:
    print(max(tags)[1])
PY
)
if [[ -z $tag ]]; then
  echo "No published bridge package for $target yet." >&2
  exit 1
fi
if [[ -f $installed && $(<"$installed") == "$tag" && -x $HOME/.local/bin/trainer-bridge ]]; then
  exit 0
fi

asset_url="https://github.com/$repo/releases/download/$tag/$archive"
download "$asset_url.sha256" "$stage/$archive.sha256"
download "$asset_url" "$stage/$archive"
read -r digest published_name < "$stage/$archive.sha256"
if [[ ! $digest =~ ^[a-f0-9]{64}$ || $published_name != "$archive" ]]; then
  echo "Invalid checksum for $tag." >&2
  exit 1
fi
printf '%s  %s\n' "$digest" "$stage/$archive" | sha256sum --check --status
gzip -dc "$stage/$archive" > "$stage/payload.tar"
tar -xOf "$stage/payload.tar" activate-basement.sh > "$stage/activate-basement.sh"
if sh "$stage/activate-basement.sh" < "$stage/payload.tar"; then
  printf '%s\n' "$tag" > "$stage/installed"
  mv -f "$stage/installed" "$installed"
  echo "Installed bridge release $tag."
else
  status=$?
  if (( status == 75 )); then
    echo 'Bridge update deferred until the next timer check.'
    exit 0
  fi
  exit "$status"
fi
