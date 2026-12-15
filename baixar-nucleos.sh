#!/bin/sh
# Baixa os núcleos libretro oficiais (buildbot.libretro.com) que vão embutidos.
# uso: baixar-nucleos.sh windows|android <pasta-destino>
set -e
cd "$(dirname "$0")"
case "$1" in
  windows) LISTA=nucleos-windows.txt; URL=https://buildbot.libretro.com/nightly/windows/x86_64/latest; EXT=dll ;;
  android) LISTA=nucleos-android.txt; URL=https://buildbot.libretro.com/nightly/android/latest/arm64-v8a; EXT=so ;;
  *) echo "uso: $0 windows|android <pasta>"; exit 1 ;;
esac
mkdir -p "$2"; T=$(mktemp -d)
while read -r c; do
  [ -z "$c" ] && continue
  curl -fsSL -o "$T/$c.zip" "$URL/${c}_libretro.$EXT.zip" && unzip -q -o "$T/$c.zip" -d "$2" || echo "faltou: $c"
done < "$LISTA"
rm -rf "$T"
