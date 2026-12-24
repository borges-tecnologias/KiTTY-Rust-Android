#!/usr/bin/env bash
# Compila e gera o APK do Android (arm64, o dos celulares). Com --instalar, põe no celular ligado pelo USB.
# Usa só as ferramentas do SDK, sem Gradle.
set -euo pipefail
cd "$(dirname "$0")"

SDK="${ANDROID_HOME:-$HOME/Android/Sdk}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* | sort -V | tail -1)}"
BT="$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)"
JAR="$(ls -d "$SDK"/platforms/android-*/android.jar | sort -V | tail -1)"
if [ -z "${JAVA_HOME:-}" ]; then
    JAVA_HOME="$(ls -d "$HOME"/Android/toolchains/jdk-* "$HOME"/.jdks/* /usr/lib/jvm/* 2>/dev/null | head -1 || true)"
fi
export JAVA_HOME PATH="$JAVA_HOME/bin:$PATH"

MIN=33
# Alvo 36: a partir do 37 o Android pede uma permissão extra para acessar a rede local.
ALVO=36
VERSAO="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
# Cresce sozinho a cada pacote, para uma versão nova sempre instalar por cima.
CODIGO="$(( $(date +%s) / 60 ))"
ALVO_CARGO="${CARGO_TARGET_DIR:-target}"

# KITTY_ARCH=x86_64 gera um pacote para o emulador.
ARCH="${KITTY_ARCH:-aarch64}"
case "$ARCH" in
    aarch64) ABI=arm64-v8a ;;
    x86_64) ABI=x86_64 ;;
    *) echo "Arquitetura desconhecida: $ARCH" >&2; exit 1 ;;
esac
SAIDA="kitty-rust_${VERSAO}_${ABI%%-*}.apk"

T="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
LIGADOR="$T/$ARCH-linux-android$MIN-clang"
export "CC_${ARCH}_linux_android=$LIGADOR" "AR_${ARCH}_linux_android=$T/llvm-ar"
export "CARGO_TARGET_${ARCH^^}_LINUX_ANDROID_LINKER=$LIGADOR"
cargo rustc --release --lib --crate-type cdylib --target "$ARCH-linux-android"

W="$(mktemp -d)"
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/lib/$ABI" "$W/gen" "$W/classes"
cp "$ALVO_CARGO/$ARCH-linux-android/release/libkitty.so" "$W/lib/$ABI/"

"$BT/aapt2" compile --dir android/res -o "$W/res.zip"
"$BT/aapt2" link -o "$W/app.apk" -I "$JAR" --manifest android/AndroidManifest.xml --java "$W/gen" \
    --min-sdk-version $MIN --target-sdk-version $ALVO --version-code "$CODIGO" --version-name "$VERSAO" "$W/res.zip"
javac -nowarn -Xlint:-options --release 17 -encoding UTF-8 -cp "$JAR:$(ls android/libs/*.jar)" -d "$W/classes" \
    $(find android/java "$W/gen" -name '*.java')
"$BT/d8" --release --min-api $MIN --lib "$JAR" --output "$W" $(find "$W/classes" -name '*.class') android/libs/*.jar
(cd "$W" && zip -q app.apk classes.dex && zip -q -0 app.apk lib/$ABI/libkitty.so)
"$BT/zipalign" -f -P 16 4 "$W/app.apk" "$W/alinhado.apk"

# A assinatura precisa ser sempre a mesma: com outra, só desinstalando, e aí as senhas se perdem.
CHAVE="${KITTY_KEYSTORE:-$HOME/.android/debug.keystore}"
if [ ! -f "$CHAVE" ]; then
    mkdir -p "$(dirname "$CHAVE")"
    keytool -genkeypair -keystore "$CHAVE" -storepass android -keypass android -alias androiddebugkey \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
fi
"$BT/apksigner" sign --ks "$CHAVE" --ks-pass "pass:${KITTY_KEYSTORE_PASS:-android}" --out "$SAIDA" "$W/alinhado.apk"
rm -f "$SAIDA.idsig"
echo "Pronto: $SAIDA"

if [ "${1:-}" = "--instalar" ]; then
    "$SDK/platform-tools/adb" install -r "$SAIDA"
fi
