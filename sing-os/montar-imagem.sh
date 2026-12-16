#!/bin/bash
# Monta a imagem do Sing OS para o R36S e parecidos (RK3326).
#
# Da distro Arch R vem SÓ a camada de baixo, em pacotes públicos já compilados:
# U-Boot, kernel 6.12 + árvores de placa + módulos, driver da GPU (libmali e o módulo mali_kbase),
# glibc, libstdc++, libdrm, ALSA e os núcleos libretro ARM64. Todo o resto é nosso:
# sing-init (PID 1) e sing-arcade (central + jogos), em Rust.
#
# uso: montar-imagem.sh <original|clone> <saida.img> <pasta-com-binarios-aarch64>
#   a pasta precisa ter sing-init e sing-arcade compilados para aarch64.
#   ATUALIZACAO=arquivo.tar também gera o pacote de atualização (KERNEL + SYSTEM com md5) que o
#   initramfs aplica a partir de /storage/.update; é o asset *-singos-atualizacao.tar do Release.
#   VERSAO=x.y.z (padrão: a do Cargo.toml) vai no os-release.
# precisa de: curl zstd tar squashfs-tools dosfstools mtools exfatprogs u-boot-tools fdisk kmod
set -euo pipefail

VARIANTE=${1:?original ou clone}
SAIDA=${2:?arquivo .img de saída}
BIN=${3:?pasta com sing-init e sing-arcade aarch64}
AQUI=$(cd "$(dirname "$0")" && pwd)
VERSAO=${VERSAO:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$AQUI/../Cargo.toml" | head -1)}
TRAB=${TRAB:-$PWD/sing-os-trabalho}
REPO=${REPO:-https://github.com/archr-linux/archr-repo/releases/download/repo-stable}
NUCLEOS=${NUCLEOS:-$AQUI/nucleos-r36s.txt}
TAM_BOOT_MB=${TAM_BOOT_MB:-256}     # partição 1: boot + sistema (squashfs)
TAM_DADOS_MB=${TAM_DADOS_MB:-64}    # partição 2: dados (exFAT); cresce até o fim do cartão no 1º boot

case "$VARIANTE" in original|clone) ;; *) echo "variante: original ou clone"; exit 1 ;; esac
mkdir -p "$TRAB/cache" "$TRAB/pkg"
cd "$TRAB"

# ------------------------------------------------------------ pacotes
[ -s cache/archr.db ] || curl -fsSL -o cache/archr.db "$REPO/archr.db"
rm -rf db && mkdir db && tar xzf cache/archr.db -C db

# nome do arquivo de um pacote pelo nome (pega a versão que está no índice)
arquivo() { local d; d=$(ls -d db/"$1"-[0-9]* db/"$1"-v[0-9]* 2>/dev/null | head -1); [ -n "$d" ] || { echo "pacote $1 não está no índice" >&2; return 1; }; awk '/%FILENAME%/{getline;print}' "$d/desc"; }
pegar() {
  local f; f=$(arquivo "$1") || return 1
  [ -s "cache/$f" ] || { echo "baixando $1"; curl -fsSL -o "cache/$f" "$REPO/$f"; }
  rm -rf "pkg/$1"; mkdir -p "pkg/$1"; tar --zstd -xf "cache/$f" -C "pkg/$1" --exclude=.PKGINFO --exclude=.archr-package --exclude=.BUILDINFO --exclude=.MTREE
}
for p in linux glibc gcc libdrm libmali mali-bifrost-r54p3 alsa-lib exfatprogs busybox u-boot u-boot-legacy; do pegar "$p"; done
# ports (PortMaster): bash, Python, SDL2. Ficam só no disco; nada disso roda até abrir um port.
for p in portmaster bash Python3 SDL2 SDL2_ttf SDL2_image SDL2_mixer libffi openssl zlib bzip2 xz expat sqlite ncurses readline freetype harfbuzz libpng libjpeg-turbo libogg libvorbis flac curl libidn2 nghttp2 dialog; do pegar "$p" || true; done
# Wi-Fi por adaptador USB (o R36S não tem Wi-Fi): iwd + dbus, só sobem quando um adaptador aparece
for p in iwd dbus kernel-firmware wireless-regdb; do pegar "$p" || true; done

KVER=$(ls pkg/linux/usr/lib/kernel-overlays/base/lib/modules)
echo "kernel $KVER"

# ------------------------------------------------------------ sistema (squashfs)
R=$TRAB/raiz; rm -rf "$R"; mkdir -p "$R"
cd "$R"
mkdir -p usr/bin usr/lib usr/sbin usr/share etc dev proc sys run tmp storage flash var
ln -s usr/bin bin; ln -s usr/bin sbin; ln -s usr/lib lib; ln -s usr/lib lib64
install -m755 "$BIN/sing-init" usr/bin/sing-init
install -m755 "$BIN/sing-arcade" usr/bin/sing-arcade
# relativo: o initramfs testa este caminho de fora (/sysroot/...) antes de entrar
mkdir -p usr/lib/systemd && ln -s ../../bin/sing-init usr/lib/systemd/systemd
P=$TRAB/pkg
# glibc: só as bibliotecas de execução
for f in ld-linux-aarch64.so.1 libc.so.6 libm.so.6 libdl.so.2 libpthread.so.0 librt.so.1 libresolv.so.2 libutil.so.1; do cp -a "$P"/glibc/usr/lib/$f usr/lib/ 2>/dev/null || true; done
for f in "$P"/glibc/usr/lib/ld-linux-aarch64.so.1 "$P"/glibc/usr/lib/libc.so.6; do [ -e usr/lib/$(basename "$f") ] || cp -L "$f" usr/lib/; done
# libstdc++ e libgcc_s (núcleos em C++ e o libmali precisam)
cp -a "$P"/gcc/usr/lib/libstdc++.so.6* "$P"/gcc/usr/lib/libgcc_s.so* usr/lib/ 2>/dev/null || true
rm -f usr/lib/*-gdb.py
cp -a "$P"/libdrm/usr/lib/libdrm.so.2* usr/lib/
cp -a "$P"/alsa-lib/usr/lib/libasound.so.2* usr/lib/
mkdir -p usr/share/alsa && cp -a "$P"/alsa-lib/usr/share/alsa/alsa.conf "$P"/alsa-lib/usr/share/alsa/cards "$P"/alsa-lib/usr/share/alsa/pcm usr/share/alsa/ 2>/dev/null || true
# GPU: libmali (EGL, GLES, GBM) em /usr/lib/mali; o sing-init põe no LD_LIBRARY_PATH
mkdir -p usr/lib/mali
cp -a "$P"/libmali/usr/lib/libmali* usr/lib/
cp -a "$P"/libmali/usr/lib/mali/libEGL.so* "$P"/libmali/usr/lib/mali/libGLESv2.so* "$P"/libmali/usr/lib/mali/libgbm.so* usr/lib/mali/
rm -f usr/lib/libmali-hook-injector.a
# exFAT: só o formatador (o sing-init usa no primeiro boot)
cp -a "$P"/exfatprogs/usr/bin/mkfs.exfat usr/bin/ 2>/dev/null || cp -a "$P"/exfatprogs/usr/sbin/mkfs.exfat usr/bin/
# busybox: só para o script de módulos que o initramfs do kernel roda antes de nos entregar o controle
cp -a "$P"/busybox/usr/bin/busybox usr/bin/
ln -sf busybox usr/bin/sh
# módulos: só os úteis (tira rede, firewall, Wi-Fi, câmera/TV nesta primeira versão)
MD=usr/lib/kernel-overlays/base/lib/modules/$KVER
mkdir -p "$MD"
cp -a "$P"/linux/usr/lib/kernel-overlays/base/lib/modules/$KVER/. "$MD"/
cp -a "$P"/mali-bifrost-r54p3/usr/lib/kernel-overlays/base/lib/modules/$KVER/. "$MD"/
# rede: fica só o Wi-Fi USB (e o que ele usa); sai rede cabeada, firewall, câmera/TV
find "$MD"/kernel/net -mindepth 1 -maxdepth 1 ! -name wireless ! -name mac80211 ! -name rfkill ! -name packet ! -name core -exec rm -rf {} +
find "$MD"/kernel/drivers/net -mindepth 1 -maxdepth 1 ! -name wireless -exec rm -rf {} +
rm -rf "$MD"/kernel/drivers/media "$MD"/kernel/sound/usb "$MD"/kernel/sound/core/seq
depmod -b usr/lib/kernel-overlays/base "$KVER"
echo "/usr/lib/kernel-overlays/base/lib/modules" > etc/sing-modulos
# script de módulos esperado pelo initramfs (vazio: o sing-init cuida disso)
printf '#!/bin/sh\nexit 0\n' > usr/sbin/kernel-overlays-setup && chmod 755 usr/sbin/kernel-overlays-setup
# identificação
# NAME sem espaço: o PortMaster usa como CFW_NAME (mod_SingOS.txt)
cat > etc/os-release <<EOF
NAME="SingOS"
ID=singos
PRETTY_NAME="Sing OS (R36S)"
VERSION_ID=$VERSAO
VERSION="$VERSAO"
EOF
# ------------------------------------------------------------ ports
# os ports esperam /roms/ports (como ArkOS/ROCKNIX/Arch R); aqui é a pasta roms do cartão
ln -s storage/roms roms
# ferramentas de linha de comando que os scripts dos ports usam (sed, awk, grep, find, ps, mount...)
for p in coreutils findutils gawk grep sed procps-ng util-linux gzip diffutils kmod; do
  (cd "$TRAB" && pegar "$p") >/dev/null || { echo "faltou o pacote $p"; continue; }
  for b in "$P"/$p/usr/bin/* "$P"/$p/usr/sbin/*; do if [ -e "$b" ] && [ ! -e "usr/bin/$(basename "$b")" ]; then cp -a "$b" usr/bin/; fi; done
  cp -a "$P"/$p/usr/lib/lib*.so* usr/lib/ 2>/dev/null || true
done
rm -f usr/bin/*-config
# links que a extração guardou como arquivo com o destino escrito (ex.: modprobe -> ../bin/kmod)
for f in usr/bin/*; do
  [ -f "$f" ] && [ ! -L "$f" ] && [ "$(stat -c%s "$f")" -lt 100 ] || continue
  t=$(head -c 99 "$f"); case "$t" in "#!"*|*" "*) continue ;; */*) if [ -e "usr/bin/$(basename "$t")" ]; then ln -sf "$(basename "$t")" "$f"; fi ;; esac
done
# o resto que faltar vem do busybox do Arch R (unzip, tar, udhcpc, ...)
for a in $(qemu-aarch64-static -L "$R" usr/bin/busybox --list); do [ -e usr/bin/$a ] || [ -L usr/bin/$a ] || ln -s busybox usr/bin/$a; done
ls usr/bin | wc -l
cp -a "$P"/bash/usr/bin/bash usr/bin/
cp -a "$P"/Python3/usr/bin/python3* usr/bin/ 2>/dev/null; ln -sf python3 usr/bin/python
cp -a "$P"/Python3/usr/lib/libpython3*.so.* usr/lib/
mkdir -p usr/lib/python3.13 && cp -a "$P"/Python3/usr/lib/python3.13/. usr/lib/python3.13/
rm -rf usr/lib/python3.13/config-* usr/lib/python3.13/test usr/lib/python3.13/idlelib usr/lib/python3.13/tkinter \
       usr/lib/python3.13/ensurepip usr/lib/python3.13/pydoc_data usr/lib/python3.13/turtledemo usr/lib/python3.13/lib2to3 \
       usr/lib/python3.13/site-packages/pip* usr/lib/python3.13/unittest/test
for p in SDL2 SDL2_ttf SDL2_image SDL2_mixer; do cp -a "$P"/$p/usr/lib/lib${p}*.so* usr/lib/ 2>/dev/null; done
rm -f usr/lib/libSDL2*.a usr/lib/libSDL2_test*
# PortMaster: o pacote do Arch R traz o .zip oficial; abrimos no cartão na primeira vez (sing-portmaster)
mkdir -p usr/share/sing
cp "$P"/portmaster/usr/config/PortMaster/release/PortMaster.zip usr/share/sing/PortMaster.zip
install -m755 "$AQUI/ports/sing-portmaster" usr/share/sing/PortMaster.sh
install -m644 "$AQUI/ports/mod_SingOS.txt" usr/share/sing/mod_SingOS.txt
# ------------------------------------------------------------ lojas da comunidade (feitas para dArkOS/ArkOS)
# R36S Store, R36S PORT HUB, R36SPORTSBR STORE e parecidas esperam os caminhos e programas do dArkOS:
# /roms/ports, /roms/tools = /opt/system/Tools, /home/ark, /opt/inttools (gptokeyb), sudo, curl/wget, dialog.
cp -a "$P"/curl/usr/bin/curl usr/bin/ 2>/dev/null && cp -a "$P"/curl/usr/lib/libcurl.so* usr/lib/
cp -a "$P"/dialog/usr/bin/dialog usr/bin/ 2>/dev/null
mkdir -p opt/system home opt/inttools
ln -s /roms/tools opt/system/Tools
ln -s /storage/.sing/home home/ark
ln -s /roms/ports/PortMaster/gptokeyb opt/inttools/gptokeyb
ln -s /roms/ports/PortMaster/gamecontrollerdb.txt opt/inttools/gamecontrollerdb.txt
install -m644 "$AQUI/ports/keys.gptk" opt/inttools/keys.gptk
install -m644 "$AQUI/ports/noshadows.dialogrc" opt/inttools/noshadows.dialogrc
install -m755 "$AQUI/ports/sudo" usr/bin/sudo
# ------------------------------------------------------------ Wi-Fi (adaptador USB)
cp -a "$P"/iwd/usr/lib/iwd/iwd usr/bin/ 2>/dev/null || cp -a "$(find "$P"/iwd -name iwd -type f -perm -u+x | head -1)" usr/bin/iwd
cp -a "$P"/dbus/usr/bin/dbus-daemon usr/bin/ 2>/dev/null
cp -a "$P"/dbus/usr/lib/libdbus-1.so* usr/lib/ 2>/dev/null
mkdir -p usr/share/dbus-1 etc/dbus-1 && cp -a "$P"/dbus/usr/share/dbus-1/system.conf usr/share/dbus-1/ 2>/dev/null
[ -d "$P"/iwd/usr/share/dbus-1 ] && cp -a "$P"/iwd/usr/share/dbus-1/. usr/share/dbus-1/
[ -d "$P"/iwd/etc/dbus-1 ] && cp -a "$P"/iwd/etc/dbus-1/. usr/share/dbus-1/
# firmware dos adaptadores Wi-Fi USB (a seleção do Arch R) e o regulatório
mkdir -p usr/lib/firmware
FW=$(find "$P"/kernel-firmware -type d -name firmware | head -1)
cp -a "$FW"/. usr/lib/firmware/
rm -rf usr/lib/firmware/rtl_nic usr/lib/firmware/rtl_bt usr/lib/firmware/arm usr/lib/firmware/ath3k-1.fw
cp -a "$(dirname "$(find "$P"/wireless-regdb -name regulatory.db | head -1)")"/regulatory.db* usr/lib/firmware/ || true
# main.conf do Arch R (ajustado para os adaptadores USB do R36S), com DNS por resolvconf
mkdir -p etc/iwd && sed 's/^NameResolvingService=.*/NameResolvingService=resolvconf/' "$P"/iwd/etc/iwd/main.conf > etc/iwd/main.conf
# o iwd entrega o DNS para "resolvconf": aqui só escreve /run/resolv.conf
printf '#!/bin/sh\ncase "$1" in -a) cat > /run/resolv.conf ;; -d) : > /run/resolv.conf ;; esac\n' > usr/bin/resolvconf && chmod 755 usr/bin/resolvconf
# modprobe (busybox) acha os módulos em /lib/modules
ln -s kernel-overlays/base/lib/modules usr/lib/modules
# arquivos de rede no /run (o sistema é só leitura)
ln -sf ../run/resolv.conf etc/resolv.conf
mkdir -p var/lib && ln -s ../../run/iwd var/lib/iwd
printf 'root:x:0:0:root:/storage:/bin/sh\ndbus:x:81:81::/:/bin/false\nmessagebus:x:81:81::/:/bin/false\n' > etc/passwd
printf 'root:x:0:\ndbus:x:81:\nmessagebus:x:81:\n' > etc/group
# certificados para HTTPS (PortMaster usa o do Python/requests; curl/wget dos ports usam este)
# (lista pública da Mozilla, a mesma das distros)
mkdir -p etc/ssl/certs && cp /etc/ssl/certs/ca-certificates.crt etc/ssl/cert.pem && ln -s ../cert.pem etc/ssl/certs/ca-certificates.crt
# núcleos libretro (lista em nucleos-r36s.txt: pacote do Arch R)
mkdir -p usr/lib/sing/nucleos
while read -r n; do
  n=${n%%#*}; n=$(echo $n); [ -z "$n" ] && continue
  if (cd "$TRAB" && pegar "$n") >/dev/null; then
    find "$P/$n" -name "*_libretro.so" -exec cp {} usr/lib/sing/nucleos/ \;
  else echo "núcleo não encontrado: $n"; fi
done < "$NUCLEOS"
rm -f usr/lib/sing/nucleos/*32_libretro.so
# nomes do buildbot (que a Sing usa) para os núcleos Beetle
for f in usr/lib/sing/nucleos/beetle_*_libretro.so; do [ -e "$f" ] && mv "$f" "${f/beetle_/mednafen_}"; done
# o que os núcleos precisam além do que já está aqui
faltando() { for f in usr/lib/sing/nucleos/*.so usr/lib/mali/*.so* usr/bin/sing-arcade usr/bin/bash usr/bin/python3* usr/bin/iwd usr/bin/dbus-daemon usr/bin/* usr/lib/libSDL2*.so* usr/lib/libpython3*.so* usr/lib/python3.13/lib-dynload/*.so usr/lib/*.so*; do readelf -d "$f" 2>/dev/null | sed -n 's/.*Shared library: \[\(.*\)\]/\1/p'; done | sort -u | while read -r l; do [ -e usr/lib/$l ] || [ -e usr/lib/mali/$l ] || echo "$l"; done; }
for volta in 1 2 3 4; do
for l in $(faltando); do
  achou=$(find "$TRAB/pkg" -name "$l" \( -type f -o -type l \) | head -1)
  if [ -n "$achou" ]; then cp -aL "$achou" usr/lib/; else
    # procura o pacote que tem a biblioteca no índice de arquivos não existe aqui: tenta nomes comuns
    for cand in wayland zlib libpng libzip bzip2 xz zstd libvorbis libogg flac libjpeg-turbo openssl expat lz4 libglvnd libffi sqlite ncurses readline freetype harfbuzz libwebp libtiff opusfile opus mpg123 libmodplug libxmp wavpack libsndfile glib2 graphite pcre2 brotli ell libgcrypt libgpg-error libcap util-linux systemd acl attr gmp mpfr libxcrypt pcre2 procps-ng kmod; do
      (cd "$TRAB" && pegar "$cand") >/dev/null 2>&1 || continue
      achou=$(find "$TRAB/pkg/$cand" -name "$l" | head -1); [ -n "$achou" ] && { cp -aL "$achou" usr/lib/; break; }
    done
    [ -e usr/lib/$l ] || echo "AVISO: ninguém fornece $l"
  fi
done
done
cd "$TRAB"
du -sh "$R"
rm -f SYSTEM && mksquashfs "$R" SYSTEM -comp zstd -Xcompression-level 19 -b 256K -all-root -noappend -quiet
ls -la SYSTEM

# ------------------------------------------------------------ partição de boot (FAT32)
B=$TRAB/boot; rm -rf "$B"; mkdir -p "$B/extlinux" "$B/dtbs" "$B/overlays"
cp "$P"/linux/usr/share/bootloader/Image "$B/KERNEL"
cp "$P"/linux/usr/share/bootloader/device_trees/rk3326-*.dtb "$B/dtbs/"
cp SYSTEM "$B/SYSTEM"
# boot.scr do Arch R (escolhe a árvore da placa pelo ADC), com os nossos nomes de partição
UBD="$P/u-boot/usr/share/bootloader"
dumpimage -T script -p 0 -o boot.ini.raw "$UBD/${VARIANTE}_boot.scr" >/dev/null
# o conteúdo começa com a tabela de tamanhos (8 bytes); o do original ainda vem em gzip
if gzip -t boot.ini.raw 2>/dev/null; then gzip -dc boot.ini.raw > boot.ini.txt; else tail -c +9 boot.ini.raw > boot.ini.txt; fi
if gzip -t boot.ini.txt 2>/dev/null; then gzip -dc boot.ini.txt > boot.ini; else tr -d "\000" < boot.ini.txt > boot.ini; fi
grep -aq "sysboot" boot.ini || { echo "boot.scr do Arch R ilegível"; exit 1; }
sed -i -e 's/LABEL=ARCHR_ROOT/LABEL=SING_SISTEMA/g' -e 's/LABEL=STORAGE/LABEL=SING_DADOS/g' -e 's/LABEL=ARCHR/LABEL=SING/g' boot.ini
mkimage -A arm64 -O linux -T script -C none -d boot.ini "$B/boot.scr" >/dev/null
# extlinux: sem root= (o initramfs monta /flash/SYSTEM), sem opções de systemd
APPEND='boot=LABEL=SING disk=LABEL=SING_DADOS quiet console=tty3 loglevel=0 vt.global_cursor_default=0 consoleblank=0 mitigations=off audit=0 nowatchdog threadirqs zswap.enabled=0 loop.max_loop=4 uboot.hwid_adc=${hwid_adc}'
for f in "$UBD"/extlinux/extlinux.conf*; do
  sed -e "s|^  APPEND .*|  APPEND $APPEND|" -e 's/^LABEL ArchR/LABEL SingOS/' "$f" > "$B/extlinux/$(basename "$f")"
done
cp "$UBD"/extlinux/README.txt "$B/extlinux/" 2>/dev/null || true
cat > "$B/overlays/LEIA-ME.txt" <<'EOF'
Coloque aqui o arquivo mipi-panel.dtbo da tela da sua placa.
Gere em https://arch-r.io/overlay-generator/ (escolha a placa ou envie o .dtb do cartão original).
EOF
cp "$AQUI/LEIA-ME-cartao.txt" "$B/LEIA-ME.txt" 2>/dev/null || true

# ------------------------------------------------------------ imagem
rm -f "$SAIDA"
TOTAL=$((16 + TAM_BOOT_MB + TAM_DADOS_MB + 1))
truncate -s ${TOTAL}M "$SAIDA"
sfdisk -q "$SAIDA" <<EOF
label: dos
start=16MiB, size=${TAM_BOOT_MB}MiB, type=c, bootable
start=$((16 + TAM_BOOT_MB))MiB, size=${TAM_DADOS_MB}MiB, type=7
EOF
# U-Boot no começo do cartão (setor 64)
case "$VARIANTE" in
  original) UB=$(find "$P/u-boot-legacy" -name "original_uboot.bin" | head -1) ;;
  clone) UB="$P/u-boot/usr/share/bootloader/clone_uboot.bin" ;;
esac
[ -n "$UB" ] || { echo "U-Boot não encontrado para $VARIANTE"; exit 1; }
dd if="$UB" of="$SAIDA" bs=512 seek=64 conv=notrunc status=none
# partição 1
rm -f boot.fat && truncate -s ${TAM_BOOT_MB}M boot.fat
mkfs.vfat -F 32 -n SING boot.fat >/dev/null
MTOOLS_SKIP_CHECK=1 mcopy -s -i boot.fat "$B"/* ::
dd if=boot.fat of="$SAIDA" bs=1M seek=16 conv=notrunc status=none
# partição 2 (dados)
rm -f dados.img && truncate -s ${TAM_DADOS_MB}M dados.img
mkfs.exfat -L SING_DADOS dados.img >/dev/null
dd if=dados.img of="$SAIDA" bs=1M seek=$((16 + TAM_BOOT_MB)) conv=notrunc status=none
rm -f boot.fat dados.img
ls -la "$SAIDA"
echo "pronto: $SAIDA"
# pacote de atualização: o mesmo KERNEL/SYSTEM, no formato que o initramfs do Arch R aceita
# (<pasta>/target/{KERNEL,SYSTEM}{,.md5}); igual para original e clone (u-boot e dtbs não mudam)
if [ -n "${ATUALIZACAO:-}" ]; then
  U=$TRAB/atualizacao; rm -rf "$U"; mkdir -p "$U/SingOS-$VERSAO/target"
  cp "$B/KERNEL" "$B/SYSTEM" "$U/SingOS-$VERSAO/target/"
  ( cd "$U/SingOS-$VERSAO" && for f in KERNEL SYSTEM; do echo "$(md5sum < target/$f | cut -d' ' -f1)  target/$f" > target/$f.md5; done )
  tar -C "$U" -cf "$ATUALIZACAO" "SingOS-$VERSAO"
  rm -rf "$U"
  ls -la "$ATUALIZACAO"
fi
