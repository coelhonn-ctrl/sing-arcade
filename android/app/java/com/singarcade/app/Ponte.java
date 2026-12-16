package com.singarcade.app;

import android.app.Activity;
import android.app.ActivityManager;
import android.app.ApplicationExitInfo;
import android.content.Context;
import android.hardware.input.InputManager;
import android.os.Handler;
import android.os.Looper;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.provider.DocumentsContract;
import android.provider.Settings;
import android.view.DisplayCutout;
import android.view.HapticFeedbackConstants;
import android.view.InputDevice;
import android.view.View;
import android.view.WindowInsets;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;

/**
 * Ponte entre o código C e o Android. Só funções pequenas e sem estado de interface:
 * rede, imagens, permissões, troca entre a central e o jogo. Chamadas pelo C via JNI.
 */
public final class Ponte {
    private static volatile Activity atividade;

    private Ponte() {}

    static void registrar(Activity a) { atividade = a; }

    // ---------- pastas ----------
    @SuppressWarnings("deprecation")
    public static String dirExterno() {
        return Environment.getExternalStorageDirectory().getAbsolutePath();
    }

    public static String dirNativo(Activity a) { return a.getApplicationInfo().nativeLibraryDir; }

    public static boolean temAcesso(Activity a) {
        if (Build.VERSION.SDK_INT >= 30) return Environment.isExternalStorageManager();
        return a.checkSelfPermission(android.Manifest.permission.READ_EXTERNAL_STORAGE)
                == android.content.pm.PackageManager.PERMISSION_GRANTED;
    }

    public static void pedirAcesso(final Activity a) {
        a.runOnUiThread(() -> {
            try {
                if (Build.VERSION.SDK_INT >= 30) {
                    Intent i = new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                            Uri.parse("package:" + a.getPackageName()));
                    a.startActivity(i);
                } else {
                    a.requestPermissions(new String[] {
                            android.Manifest.permission.READ_EXTERNAL_STORAGE,
                            android.Manifest.permission.WRITE_EXTERNAL_STORAGE }, 7);
                }
            } catch (Exception e) {
                try { a.startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION)); } catch (Exception ignored) {}
            }
        });
    }

    public static void escolherPasta(final Activity a) {
        a.runOnUiThread(() -> {
            try {
                Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                a.startActivityForResult(i, SingActivity.PEDIDO_PASTA);
            } catch (Exception e) {
                SingActivity.pastaEscolhida = null;
                SingActivity.pastaPendente = true;
            }
        });
    }

    /** Devolve "" se a pessoa cancelou, o caminho se escolheu, ou null se ainda não respondeu. */
    public static String pegarPasta() {
        if (!SingActivity.pastaPendente) return null;
        SingActivity.pastaPendente = false;
        String p = SingActivity.pastaEscolhida;
        return p == null ? "" : p;
    }

    // ---------- conta do RetroAchievements ----------
    static volatile String loginResposta = null;

    public static void pedirLogin(final Activity a) {
        a.runOnUiThread(() -> {
            try {
                android.widget.LinearLayout box = new android.widget.LinearLayout(a);
                box.setOrientation(android.widget.LinearLayout.VERTICAL);
                int pad = (int) (20 * a.getResources().getDisplayMetrics().density);
                box.setPadding(pad, pad / 2, pad, 0);
                final android.widget.EditText u = new android.widget.EditText(a);
                u.setHint("Usuário");
                u.setSingleLine(true);
                final android.widget.EditText p = new android.widget.EditText(a);
                p.setHint("Senha");
                p.setSingleLine(true);
                p.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD);
                box.addView(u);
                box.addView(p);
                new android.app.AlertDialog.Builder(a, android.R.style.Theme_DeviceDefault_Dialog_Alert)
                    .setTitle("RetroAchievements")
                    .setMessage("Entre na sua conta. Só o token fica guardado, nunca a senha.")
                    .setView(box)
                    .setPositiveButton("Entrar", (d, w) -> loginResposta = u.getText().toString().trim() + "\t" + p.getText().toString())
                    .setNegativeButton("Cancelar", (d, w) -> loginResposta = "")
                    .setOnCancelListener(d -> loginResposta = "")
                    .show();
            } catch (Exception e) {
                loginResposta = "";
            }
        });
    }

    static volatile String textoResposta = null;

    public static void pedirTexto(final Activity a, final String titulo, final String inicial) {
        a.runOnUiThread(() -> {
            try {
                final android.widget.EditText e = new android.widget.EditText(a);
                e.setSingleLine(true);
                e.setText(inicial);
                e.setSelection(e.getText().length());
                android.widget.FrameLayout box = new android.widget.FrameLayout(a);
                int pad = (int) (20 * a.getResources().getDisplayMetrics().density);
                box.setPadding(pad, pad / 2, pad, 0);
                box.addView(e);
                new android.app.AlertDialog.Builder(a, android.R.style.Theme_DeviceDefault_Dialog_Alert)
                    .setTitle(titulo)
                    .setView(box)
                    .setPositiveButton("OK", (d, w) -> textoResposta = e.getText().toString())
                    .setNegativeButton("Cancelar", (d, w) -> textoResposta = "")
                    .setOnCancelListener(d -> textoResposta = "")
                    .show();
            } catch (Exception ex) {
                textoResposta = "";
            }
        });
    }

    /**
     * Como o processo do jogo (":jogo") terminou da última vez, depois de "desde" (ms).
     * "quando\tmotivo\tstatus\tpssKB\trssKB\timportância\tdescrição", ou null. Android 11+.
     */
    public static String ultimaSaida(Activity a, long desde) {
        if (Build.VERSION.SDK_INT < 30) return null;
        try {
            ActivityManager am = (ActivityManager) a.getSystemService(Context.ACTIVITY_SERVICE);
            StringBuilder sb = new StringBuilder();
            for (ApplicationExitInfo e : am.getHistoricalProcessExitReasons(null, 0, 16)) {
                if (e.getTimestamp() <= desde) continue;
                String pn = e.getProcessName();
                if (pn == null || !pn.endsWith(":jogo")) continue;
                String d = e.getDescription() == null ? "" : e.getDescription().replace('\t', ' ').replace('\n', ' ');
                sb.append(e.getTimestamp()).append('\t').append(e.getReason()).append('\t').append(e.getStatus()).append('\t').append(e.getPss())
                  .append('\t').append(e.getRss()).append('\t').append(e.getImportance()).append('\t').append(d).append('\n');
            }
            return sb.length() == 0 ? null : sb.toString();
        } catch (Throwable t) { }
        return null;
    }

    public static String pegarTexto() {
        String r = textoResposta;
        if (r != null) textoResposta = null;
        return r;
    }

    /** null enquanto a pessoa não respondeu; "" se cancelou; "usuário\tsenha" se respondeu. */
    public static String pegarLogin() {
        String r = loginResposta;
        if (r != null) loginResposta = null;
        return r;
    }

    /** content://…/tree/primary%3AROMs -> /storage/emulated/0/ROMs (com acesso a todos os arquivos dá para ler direto). */
    static String caminhoDaArvore(Uri uri) {
        try {
            String id = DocumentsContract.getTreeDocumentId(uri);
            int c = id.indexOf(':');
            String vol = c >= 0 ? id.substring(0, c) : id;
            String rel = c >= 0 ? id.substring(c + 1) : "";
            String base = "primary".equalsIgnoreCase(vol) ? dirExterno() : "/storage/" + vol;
            return rel.isEmpty() ? base : base + "/" + rel;
        } catch (Exception e) {
            return null;
        }
    }

    // ---------- tela ----------
    public static float taxaTela(Activity a) {
        try { return a.getWindowManager().getDefaultDisplay().getRefreshRate(); } catch (Exception e) { return 60f; }
    }

    public static int[] recortes(Activity a) {
        int[] r = new int[4];
        if (Build.VERSION.SDK_INT >= 28) {
            try {
                WindowInsets wi = a.getWindow().getDecorView().getRootWindowInsets();
                DisplayCutout dc = wi != null ? wi.getDisplayCutout() : null;
                if (dc != null) {
                    r[0] = dc.getSafeInsetLeft(); r[1] = dc.getSafeInsetTop();
                    r[2] = dc.getSafeInsetRight(); r[3] = dc.getSafeInsetBottom();
                }
            } catch (Exception ignored) {}
        }
        return r;
    }

    public static void vibrar(final Activity a, int ms) {
        a.runOnUiThread(() -> {
            View v = a.getWindow().getDecorView();
            v.performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY,
                    HapticFeedbackConstants.FLAG_IGNORE_VIEW_SETTING);
        });
    }

    @SuppressWarnings("deprecation")
    public static void vibrarControle(int deviceId, int ms, int forca) {
        try {
            InputDevice d = InputDevice.getDevice(deviceId);
            if (d == null) return;
            Vibrator v = d.getVibrator();
            if (v == null || !v.hasVibrator()) return;
            if (ms <= 0 || forca <= 0) { v.cancel(); return; }
            if (Build.VERSION.SDK_INT >= 26) v.vibrate(VibrationEffect.createOneShot(ms, Math.max(1, Math.min(255, forca))));
            else v.vibrate(ms);
        } catch (Exception ignored) {}
    }

    // ---------- controles conectados ----------
    private static ByteBuffer sinalControles;
    private static final InputManager.InputDeviceListener ouvinte = new InputManager.InputDeviceListener() {
        @Override public void onInputDeviceAdded(int id) { avisar(); }
        @Override public void onInputDeviceRemoved(int id) { avisar(); }
        @Override public void onInputDeviceChanged(int id) { avisar(); }
    };
    private static void avisar() { ByteBuffer b = sinalControles; if (b != null) b.put(0, (byte) 1); }

    /** O C lê um byte compartilhado: sem chamada nenhuma enquanto nada muda. */
    public static void observarControles(Activity a, ByteBuffer sinal) {
        sinalControles = sinal;
        try {
            InputManager im = (InputManager) a.getSystemService(Context.INPUT_SERVICE);
            im.registerInputDeviceListener(ouvinte, new Handler(Looper.getMainLooper()));
        } catch (Exception ignored) {}
    }

    /** Controles de jogo prontos para usar (Bluetooth, USB ou os botões embutidos de portáteis). */
    public static int[] controlesConectados() {
        int[] ids = InputDevice.getDeviceIds();
        int[] out = new int[ids.length];
        int n = 0;
        for (int id : ids) {
            InputDevice d = InputDevice.getDevice(id);
            if (d == null || d.isVirtual()) continue;
            int s = d.getSources();
            boolean gamepad = (s & InputDevice.SOURCE_GAMEPAD) == InputDevice.SOURCE_GAMEPAD
                    && d.hasKeys(android.view.KeyEvent.KEYCODE_BUTTON_A)[0];
            boolean joystick = (s & InputDevice.SOURCE_JOYSTICK) == InputDevice.SOURCE_JOYSTICK
                    && d.getMotionRange(android.view.MotionEvent.AXIS_X, InputDevice.SOURCE_JOYSTICK) != null;
            if (gamepad || joystick) out[n++] = id;
        }
        int[] r = new int[n];
        System.arraycopy(out, 0, r, 0, n);
        return r;
    }

    public static String nomeControle(int deviceId) {
        InputDevice d = InputDevice.getDevice(deviceId);
        return d != null ? d.getName() : "";
    }

    /**
     * Atualização: abre o instalador do Android com o APK baixado em files/atualizacao/.
     * Na primeira vez o Android pede para liberar "instalar apps desconhecidos" para a Sing Arcade;
     * depois de liberar, é só tocar em Instalar atualização de novo.
     */
    public static void instalarApk(final Activity a, final String caminho) {
        a.runOnUiThread(() -> {
            try {
                if (!a.getPackageManager().canRequestPackageInstalls()) {
                    android.widget.Toast.makeText(a, "Libere a Sing Arcade para instalar a atualização e volte", android.widget.Toast.LENGTH_LONG).show();
                    a.startActivity(new android.content.Intent(android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        android.net.Uri.parse("package:" + a.getPackageName())));
                    return;
                }
                java.io.File arq = new java.io.File(caminho);
                String nome = arq.getName();
                // APK de emulador externo fica em files/emuladores/; o da atualização em files/atualizacao/
                String pasta = arq.getParentFile() != null && "emuladores".equals(arq.getParentFile().getName()) ? "emuladores/" : "";
                android.net.Uri u = android.net.Uri.parse("content://" + Arquivos.AUTORIDADE + "/" + pasta + android.net.Uri.encode(nome));
                android.content.Intent i = new android.content.Intent(android.content.Intent.ACTION_VIEW);
                i.setDataAndType(u, "application/vnd.android.package-archive");
                i.addFlags(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION);
                a.startActivity(i);
            } catch (Exception e) {
                android.util.Log.w("SingArcade", "instalarApk: " + e);
            }
        });
    }

    // ---------- emuladores externos (PS3, PS4, Switch…) ----------
    /** Dos pacotes pedidos, os instalados (um por linha). */
    public static String pacotesInstalados(Activity a, String[] nomes) {
        StringBuilder sb = new StringBuilder();
        android.content.pm.PackageManager pm = a.getPackageManager();
        for (String n : nomes) {
            try { pm.getPackageInfo(n, 0); sb.append(n).append('\n'); } catch (Exception ignored) {}
        }
        return sb.toString();
    }

    /** Pacote de um APK baixado, antes de instalar. */
    public static String pacoteDoApk(Activity a, String caminho) {
        try {
            android.content.pm.PackageInfo pi = a.getPackageManager().getPackageArchiveInfo(caminho, 0);
            return pi != null ? pi.packageName : "";
        } catch (Exception e) { return ""; }
    }

    /** Arquivo de jogo visto pelo outro app: content:// da Sing Arcade, só leitura (sem dar acesso a mais nada). */
    static Uri uriDoJogo(String caminho) {
        return Uri.parse("content://" + Arquivos.AUTORIDADE + "/rom" + Uri.encode(caminho, "/"));
    }

    /**
     * Abre o jogo no emulador externo. extras: "s\tnome\tvalor" (texto), "u\tnome\tcaminho" (vira content://),
     * "a\tnome\tv1\u001fv2" (lista). Se a atividade indicada não existir nesta versão do emulador, tenta
     * abrir o arquivo pelo app e, por fim, só abre o app.
     */
    public static boolean abrirEmulador(Activity a, String pacote, String atividade, String acao, String dado, String[] extras) {
        Intent i = new Intent(acao.isEmpty() ? Intent.ACTION_VIEW : acao);
        boolean temJogo = !dado.isEmpty();
        if (temJogo) {
            Uri u = uriDoJogo(dado);
            i.setDataAndType(u, "application/octet-stream");
            i.setClipData(android.content.ClipData.newRawUri("jogo", u));
        }
        for (String e : extras) {
            String[] p = e.split("\t", 3);
            if (p.length < 3) continue;
            if (p[0].equals("a")) i.putExtra(p[1], p[2].split("\u001f"));
            else if (p[0].equals("u")) {
                Uri u = uriDoJogo(p[2]);
                i.putExtra(p[1], u.toString());
                i.setClipData(android.content.ClipData.newRawUri("jogo", u));
                temJogo = true;
            } else i.putExtra(p[1], p[2]);
        }
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        if (!atividade.isEmpty()) {
            i.setClassName(pacote, atividade);
            try { a.startActivity(i); return true; } catch (Exception e) { android.util.Log.w("SingArcade", "abrirEmulador: " + e); }
        }
        if (temJogo) {
            Intent v = new Intent(Intent.ACTION_VIEW);
            v.setPackage(pacote);
            v.setDataAndType(uriDoJogo(dado.isEmpty() ? "" : dado), "application/octet-stream");
            v.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
            if (!dado.isEmpty()) { try { a.startActivity(v); return true; } catch (Exception ignored) {} }
        }
        Intent l = a.getPackageManager().getLaunchIntentForPackage(pacote);
        if (l == null) return false;
        try { a.startActivity(l); return atividade.isEmpty() && !temJogo; } catch (Exception e) { return false; }
    }

    // ---------- sincronização entre aparelhos ----------
    private static android.net.wifi.WifiManager.MulticastLock trava;

    /** Com a tela de sincronização aberta, o Wi-Fi deixa passar os anúncios dos outros aparelhos. */
    public static synchronized void travaRede(Activity a, boolean ligar) {
        try {
            if (ligar && trava == null) {
                android.net.wifi.WifiManager w = (android.net.wifi.WifiManager) a.getApplicationContext().getSystemService(Context.WIFI_SERVICE);
                if (w == null) return;
                trava = w.createMulticastLock("SingArcade-sincronia");
                trava.setReferenceCounted(false);
                trava.acquire();
            } else if (!ligar && trava != null) {
                trava.release();
                trava = null;
            }
        } catch (Exception e) {
            android.util.Log.w("SingArcade", "travaRede: " + e);
        }
    }

    /**
     * Redes recebidas de outro aparelho (modo "clonar como meu"). O Android não deixa um app
     * gravar redes direto: elas viram sugestões e o sistema pergunta uma vez se pode usar.
     * Devolve quantas foram aceitas pelo sistema.
     */
    @SuppressWarnings("deprecation")
    public static int sugerirWifi(Activity a, String[] redes, String[] senhas) {
        try {
            android.net.wifi.WifiManager w = (android.net.wifi.WifiManager) a.getApplicationContext().getSystemService(Context.WIFI_SERVICE);
            if (w == null) return 0;
            if (Build.VERSION.SDK_INT >= 29) {
                java.util.ArrayList<android.net.wifi.WifiNetworkSuggestion> l = new java.util.ArrayList<>();
                for (int i = 0; i < redes.length; i++) {
                    android.net.wifi.WifiNetworkSuggestion.Builder b = new android.net.wifi.WifiNetworkSuggestion.Builder().setSsid(redes[i]);
                    if (senhas[i] != null && senhas[i].length() >= 8) b.setWpa2Passphrase(senhas[i]);
                    else if (senhas[i] != null && !senhas[i].isEmpty()) continue;
                    l.add(b.build());
                }
                if (l.isEmpty()) return 0;
                int r = w.addNetworkSuggestions(l);
                return r == android.net.wifi.WifiManager.STATUS_NETWORK_SUGGESTIONS_SUCCESS
                    || r == android.net.wifi.WifiManager.STATUS_NETWORK_SUGGESTIONS_ERROR_ADD_DUPLICATE ? l.size() : 0;
            }
            int n = 0;
            for (int i = 0; i < redes.length; i++) {
                android.net.wifi.WifiConfiguration c = new android.net.wifi.WifiConfiguration();
                c.SSID = "\"" + redes[i] + "\"";
                if (senhas[i] == null || senhas[i].isEmpty()) c.allowedKeyManagement.set(android.net.wifi.WifiConfiguration.KeyMgmt.NONE);
                else c.preSharedKey = "\"" + senhas[i] + "\"";
                if (w.addNetwork(c) != -1) n++;
            }
            return n;
        } catch (Exception e) {
            android.util.Log.w("SingArcade", "sugerirWifi: " + e);
            return 0;
        }
    }

    public static void abrirLink(final Activity a, final String url) {
        a.runOnUiThread(() -> {
            try { a.startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url))); } catch (Exception ignored) {}
        });
    }

    // ---------- jogos instalados no celular ----------
    /**
     * Apps marcados como jogo (categoria Jogo ou isGame no manifesto) que aparecem na tela inicial.
     * Devolve "pacote\tnome" por linha. O ícone de cada um vira PNG em pastaCapas/pacote.png,
     * só se ainda não existir (a central usa como capa).
     */
    public static String jogosInstalados(Activity a, String pastaCapas) {
        StringBuilder sb = new StringBuilder();
        try {
            android.content.pm.PackageManager pm = a.getPackageManager();
            Intent i = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
            java.util.HashSet<String> vistos = new java.util.HashSet<>();
            for (android.content.pm.ResolveInfo r : pm.queryIntentActivities(i, 0)) {
                android.content.pm.ApplicationInfo ai = r.activityInfo.applicationInfo;
                String pkg = ai.packageName;
                if (pkg.equals(a.getPackageName()) || !vistos.add(pkg)) continue;
                @SuppressWarnings("deprecation")
                boolean jogo = (ai.flags & android.content.pm.ApplicationInfo.FLAG_IS_GAME) != 0
                    || ai.category == android.content.pm.ApplicationInfo.CATEGORY_GAME;
                if (!jogo) continue;
                String nome = String.valueOf(ai.loadLabel(pm)).replace('\t', ' ').replace('\n', ' ');
                sb.append(pkg).append('\t').append(nome).append('\n');
                File capa = new File(pastaCapas, pkg + ".png");
                if (!capa.exists()) salvarIcone(ai.loadIcon(pm), capa);
            }
        } catch (Exception e) {
            android.util.Log.w("SingArcade", "jogosInstalados: " + e);
        }
        return sb.toString();
    }

    private static void salvarIcone(android.graphics.drawable.Drawable d, File destino) {
        try {
            Bitmap b = Bitmap.createBitmap(192, 192, Bitmap.Config.ARGB_8888);
            android.graphics.Canvas c = new android.graphics.Canvas(b);
            d.setBounds(0, 0, 192, 192);
            d.draw(c);
            File tmp = new File(destino.getPath() + ".parte");
            try (FileOutputStream o = new FileOutputStream(tmp)) { b.compress(Bitmap.CompressFormat.PNG, 100, o); }
            b.recycle();
            if (!tmp.renameTo(destino)) tmp.delete();
        } catch (Exception ignored) {}
    }

    public static void abrirApp(final Activity a, final String pacote) {
        a.runOnUiThread(() -> {
            try {
                Intent i = a.getPackageManager().getLaunchIntentForPackage(pacote);
                if (i != null) a.startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (Exception ignored) {}
        });
    }

    // ---------- imagens ----------
    /** Decodifica já reduzido (inSampleSize) para não gastar memória com capas grandes. */
    public static Bitmap decodificar(String caminho, int maxw, int maxh, boolean rgb565) {
        try {
            BitmapFactory.Options o = new BitmapFactory.Options();
            o.inJustDecodeBounds = true;
            BitmapFactory.decodeFile(caminho, o);
            if (o.outWidth <= 0 || o.outHeight <= 0) return null;
            int s = 1;
            while (o.outWidth / (s * 2) >= maxw && o.outHeight / (s * 2) >= maxh) s *= 2;
            BitmapFactory.Options d = new BitmapFactory.Options();
            d.inSampleSize = s;
            d.inPreferredConfig = rgb565 ? Bitmap.Config.RGB_565 : Bitmap.Config.ARGB_8888;
            d.inScaled = false;
            Bitmap b = BitmapFactory.decodeFile(caminho, d);
            if (b == null) return null;
            int w = b.getWidth(), h = b.getHeight();
            float k = Math.min((float) maxw / w, (float) maxh / h);
            if (k < 1f) {
                Bitmap r = Bitmap.createScaledBitmap(b, Math.max(1, Math.round(w * k)), Math.max(1, Math.round(h * k)), true);
                if (r != b) b.recycle();
                b = r;
            }
            if (rgb565 && b.getConfig() != Bitmap.Config.RGB_565) {
                Bitmap r = b.copy(Bitmap.Config.RGB_565, false);
                b.recycle();
                b = r;
            }
            return b;
        } catch (Throwable t) {
            return null;
        }
    }

    // ---------- rede ----------
    private static HttpURLConnection abrir(String url) throws Exception {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(15000);
        c.setReadTimeout(30000);
        c.setInstanceFollowRedirects(true);
        c.setRequestProperty("User-Agent", "Sing-Arcade-Android/0.1");
        return c;
    }

    /** Baixa para dest.part e renomeia. progresso (float) e cancelar (byte) são memória do C. */
    public static boolean baixar(String url, String dest, ByteBuffer progresso, ByteBuffer cancelar) {
        if (progresso != null) progresso.order(ByteOrder.nativeOrder());
        File tmp = new File(dest + ".part");
        HttpURLConnection c = null;
        try {
            File pai = tmp.getParentFile();
            if (pai != null) pai.mkdirs();
            c = abrir(url);
            if (c.getResponseCode() != 200) return false;
            long total = c.getContentLengthLong(), feito = 0;
            byte[] buf = new byte[65536];
            try (InputStream in = c.getInputStream(); FileOutputStream out = new FileOutputStream(tmp)) {
                int n;
                while ((n = in.read(buf)) > 0) {
                    if (cancelar != null && cancelar.get(0) != 0) return false;
                    out.write(buf, 0, n);
                    feito += n;
                    if (progresso != null && total > 0) progresso.putFloat(0, (float) feito / total);
                }
            }
            File fim = new File(dest);
            fim.delete();
            return tmp.renameTo(fim);
        } catch (Exception e) {
            return false;
        } finally {
            if (c != null) c.disconnect();
            tmp.delete();
        }
    }

    public static String baixarTexto(String url, int max) {
        HttpURLConnection c = null;
        try {
            c = abrir(url);
            if (c.getResponseCode() != 200) return null;
            ByteArrayOutputStream bo = new ByteArrayOutputStream();
            byte[] buf = new byte[65536];
            try (InputStream in = c.getInputStream()) {
                int n;
                while ((n = in.read(buf)) > 0 && bo.size() < max) bo.write(buf, 0, n);
            }
            return bo.toString("UTF-8");
        } catch (Exception e) {
            return null;
        } finally {
            if (c != null) c.disconnect();
        }
    }

    // ---------- central <-> jogo ----------
    public static void abrirJogo(final Activity a, final String[] args) {
        a.runOnUiThread(() -> {
            Intent i = new Intent(a, JogoActivity.class);
            i.putExtra("args", args);
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
            a.startActivity(i);
            a.overridePendingTransition(android.R.anim.fade_in, android.R.anim.fade_out);
            a.finish();
        });
    }

    public static String[] argsJogo(Activity a) {
        Intent i = a.getIntent();
        return i != null ? i.getStringArrayExtra("args") : null;
    }

    public static void voltarCentral(final Activity a, final String resultado) {
        a.runOnUiThread(() -> {
            Intent i = new Intent(a, SingActivity.class);
            i.putExtra("resultado", resultado);
            i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
            a.startActivity(i);
            a.overridePendingTransition(android.R.anim.fade_in, android.R.anim.fade_out);
            a.finish();
        });
    }

    public static String resultado(Activity a) {
        Intent i = a.getIntent();
        String r = i != null ? i.getStringExtra("resultado") : null;
        if (i != null) i.removeExtra("resultado");
        return r;
    }
}
