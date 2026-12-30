package br.app.kittyrust;

import android.app.NativeActivity;
import android.app.PictureInPictureParams;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.media.AudioManager;
import android.media.ToneGenerator;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.os.Process;
import android.util.Rational;
import android.view.HapticFeedbackConstants;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.InputMethodManager;
import android.window.OnBackInvokedDispatcher;

/** Liga o programa em Rust ao Android. As telas são todas desenhadas pelo Rust. */
public class MainActivity extends NativeActivity {
    static { System.loadLibrary("kitty"); }

    static native void nativeInit(MainActivity a, String data, String cache, String storage);
    static native void nativeText(String text);
    static native void nativePaste(String text);
    static native void nativeKey(int code, int meta);
    static native void nativeBack();
    static native void nativeInsets(int left, int top, int right, int bottom, boolean keyboard);
    static native void nativePip(boolean on);
    static native void nativePicked(String[] paths, String error);
    static native void nativeOpen(String url);

    private KeyView keys;
    private ClipboardManager clipboard;

    @Override
    protected void onCreate(Bundle state) {
        clipboard = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        // Antes do super: é ele que inicia o lado Rust.
        nativeInit(this, getFilesDir().getPath(), getCacheDir().getPath(), storage());
        open(getIntent());
        super.onCreate(state);
        getWindow().setDecorFitsSystemWindows(false);
        keys = new KeyView(this);
        addContentView(keys, new android.view.ViewGroup.LayoutParams(-1, -1));
        keys.requestFocus();
        keys.setOnApplyWindowInsetsListener((v, all) -> {
            Insets i = all.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            Insets k = all.getInsets(WindowInsets.Type.ime());
            nativeInsets(i.left, i.top, i.right, Math.max(i.bottom, k.bottom), all.isVisible(WindowInsets.Type.ime()));
            return all;
        });
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, MainActivity::nativeBack);
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        open(i);
    }

    private void open(Intent i) {
        if (i != null && Intent.ACTION_VIEW.equals(i.getAction()) && i.getDataString() != null) {
            nativeOpen(i.getDataString());
            i.setData(null);
        }
    }

    @Override
    protected void onDestroy() {
        // O laço de eventos do winit só pode existir uma vez por processo.
        stopService(new Intent(this, SessionService.class));
        Process.killProcess(Process.myPid());
        super.onDestroy();
    }

    @Override
    protected void onPause() {
        super.onPause();
        // O winit para de desenhar na pausa, mas a janela flutuante continua à vista.
        if (isInPictureInPictureMode()) super.onResume();
    }

    @Override
    public void onPictureInPictureModeChanged(boolean on, Configuration c) {
        super.onPictureInPictureModeChanged(on, c);
        nativePip(on);
    }

    // ---- chamados pelo Rust, de qualquer linha

    void keyboard(boolean show) {
        runOnUiThread(() -> {
            if (keys == null) return;
            InputMethodManager imm = getSystemService(InputMethodManager.class);
            if (show) {
                keys.requestFocus();
                imm.showSoftInput(keys, 0);
            } else {
                imm.hideSoftInputFromWindow(keys.getWindowToken(), 0);
            }
        });
    }

    String clip() {
        ClipData c = clipboard.getPrimaryClip();
        if (c == null || c.getItemCount() == 0) return null;
        CharSequence s = c.getItemAt(0).coerceToText(this);
        return s == null ? null : s.toString();
    }

    void setClip(String text) {
        clipboard.setPrimaryClip(ClipData.newPlainText("KiTTY", text));
    }

    void browse(String url) {
        startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    void beep() {
        new Thread(() -> {
            ToneGenerator g = new ToneGenerator(AudioManager.STREAM_NOTIFICATION, 70);
            g.startTone(ToneGenerator.TONE_PROP_BEEP, 150);
            try { Thread.sleep(250); } catch (InterruptedException ignored) { }
            g.release();
        }).start();
    }

    void haptic() {
        runOnUiThread(() -> keys.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS));
    }

    void background() {
        runOnUiThread(() -> moveTaskToBack(true));
    }

    void quit() {
        runOnUiThread(this::finishAndRemoveTask);
    }

    void pip(int w, int h) {
        runOnUiThread(() -> {
            // O sistema recusa proporções fora de 1:2,39 a 2,39:1.
            double r = Math.max(0.45, Math.min(2.2, (double) w / Math.max(1, h)));
            enterPictureInPictureMode(new PictureInPictureParams.Builder().setAspectRatio(new Rational((int) (r * 1000), 1000)).build());
        });
    }

    void bars(boolean light, boolean hide) {
        runOnUiThread(() -> {
            WindowInsetsController c = getWindow().getInsetsController();
            if (c == null) return;
            int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            c.setSystemBarsAppearance(light ? mask : 0, mask);
            c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            if (hide) c.hide(WindowInsets.Type.systemBars()); else c.show(WindowInsets.Type.systemBars());
        });
    }

    /** Sessões abertas: com ao menos uma, o serviço mantém o programa vivo em segundo plano. */
    void sessions(int n, String title, String text) {
        runOnUiThread(() -> {
            Intent i = new Intent(this, SessionService.class).putExtra("title", title).putExtra("text", text);
            if (n == 0) {
                stopService(i);
                return;
            }
            if (checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                requestPermissions(new String[] { android.Manifest.permission.POST_NOTIFICATIONS }, 1);
            }
            try {
                startForegroundService(i);
            } catch (IllegalStateException e) {
                android.util.Log.w("KiTTY", "servico", e);
            }
        });
    }

    String seal(String plain) throws Exception { return Vault.seal(plain); }
    String unseal(String sealed) throws Exception { return Vault.open(sealed); }

    String[] usbPorts() { return Usb.ports(this); }
    Usb usbOpen(String name, int baud, int bits, int stop, int parity, int flow) throws Exception {
        return Usb.open(this, name, baud, bits, stop, parity, flow);
    }

    String updateFetch(String url) throws Exception { return Updater.fetch(url); }
    int updateDownload(String url, String sha256) throws Exception { return Updater.download(this, url, sha256); }
    String updateInstall(int id, String title, String text) throws Exception { return Updater.install(this, id, title, text); }

    // ---- arquivos

    void pick(int kind) {
        runOnUiThread(() -> {
            Intent i;
            if (kind == Picker.FOLDER || kind == Picker.IMPORT) {
                i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
            } else {
                i = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*");
                i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, kind == Picker.FILES);
            }
            try {
                startActivityForResult(i, kind);
            } catch (android.content.ActivityNotFoundException e) {
                nativePicked(new String[0], e.getMessage());
            }
        });
    }

    @Override
    protected void onActivityResult(int kind, int result, Intent data) {
        super.onActivityResult(kind, result, data);
        if (kind == Updater.ALLOW) {
            Updater.allowed.add(true);
            return;
        }
        if (result != RESULT_OK || data == null) {
            nativePicked(new String[0], null);
            return;
        }
        new Thread(() -> {
            try {
                nativePicked(Picker.resolve(this, kind, data), null);
            } catch (Exception e) {
                nativePicked(new String[0], String.valueOf(e.getMessage()));
            }
        }).start();
    }

    static String storage() {
        return Environment.getExternalStorageDirectory().getPath();
    }
}
