package com.singarcade.app;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;

/**
 * Entrega, só leitura: ao instalador do Android o APK da atualização (files/atualizacao/) ou de um
 * emulador externo (files/emuladores/); e ao emulador externo o arquivo do jogo (content://…/rom/caminho,
 * só dentro do armazenamento compartilhado). Faz o papel do FileProvider sem depender do AndroidX.
 */
public class Arquivos extends ContentProvider {
    static final String AUTORIDADE = "com.singarcade.app.arquivos";

    private File arquivo(Uri u) throws FileNotFoundException {
        java.util.List<String> seg = u.getPathSegments();
        if (seg.isEmpty()) throw new FileNotFoundException();
        // jogo aberto num emulador externo: só arquivos do armazenamento compartilhado (nunca os do app)
        if (seg.get(0).equals("rom")) {
            String c = u.getPath() == null ? "" : u.getPath().substring(4);
            if (c.contains("/../") || c.endsWith("/..")) throw new FileNotFoundException();
            File f = new File(c);
            String raiz = android.os.Environment.getExternalStorageDirectory().getAbsolutePath();
            boolean fora = !(c.startsWith(raiz + "/") || c.startsWith("/storage/") || c.startsWith("/sdcard/") || c.startsWith("/mnt/media_rw/"));
            if (fora || !f.isFile()) throw new FileNotFoundException();
            return f;
        }
        String pasta = seg.size() == 2 && seg.get(0).equals("emuladores") ? "emuladores" : "atualizacao";
        String nome = u.getLastPathSegment();
        if (nome == null || nome.contains("/") || nome.contains("..") || seg.size() > 2) throw new FileNotFoundException();
        File f = new File(new File(getContext().getFilesDir(), pasta), nome);
        if (!f.isFile()) throw new FileNotFoundException();
        return f;
    }

    @Override public boolean onCreate() { return true; }

    @Override public ParcelFileDescriptor openFile(Uri u, String modo) throws FileNotFoundException {
        return ParcelFileDescriptor.open(arquivo(u), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override public String getType(Uri u) {
        java.util.List<String> seg = u.getPathSegments();
        return !seg.isEmpty() && seg.get(0).equals("rom") ? "application/octet-stream" : "application/vnd.android.package-archive";
    }

    @Override public Cursor query(Uri u, String[] p, String s, String[] a, String o) {
        try {
            File f = arquivo(u);
            MatrixCursor c = new MatrixCursor(new String[] { OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE });
            c.addRow(new Object[] { f.getName(), f.length() });
            return c;
        } catch (FileNotFoundException e) { return null; }
    }

    @Override public Uri insert(Uri u, ContentValues v) { return null; }
    @Override public int delete(Uri u, String s, String[] a) { return 0; }
    @Override public int update(Uri u, ContentValues v, String s, String[] a) { return 0; }
}
