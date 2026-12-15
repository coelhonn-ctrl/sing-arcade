#!/usr/bin/env bash
# Monta os .zip do Windows de uma versão nova a partir dos .zip da versão anterior (que trazem
# runtime do Visual C++, Mesa para VM, arquivos de apoio do PPSSPP/Dolphin e, no completo, os
# núcleos), trocando só o sing-arcade.exe.
# uso: scripts/empacotar-windows.sh <versão> <pasta com os .zip anteriores> <pasta de saída>
#   gera SingArcade-<v>-windows-leve.zip, -completo.zip e -atualizacao.zip (= leve; é o que a
#   central baixa para se atualizar).
set -euo pipefail
V=${1:?versão}; ANT=${2:?pasta com os .zip leve e completo da versão anterior}; OUT=${3:?saída}
RAIZ=$(cd "$(dirname "$0")/.." && pwd)
EXE=$RAIZ/target/x86_64-pc-windows-gnu/release/sing-arcade.exe
[ -f "$EXE" ] || { echo "compile antes: cargo build --release -p sing --target x86_64-pc-windows-gnu"; exit 1; }
mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
mkdir -p "$T/Sing Arcade"; cp "$EXE" "$T/Sing Arcade/sing-arcade.exe"
for tipo in leve completo; do
  base=$(ls "$ANT"/SingArcade-*-windows-$tipo.zip | sort -V | tail -1)
  dest="$OUT/SingArcade-$V-windows-$tipo.zip"
  cp "$base" "$dest"
  ( cd "$T" && zip -q "$dest" "Sing Arcade/sing-arcade.exe" )
  ls -la "$dest"
done
cp "$OUT/SingArcade-$V-windows-leve.zip" "$OUT/SingArcade-$V-windows-atualizacao.zip"
