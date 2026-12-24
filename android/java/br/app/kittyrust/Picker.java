package br.app.kittyrust;

import android.app.Activity;
import android.content.ClipData;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.List;

/**
 * O seletor do Android devolve endereços, não caminhos. Aqui o conteúdo é
 * copiado para dentro do programa, e o Rust recebe um arquivo comum.
 */
final class Picker {
    static final int FILE = 0, FILES = 1, FOLDER = 2, IMPORT = 3, KEY = 4;

    static String[] resolve(Activity a, int kind, Intent data) throws IOException {
        if (kind == FOLDER) return new String[] { path(data.getData()) };
        File dir = kind == KEY ? new File(a.getFilesDir(), "chaves") : new File(a.getCacheDir(), "escolhidos/" + System.nanoTime());
        dir.mkdirs();
        if (kind == IMPORT) {
            Uri tree = data.getData();
            copyTree(a, tree, DocumentsContract.getTreeDocumentId(tree), dir, 0);
            return new String[] { dir.getPath() };
        }
        List<Uri> uris = new ArrayList<>();
        ClipData many = data.getClipData();
        if (many == null) uris.add(data.getData());
        else for (int i = 0; i < many.getItemCount(); i++) uris.add(many.getItemAt(i).getUri());
        String[] out = new String[uris.size()];
        for (int i = 0; i < out.length; i++) {
            File f = free(dir, name(a, uris.get(i)));
            copy(a, uris.get(i), f);
            out[i] = f.getPath();
        }
        return out;
    }

    /** Pasta de gravação: só o armazenamento interno tem um caminho que o Rust pode usar. */
    private static String path(Uri tree) throws IOException {
        String id = DocumentsContract.getTreeDocumentId(tree);
        if (!id.startsWith("primary:")) throw new IOException("Escolha uma pasta dentro de Download ou Documents / Pick a folder inside Download or Documents");
        File dir = new File(MainActivity.storage(), id.substring(8));
        File probe = new File(dir, ".kitty-" + System.nanoTime());
        // O Android só deixa gravar direto em algumas pastas; melhor saber agora.
        try {
            if (!probe.createNewFile()) throw new IOException();
        } catch (IOException e) {
            throw new IOException("Escolha uma pasta dentro de Download ou Documents / Pick a folder inside Download or Documents");
        }
        probe.delete();
        return dir.getPath();
    }

    /** O nome vem de outro programa: fica só a última parte. */
    private static String safe(String s) {
        String n = s == null ? "" : new File(s).getName();
        return n.isEmpty() || n.equals(".") || n.equals("..") ? "arquivo" : n;
    }

    private static String name(Activity a, Uri u) {
        try (Cursor c = a.getContentResolver().query(u, new String[] { OpenableColumns.DISPLAY_NAME }, null, null, null)) {
            return safe(c != null && c.moveToFirst() ? c.getString(0) : u.getLastPathSegment());
        }
    }

    private static File free(File dir, String name) {
        File f = new File(dir, name);
        for (int i = 1; f.exists(); i++) f = new File(dir, i + "-" + name);
        return f;
    }

    private static void copy(Activity a, Uri from, File to) throws IOException {
        try (InputStream in = a.getContentResolver().openInputStream(from); OutputStream out = new FileOutputStream(to)) {
            if (in == null) throw new IOException(to.getName());
            in.transferTo(out);
        } catch (IOException e) {
            to.delete();
            throw e;
        }
    }

    /** Sessões do KiTTY portátil: arquivos pequenos, poucas pastas. */
    private static void copyTree(Activity a, Uri tree, String id, File dir, int depth) throws IOException {
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id);
        String[] cols = { Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE };
        try (Cursor c = a.getContentResolver().query(children, cols, null, null, null)) {
            while (c != null && c.moveToNext()) {
                File f = new File(dir, safe(c.getString(1)));
                if (Document.MIME_TYPE_DIR.equals(c.getString(2))) {
                    if (depth < 7) {
                        f.mkdir();
                        copyTree(a, tree, c.getString(0), f, depth + 1);
                    }
                } else if (c.getLong(3) <= 1 << 20) {
                    copy(a, DocumentsContract.buildDocumentUriUsingTree(tree, c.getString(0)), f);
                }
            }
        }
    }
}
