package br.app.kittyrust;

import android.content.Context;
import android.text.InputType;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

/**
 * Recebe o teclado, virtual e físico. O winit não entrega o texto do teclado
 * virtual nem informa Ctrl, Alt e Shift do físico.
 */
class KeyView extends View {
    private int accent;

    KeyView(Context c) {
        super(c);
        setFocusable(true);
        setFocusableInTouchMode(true);
        setDefaultFocusHighlightEnabled(false);
    }

    @Override
    public boolean onCheckIsTextEditor() { return true; }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        // Sem correção nem aprendizado: aqui passam comandos, endereços e senhas.
        info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        info.imeOptions = EditorInfo.IME_ACTION_NONE | EditorInfo.IME_FLAG_NO_ENTER_ACTION | EditorInfo.IME_FLAG_NO_EXTRACT_UI
            | EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING;
        return new Connection(this);
    }

    /** Antes do teclado virtual e do winit: é o único ponto que vê o teclado físico inteiro. */
    @Override
    public boolean onKeyPreIme(int code, KeyEvent e) {
        return handle(e);
    }

    private boolean handle(KeyEvent e) {
        int code = e.getKeyCode();
        if (code == KeyEvent.KEYCODE_BACK || e.isSystem() || e.isMetaPressed()) return false;
        if (KeyEvent.isModifierKey(code)) return true;
        if (e.getAction() == KeyEvent.ACTION_MULTIPLE && e.getCharacters() != null) {
            MainActivity.nativeText(e.getCharacters());
            return true;
        }
        if (e.getAction() != KeyEvent.ACTION_DOWN) return true;
        int meta = e.getMetaState();
        int full = e.getUnicodeChar();
        int plain = e.getUnicodeChar(meta & ~(KeyEvent.META_CTRL_MASK | KeyEvent.META_ALT_MASK));
        // AltGr dos teclados brasileiros gera um caractere próprio; aí não é Alt.
        boolean altgr = e.isAltPressed() && full != 0 && full != plain;
        boolean special = code == KeyEvent.KEYCODE_ENTER || code == KeyEvent.KEYCODE_NUMPAD_ENTER || code == KeyEvent.KEYCODE_TAB || plain == 0;
        if (altgr) {
            type(full);
        } else if (special || e.isCtrlPressed() || e.isAltPressed()) {
            MainActivity.nativeKey(code, meta);
        } else {
            type(plain);
        }
        return true;
    }

    private void type(int c) {
        if ((c & KeyCharacterMap.COMBINING_ACCENT) != 0) {
            accent = c & KeyCharacterMap.COMBINING_ACCENT_MASK;
            return;
        }
        if (accent != 0) {
            int joined = KeyCharacterMap.getDeadChar(accent, c);
            if (joined != 0) c = joined;
            else MainActivity.nativeText(new String(Character.toChars(accent)));
            accent = 0;
        }
        MainActivity.nativeText(new String(Character.toChars(c)));
    }

    private final class Connection extends BaseInputConnection {
        /** O que o teclado ainda está compondo e já foi digitado do outro lado. */
        private String composing = "";

        Connection(View v) { super(v, false); }

        private void press(int code, int times) {
            for (int i = 0; i < times; i++) MainActivity.nativeKey(code, 0);
        }

        /** Troca o trecho em composição, apagando só o que mudou. */
        private void replace(String text) {
            int same = 0;
            while (same < composing.length() && same < text.length()) {
                int c = composing.codePointAt(same);
                if (c != text.codePointAt(same)) break;
                same += Character.charCount(c);
            }
            press(KeyEvent.KEYCODE_DEL, composing.codePointCount(same, composing.length()));
            String rest = text.substring(same);
            if (rest.equals("\n")) press(KeyEvent.KEYCODE_ENTER, 1);
            else if (rest.contains("\n")) MainActivity.nativePaste(rest);
            else if (!rest.isEmpty()) MainActivity.nativeText(rest);
        }

        @Override
        public boolean commitText(CharSequence text, int cursor) {
            replace(text.toString());
            composing = "";
            return true;
        }

        @Override
        public boolean setComposingText(CharSequence text, int cursor) {
            replace(text.toString());
            composing = text.toString();
            return true;
        }

        @Override
        public boolean finishComposingText() {
            composing = "";
            return true;
        }

        @Override
        public boolean setComposingRegion(int a, int b) { return true; }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            composing = "";
            press(KeyEvent.KEYCODE_DEL, before);
            press(KeyEvent.KEYCODE_FORWARD_DEL, after);
            return true;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            return deleteSurroundingText(before, after);
        }

        @Override
        public boolean performEditorAction(int action) {
            composing = "";
            press(KeyEvent.KEYCODE_ENTER, 1);
            return true;
        }

        @Override
        public boolean performContextMenuAction(int id) {
            if (id != android.R.id.paste) return false;
            String s = ((MainActivity) getContext()).clip();
            if (s != null) MainActivity.nativePaste(s);
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent e) {
            composing = "";
            return handle(e);
        }
    }
}
