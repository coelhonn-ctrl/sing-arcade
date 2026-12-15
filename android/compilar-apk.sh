#!/usr/bin/env bash
# Sing Arcade v4 · gera o APK do Android sem Gradle (Rust + NDK + aapt2 + d8 + apksigner).
# Uso: android/compilar-apk.sh [pasta-com-nucleos *_libretro_android.so]
# Precisa: rustup target add aarch64-linux-android, NDK r28c, build-tools, platform android-34+, JDK 17.
set -euo pipefail
cd "$(dirname "$0")"
RAIZ=$PWD
SDK=${SDK:-/opt/android-sdk}
BT=${BT:-$(ls -d "$SDK"/build-tools/* | tail -1)}
PLAT=${PLAT:-$(ls -d "$SDK"/platforms/android-* | tail -1)}
NUCLEOS=${1:-$RAIZ/nucleos}
OUT=$RAIZ/saida
OBJ=$OUT/obj
rm -rf "$OUT"; mkdir -p "$OBJ/lib/arm64-v8a" "$OBJ/classes"

echo "» libsing.so (central e jogo, Rust)"
( cd .. && cargo build --release -p sing --lib --target aarch64-linux-android )
cp ../target/aarch64-linux-android/release/libsing.so "$OBJ/lib/arm64-v8a/"

# núcleos embutidos: o Android só instala .so cujo nome começa com "lib"
if [ -d "$NUCLEOS" ]; then
  for f in "$NUCLEOS"/*_libretro_android.so; do
    [ -e "$f" ] || continue
    cp "$f" "$OBJ/lib/arm64-v8a/lib$(basename "$f")"
  done
fi

echo "» Java (ponte fina)"
javac -nowarn -source 11 -target 11 -Xlint:-options -cp "$PLAT/android.jar" -d "$OBJ/classes" app/java/com/singarcade/app/*.java
"$BT/d8" --release --min-api 26 --lib "$PLAT/android.jar" --output "$OBJ" $(find "$OBJ/classes" -name '*.class')

echo "» pacote"
"$BT/aapt2" compile --dir app/res -o "$OBJ/res.zip"
"$BT/aapt2" link -o "$OBJ/base.apk" -I "$PLAT/android.jar" --manifest app/AndroidManifest.xml \
  --min-sdk-version 26 --target-sdk-version 34 "$OBJ/res.zip"
( cd "$OBJ" && zip -q -r base.apk classes.dex lib )
"$BT/zipalign" -P 16 -f 4 "$OBJ/base.apk" "$OBJ/alinhado.apk"

# mesma chave das versões 0.1.x: instala por cima sem perder biblioteca, saves e capas
# A chave e a senha ficam fora do repositório: CHAVE=caminho/da/chave.jks SING_CHAVE_SENHA=... (senha da chave)
CHAVE=${CHAVE:?defina CHAVE=caminho da chave-pessoal.jks}
: "${SING_CHAVE_SENHA:?defina SING_CHAVE_SENHA com a senha da chave}"
"$BT/apksigner" sign --ks "$CHAVE" --ks-pass env:SING_CHAVE_SENHA --key-pass env:SING_CHAVE_SENHA \
  --out "$OUT/SingArcade.apk" "$OBJ/alinhado.apk"
"$BT/apksigner" verify "$OUT/SingArcade.apk"
ls -la "$OUT/SingArcade.apk" "$OBJ/lib/arm64-v8a/libsing.so"
