package cm.app;

import android.app.AlertDialog;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import java.util.concurrent.CountDownLatch;

/**
 * The window of a program that is written in CM: the native one, with a view of one pixel that the keyboard types
 * into, and what only Java can ask Android for.
 *
 * <p>`window_android.h` calls the methods that are not private, on the thread of the program.
 */
public final class CmActivity extends NativeActivity {
    /** What the program wants stays for the next page, if Android makes this one again. */
    private static boolean dark = true;
    private static boolean full;

    private CmTyping typing;
    private int accent;

    static {
        System.loadLibrary("main");
    }

    /**
     * What the keyboard on the screen did: from the cursor go {@code to} characters on (back, when negative), delete
     * the {@code delete} before it, write {@code text}, and go {@code then} characters on.
     */
    static native void typed(int change, int to, int delete, String text, int then);

    /** A key that the keyboard on the screen pressed, and what it writes, or 0. */
    static native void pressed(int key, int letter, int meta);

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        typing = new CmTyping(this);
        addContentView(typing, new ViewGroup.LayoutParams(1, 1));
        look();
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused && typing != null) {
            typing.settle();
        }
    }

    /** See {@link CmTyping#take}. */
    void type(long field, int kind, String text, int cursor, int seen, boolean again) {
        runOnUiThread(() -> {
            if (typing != null) {
                typing.take(field, kind, text, cursor, seen, again);
            }
        });
    }

    /** What a key of a keyboard writes, or 0. An accent waits for the letter that it belongs to. */
    int letter(int device, int key, int meta) {
        if ((meta & (KeyEvent.META_CTRL_ON | KeyEvent.META_META_ON)) != 0) {
            return 0;
        }
        int found = keys(device).get(key, meta);
        if ((found & KeyCharacterMap.COMBINING_ACCENT) != 0) {
            accent = found & KeyCharacterMap.COMBINING_ACCENT_MASK;
            return 0;
        }
        if (found != 0 && accent != 0) {
            int both = KeyCharacterMap.getDeadChar(accent, found);
            accent = 0;
            return both != 0 ? both : found;
        }
        return found;
    }

    /** The letter on a key: Android names keys by their place on an American keyboard. */
    int plain(int device, int key) {
        return Character.toUpperCase(keys(device).get(key, 0) & KeyCharacterMap.COMBINING_ACCENT_MASK);
    }

    private static KeyCharacterMap keys(int device) {
        try {
            return KeyCharacterMap.load(device);
        } catch (KeyCharacterMap.UnavailableException e) {
            return KeyCharacterMap.load(KeyCharacterMap.VIRTUAL_KEYBOARD);
        }
    }

    void copy(String text) {
        ClipboardManager clipboard = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        clipboard.setPrimaryClip(ClipData.newPlainText("", text));
    }

    String paste() {
        ClipboardManager clipboard = (ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE);
        ClipData clip = clipboard.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return null;
        }
        CharSequence text = clip.getItemAt(0).coerceToText(this);
        return text == null ? null : text.toString();
    }

    int browse(String address) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(address)));
            return 1;
        } catch (RuntimeException e) {
            return 0;
        }
    }

    /** Puts the app behind the others, as the button for the first screen does. */
    void behind() {
        runOnUiThread(() -> moveTaskToBack(true));
    }

    /** Whether the program is dark, so that the signs of the system are light. */
    void bars(boolean dark) {
        CmActivity.dark = dark;
        runOnUiThread(this::look);
    }

    /** Without the bars of the system, until somebody pulls them in. */
    void full(boolean full) {
        CmActivity.full = full;
        runOnUiThread(this::look);
    }

    private void look() {
        int flags = dark ? 0 : View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
        if (full) {
            flags |= View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
        }
        getWindow().getDecorView().setSystemUiVisibility(flags);
    }

    /** The program panicked. Returns when somebody has seen why. */
    void stopped(String why) {
        CountDownLatch seen = new CountDownLatch(1);
        runOnUiThread(() -> {
            try {
                new AlertDialog.Builder(this)
                        .setTitle(getApplicationInfo().loadLabel(getPackageManager()))
                        .setMessage(why)
                        .setPositiveButton(android.R.string.ok, null)
                        .setNeutralButton(android.R.string.copy, (dialog, button) -> copy(why))
                        .setOnDismissListener(dialog -> seen.countDown())
                        .show();
            } catch (RuntimeException e) {
                seen.countDown();
            }
        });
        try {
            seen.await();
        } catch (InterruptedException e) {
            // The process ends now anyway.
        }
    }
}
