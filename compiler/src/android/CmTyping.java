package cm.app;

import android.content.Context;
import android.text.Editable;
import android.text.InputType;
import android.text.Selection;
import android.text.SpannableStringBuilder;
import android.text.method.TextKeyListener;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

/**
 * What the keyboard on the screen types into: a copy of the line around the cursor of the program. Each change that
 * the keyboard makes to it, such as a word finished from a suggestion, a swipe or an accent, is told to the program as
 * the typing that leads to it. What the program changes itself is put into the copy.
 */
final class CmTyping extends View {
    /** Kinds of fields. {@link #ONE_LINE} may be added. */
    private static final int CODE = 0;
    private static final int PROSE = 1;
    /** Letters as they are typed, for a part that does not say what is around its cursor. */
    private static final int RAW = 2;
    private static final int SECRET = 3;
    private static final int ONE_LINE = 16;

    private final InputMethodManager keyboard;
    private final Editable copy = new SpannableStringBuilder();
    private long field;
    private int kind;
    /** The copy as the program knows it. */
    private String told = "";
    private int toldCursor;
    /** Changes told to the program so far, by the keyboard views before this one too. */
    private static int changes;
    private int batch;

    CmTyping(Context context) {
        super(context);
        keyboard = (InputMethodManager) context.getSystemService(Context.INPUT_METHOD_SERVICE);
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    /**
     * What takes text now.
     *
     * @param newField which field, to begin anew in another; 0 when none takes text
     * @param text the line around the cursor, or null for {@link #RAW}
     * @param cursor where the cursor is in it
     * @param seen how many of the changes the program had taken in by then
     * @param again call the keyboard up though it was called before: somebody put it away
     */
    void take(long newField, int newKind, String text, int cursor, int seen, boolean again) {
        if (newField == 0) {
            if (field != 0) {
                field = 0;
                hide();
                // One that is still on its way up does not hear that: once more, when it is there.
                settle();
            }
            return;
        }
        boolean begin = newField != field || newKind != kind;
        boolean call = field == 0 || again;
        field = newField;
        kind = newKind;
        // A change is on its way to the program: what it says is from before that.
        boolean late = seen != changes;
        if (begin || (!late && text != null && !(text.equals(told) && cursor == toldCursor))) {
            boolean sameText = !begin && text != null && text.equals(told);
            String line = text == null ? "" : text;
            if (!sameText) {
                copy.replace(0, copy.length(), line);
                BaseInputConnection.removeComposingSpans(copy);
            }
            Selection.setSelection(copy, Math.max(0, Math.min(cursor, copy.length())));
            told = copy.toString();
            toldCursor = Selection.getSelectionEnd(copy);
            if (sameText) {
                tellSelection();
            } else {
                keyboard.restartInput(this);
            }
        }
        if (call) {
            requestFocus();
            keyboard.showSoftInput(this, 0);
        }
    }

    private void hide() {
        keyboard.hideSoftInputFromWindow(getWindowToken(), 0);
    }

    /** A keyboard that is there with nothing to type into goes. */
    void settle() {
        postDelayed(() -> {
            if (field == 0) {
                hide();
            }
        }, 700);
    }

    private void tellSelection() {
        keyboard.updateSelection(this, Selection.getSelectionStart(copy), Selection.getSelectionEnd(copy),
                BaseInputConnection.getComposingSpanStart(copy), BaseInputConnection.getComposingSpanEnd(copy));
    }

    /** After the keyboard changed the copy: tells the program the difference. */
    private void changed() {
        if (batch > 0) {
            return;
        }
        String now = copy.toString();
        int cursor = Math.max(0, Selection.getSelectionEnd(copy));
        if (!now.equals(told)) {
            int start = 0;
            int shorter = Math.min(now.length(), told.length());
            while (start < shorter && now.charAt(start) == told.charAt(start)) {
                start++;
            }
            int end = 0;
            while (end < shorter - start
                    && now.charAt(now.length() - 1 - end) == told.charAt(told.length() - 1 - end)) {
                end++;
            }
            // Never half a character of two units, such as an emoji.
            if (start > 0 && Character.isHighSurrogate(now.charAt(start - 1))) {
                start--;
            }
            if (end > 0 && Character.isLowSurrogate(now.charAt(now.length() - end))) {
                end--;
            }
            int from = told.length() - end;
            int typedTo = now.length() - end;
            tell(now, cursor, steps(told, toldCursor, from), told.codePointCount(start, from),
                    now.substring(start, typedTo), steps(now, typedTo, cursor));
        } else if (cursor != toldCursor) {
            tell(now, cursor, steps(now, toldCursor, cursor), 0, "", 0);
        }
        tellSelection();
    }

    private void tell(String now, int cursor, int to, int deleted, String text, int then) {
        told = now;
        toldCursor = cursor;
        changes++;
        CmActivity.typed(changes, to, deleted, text, then);
    }

    private static int steps(String text, int from, int to) {
        return from <= to ? text.codePointCount(from, to) : -text.codePointCount(to, from);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        boolean one = (kind & ONE_LINE) != 0;
        info.inputType = InputType.TYPE_CLASS_TEXT | (one ? 0 : InputType.TYPE_TEXT_FLAG_MULTI_LINE);
        switch (kind & ~ONE_LINE) {
            case PROSE:
                info.inputType |= InputType.TYPE_TEXT_FLAG_AUTO_CORRECT | (one ? 0 : InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
                break;
            case SECRET:
                info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD;
                break;
            case RAW:
                info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
                        | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
                break;
            case CODE:
            default:
                info.inputType |= InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        }
        info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN
                | (one ? EditorInfo.IME_ACTION_DONE : EditorInfo.IME_ACTION_NONE | EditorInfo.IME_FLAG_NO_ENTER_ACTION);
        info.initialSelStart = Math.max(0, Selection.getSelectionStart(copy));
        info.initialSelEnd = Math.max(0, Selection.getSelectionEnd(copy));
        batch = 0;
        return new Typing();
    }

    private final class Typing extends BaseInputConnection {
        Typing() {
            super(CmTyping.this, true);
        }

        @Override
        public Editable getEditable() {
            return copy;
        }

        @Override
        public boolean beginBatchEdit() {
            batch++;
            return true;
        }

        @Override
        public boolean endBatchEdit() {
            if (batch > 0) {
                batch--;
            }
            changed();
            return batch > 0;
        }

        @Override
        public boolean commitText(CharSequence text, int cursor) {
            boolean done = super.commitText(text, cursor);
            changed();
            return done;
        }

        @Override
        public boolean setComposingText(CharSequence text, int cursor) {
            boolean done = super.setComposingText(text, cursor);
            changed();
            return done;
        }

        @Override
        public boolean setSelection(int start, int end) {
            boolean done = super.setSelection(start, end);
            changed();
            return done;
        }

        /** There is nothing to delete here, but the program may have something, such as the line above. */
        private boolean above(int before, int after) {
            boolean above = Selection.getSelectionEnd(copy) <= 0 && before > 0 && after == 0;
            if (above) {
                CmActivity.pressed(KeyEvent.KEYCODE_DEL, 0, 0);
            }
            return above;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            if (above(before, after)) {
                return true;
            }
            boolean done = super.deleteSurroundingText(before, after);
            changed();
            return done;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            if (above(before, after)) {
                return true;
            }
            boolean done = super.deleteSurroundingTextInCodePoints(before, after);
            changed();
            return done;
        }

        @Override
        public boolean performEditorAction(int action) {
            CmActivity.pressed(KeyEvent.KEYCODE_ENTER, 0, 0);
            return true;
        }

        @Override
        public boolean performContextMenuAction(int id) {
            int key = id == android.R.id.paste || id == android.R.id.pasteAsPlainText ? KeyEvent.KEYCODE_V
                    : id == android.R.id.copy ? KeyEvent.KEYCODE_C
                    : id == android.R.id.cut ? KeyEvent.KEYCODE_X
                    : id == android.R.id.selectAll ? KeyEvent.KEYCODE_A
                    : id == android.R.id.undo ? KeyEvent.KEYCODE_Z
                    : id == android.R.id.redo ? KeyEvent.KEYCODE_Y : 0;
            if (key != 0) {
                CmActivity.pressed(key, 0, KeyEvent.META_CTRL_ON);
            }
            return key != 0;
        }

        /** Some keyboards press keys. They go the way of the text, so that the order stays. */
        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            int key = event.getKeyCode();
            if (key == KeyEvent.KEYCODE_BACK) {
                return super.sendKeyEvent(event);
            }
            if (event.getAction() != KeyEvent.ACTION_DOWN) {
                return true;
            }
            int end = Selection.getSelectionEnd(copy);
            if (key == KeyEvent.KEYCODE_DEL && end > 0 && end == Selection.getSelectionStart(copy) && event.getMetaState() == 0) {
                // As in the fields of Android: a whole emoji goes at once.
                TextKeyListener.getInstance().backspace(CmTyping.this, copy, key, event);
                changed();
                return true;
            }
            int letter = event.getUnicodeChar();
            CmActivity.pressed(key, (letter & KeyCharacterMap.COMBINING_ACCENT) != 0 ? 0 : letter, event.getMetaState());
            return true;
        }
    }
}
