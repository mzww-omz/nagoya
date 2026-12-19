#!/usr/bin/env bash
# Clone reference repositories (shallow) into references/ and record revisions.
# Run from anywhere; repositories always land in <repo-root>/references/<name>.
set -u
cd "$(dirname "$0")/.."
mkdir -p references

clone() {
  local url="$1" name="$2"
  if [ -d "references/$name/.git" ]; then
    echo "SKIP $name (already cloned)"
    return 0
  fi
  echo "CLONE $name <- $url"
  if git clone --depth 1 --quiet "$url" "references/$name" 2>"references/$name.err"; then
    rm -f "references/$name.err"
    echo "OK $name $(git -C "references/$name" rev-parse HEAD)"
  else
    echo "FAIL $name (see references/$name.err)"
  fi
}

clone https://github.com/ppy/osu.git osu
clone https://github.com/ppy/osu-web.git osu-web
clone https://github.com/ppy/osu-server-spectator.git osu-server-spectator
clone https://github.com/osuAkatsuki/bancho.py.git bancho.py
clone https://github.com/MaxOhn/rosu-pp.git rosu-pp

echo "ALL DONE"
for d in references/*/; do
  if [ -d "$d/.git" ]; then
    echo "$d $(git -C "$d" rev-parse HEAD)"
  fi
done
