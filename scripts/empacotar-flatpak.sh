#!/bin/sh
# Gera o Sing Arcade em Flatpak: saida/SingArcade-<versão>-linux.flatpak
# uso: scripts/empacotar-flatpak.sh [pasta-de-saída]
# Precisa: flatpak e flatpak-builder (apt install flatpak flatpak-builder), curl, unzip e internet.
# Instalar o resultado: flatpak install --user SingArcade-<versão>-linux.flatpak (ou dois cliques).
set -e
cd "$(dirname "$0")/.."
RAIZ=$(pwd)
SAIDA=$(realpath -m "${1:-saida}")
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
ID=io.github.coelhonn_ctrl.SingArcade
F=flatpak

# runtime e SDK (uma vez só)
flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak --user install -y --noninteractive flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08 org.freedesktop.Sdk.Extension.rust-stable//25.08

# núcleos e arquivos de apoio (refaz só se faltar)
if [ ! -d $F/extras/nucleos ] || [ -z "$(ls $F/extras/nucleos)" ]; then
  mkdir -p $F/extras/nucleos
  sh baixar-nucleos.sh linux $F/extras/nucleos
fi
if [ ! -d $F/extras/sistema ]; then
  mkdir -p $F/extras/sistema; T=$(mktemp -d)
  for z in PPSSPP Dolphin; do
    curl -fsSL -o "$T/$z.zip" "https://buildbot.libretro.com/assets/system/$z.zip" && unzip -q -o "$T/$z.zip" -d $F/extras/sistema || echo "faltou: $z"
  done
  rm -rf "$T"
fi
echo "núcleos: $(ls $F/extras/nucleos | wc -l)"

flatpak-builder --user --force-clean --disable-rofiles-fuse --repo=$F/repo --default-branch=stable $F/build $F/$ID.yml
mkdir -p "$SAIDA"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo $F/repo "$SAIDA/SingArcade-$V-linux.flatpak" $ID stable
ls -lh "$SAIDA/SingArcade-$V-linux.flatpak"
