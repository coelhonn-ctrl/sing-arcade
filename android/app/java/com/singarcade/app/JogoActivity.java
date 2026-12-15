package com.singarcade.app;

/**
 * Tela do jogo. Roda num processo separado (":jogo", ver AndroidManifest.xml) com o player em Rust
 * (a mesma libsing.so). Quando o jogo abre, a central sai da memória; quando o jogo fecha, este
 * processo termina inteiro e a central volta. É o "modo leve" do PC, feito pelo próprio Android.
 */
public class JogoActivity extends SingActivity {
}
