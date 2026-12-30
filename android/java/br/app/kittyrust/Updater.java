package br.app.kittyrust;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.pm.PackageInstaller;
import android.net.Uri;
import android.provider.Settings;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.HexFormat;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import javax.net.ssl.HttpsURLConnection;

/** Baixa e instala a versão nova. Como receptor, avisa depois da troca, que encerra o programa. */
public class Updater extends BroadcastReceiver {
    /** Código da tela "instalar apps desconhecidos"; não pode repetir os do Picker. */
    static final int ALLOW = 100;
    static final BlockingQueue<Boolean> allowed = new LinkedBlockingQueue<>();
    private static final String RESULT = "br.app.kittyrust.INSTALACAO";

    /** Só HTTPS: o cast recusa o resto, e o Java não segue desvio para HTTP. */
    private static InputStream get(String url) throws IOException {
        HttpsURLConnection c = (HttpsURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(15000);
        c.setReadTimeout(30000);
        c.setRequestProperty("User-Agent", "kitty-rust");
        if (c.getResponseCode() != 200) throw new IOException("HTTP " + c.getResponseCode());
        return c.getInputStream();
    }

    static String fetch(String url) throws IOException {
        try (InputStream in = get(url)) {
            return new String(in.readNBytes(1 << 20), StandardCharsets.UTF_8);
        }
    }

    /** O arquivo vai direto para a sessão do instalador, que ninguém altera depois de conferida. */
    static int download(Context c, String url, String sha256) throws Exception {
        PackageInstaller pi = c.getPackageManager().getPackageInstaller();
        // Sobras de uma tentativa interrompida.
        for (PackageInstaller.SessionInfo s : pi.getMySessions()) pi.abandonSession(s.getSessionId());
        PackageInstaller.SessionParams p = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        p.setAppPackageName(c.getPackageName());
        p.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = pi.createSession(p);
        boolean ok = false;
        try (PackageInstaller.Session s = pi.openSession(id)) {
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            try (InputStream in = get(url); OutputStream out = s.openWrite("kitty", 0, -1)) {
                byte[] b = new byte[1 << 16];
                for (int n; (n = in.read(b)) > 0; ) {
                    sha.update(b, 0, n);
                    out.write(b, 0, n);
                }
                s.fsync(out);
            }
            ok = HexFormat.of().formatHex(sha.digest()).equalsIgnoreCase(sha256);
        } finally {
            if (!ok) pi.abandonSession(id);
        }
        return ok ? id : -1;
    }

    /** Se der certo, o Android encerra o programa aqui. Devolve o erro, ou null se a pessoa cancelou. */
    static String install(Activity a, int id, String title, String text) throws Exception {
        // O instalador também pediria a permissão, mas ao voltar ele dá a instalação por cancelada.
        if (!a.getPackageManager().canRequestPackageInstalls()) {
            allowed.clear();
            a.startActivityForResult(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + a.getPackageName())), ALLOW);
            allowed.take();
            if (!a.getPackageManager().canRequestPackageInstalls()) return null;
        }
        LinkedBlockingQueue<Intent> answers = new LinkedBlockingQueue<>();
        BroadcastReceiver r = new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent i) { answers.add(i); }
        };
        SharedPreferences done = a.getSharedPreferences("atualizacao", Context.MODE_PRIVATE);
        done.edit().putString("title", title).putString("text", text).commit();
        a.registerReceiver(r, new IntentFilter(RESULT), Context.RECEIVER_NOT_EXPORTED);
        try (PackageInstaller.Session s = a.getPackageManager().getPackageInstaller().openSession(id)) {
            // Mutável porque o instalador escreve o resultado nele.
            PendingIntent back = PendingIntent.getBroadcast(a, 0, new Intent(RESULT).setPackage(a.getPackageName()),
                PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE);
            s.commit(back.getIntentSender());
            while (true) {
                Intent i = answers.take();
                int status = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
                if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                    a.startActivity(i.getParcelableExtra(Intent.EXTRA_INTENT, Intent.class));
                } else if (status == PackageInstaller.STATUS_FAILURE_ABORTED) {
                    return null;
                } else if (status != PackageInstaller.STATUS_SUCCESS) {
                    return String.valueOf(i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
                }
            }
        } finally {
            done.edit().clear().commit();
            a.unregisterReceiver(r);
        }
    }

    @Override
    public void onReceive(Context c, Intent i) {
        SharedPreferences done = c.getSharedPreferences("atualizacao", Context.MODE_PRIVATE);
        String title = done.getString("title", null);
        if (title == null || !Intent.ACTION_MY_PACKAGE_REPLACED.equals(i.getAction())) return;
        NotificationManager nm = c.getSystemService(NotificationManager.class);
        nm.createNotificationChannel(new NotificationChannel("atualizacao", "KiTTY", NotificationManager.IMPORTANCE_HIGH));
        nm.notify(2, new Notification.Builder(c, "atualizacao")
            .setSmallIcon(R.drawable.aviso)
            .setColor(0xFFF5B83D)
            .setContentTitle(title)
            .setContentText(done.getString("text", ""))
            .setContentIntent(PendingIntent.getActivity(c, 0, new Intent(c, MainActivity.class), PendingIntent.FLAG_IMMUTABLE))
            .setAutoCancel(true)
            .build());
        done.edit().clear().apply();
    }
}
