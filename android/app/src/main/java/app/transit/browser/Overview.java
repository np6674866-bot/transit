package app.transit.browser;

import android.app.AlertDialog;
import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Matrix;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.os.Build;
import android.text.Editable;
import android.text.InputType;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.PopupMenu;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** Alle Tabs als Kacheln mit Bild, zwei nebeneinander. */
final class Overview extends LinearLayout {
    interface Host {
        List<Tab> tabs();
        Tab active();
        void open(Tab tab);
        void close(Tab tab);
        void fresh(boolean secret);
        void closeAll(boolean secret);
        void turned();
    }

    private final Host host;
    private final LinearLayout grid;
    private final ScrollView scroll;
    private final EditText search;
    private final TextView empty, count;
    private final View normal, hidden;
    private final int ground, card, field, text, soft, accent, onAccent;
    private boolean secret;

    Overview(Context c, Host host, boolean secret) {
        super(c);
        this.host = host;
        this.secret = secret;
        if (Build.VERSION.SDK_INT >= 31) {
            // Farben passend zum Hintergrundbild des Handys, wie bei anderen Apps.
            ground = mix(c.getColor(android.R.color.system_neutral1_900), Color.BLACK, .28f);
            card = c.getColor(android.R.color.system_neutral2_800);
            field = c.getColor(android.R.color.system_neutral2_800);
            text = c.getColor(android.R.color.system_neutral1_100);
            soft = c.getColor(android.R.color.system_neutral2_300);
            accent = c.getColor(android.R.color.system_accent1_200);
            onAccent = c.getColor(android.R.color.system_accent1_800);
        } else {
            ground = 0xff0b0d13; card = 0xff232836; field = 0xff1c202b; text = 0xffeceae4; soft = 0xff9a9ca6; accent = 0xff93a4ff; onAccent = 0xff101a4d;
        }
        setOrientation(VERTICAL);
        setBackgroundColor(ground);
        setClickable(true);

        // Oben: normale oder private Tabs.
        LinearLayout pick = new LinearLayout(c);
        pick.setPadding(dp(4), dp(4), dp(4), dp(4));
        pick.setBackground(round(field, 22));
        count = label("", 12, text);
        count.setGravity(Gravity.CENTER);
        count.setTypeface(null, Typeface.BOLD);
        FrameLayout first = new FrameLayout(c);
        first.addView(count, new FrameLayout.LayoutParams(dp(22), dp(22), Gravity.CENTER));
        first.setContentDescription(L.t("Tabs"));
        ImageView second = icon(R.drawable.z_mask, L.t("Private Tabs"), text);
        normal = first;
        hidden = second;
        first.setOnClickListener(v -> choose(false));
        second.setOnClickListener(v -> choose(true));
        pick.addView(first, new LayoutParams(dp(44), dp(40)));
        pick.addView(second, new LayoutParams(dp(44), dp(40)));
        LayoutParams top = new LayoutParams(-2, -2);
        top.gravity = Gravity.CENTER_HORIZONTAL;
        top.setMargins(0, dp(8), 0, dp(12));
        addView(pick, top);

        search = new EditText(c);
        search.setHint(L.t("In Tabs suchen"));
        search.setHintTextColor(soft);
        search.setTextColor(text);
        search.setTextSize(16);
        search.setSingleLine(true);
        search.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        search.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        search.setBackground(round(field, 24));
        search.setPadding(dp(18), 0, dp(18), 0);
        search.setOnEditorActionListener((v, a, e) -> { keyboard(false); return true; });
        search.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int n) { }
            @Override public void onTextChanged(CharSequence s, int a, int b, int n) { }
            @Override public void afterTextChanged(Editable s) { fill(); }
        });
        LayoutParams wide = new LayoutParams(-1, dp(46));
        wide.setMargins(dp(16), 0, dp(16), dp(10));
        addView(search, wide);

        scroll = new ScrollView(c);
        scroll.setVerticalScrollBarEnabled(false);
        scroll.setClipToPadding(false);
        FrameLayout inside = new FrameLayout(c);
        grid = new LinearLayout(c);
        grid.setOrientation(VERTICAL);
        grid.setPadding(dp(8), dp(4), dp(8), dp(8));
        inside.addView(grid, new FrameLayout.LayoutParams(-1, -2));
        empty = label("", 15, soft);
        empty.setGravity(Gravity.CENTER);
        inside.addView(empty, new FrameLayout.LayoutParams(-1, dp(220)));
        scroll.addView(inside);
        addView(scroll, new LayoutParams(-1, 0, 1));

        // Unten: neuer Tab in der Mitte, Weiteres rechts.
        FrameLayout foot = new FrameLayout(c);
        ImageView plus = icon(R.drawable.z_plus, L.t("Neuer Tab"), onAccent);
        plus.setBackground(new RippleDrawable(ColorStateList.valueOf(0x33000000), round(accent, 15), round(Color.WHITE, 15)));
        plus.setOnClickListener(v -> host.fresh(this.secret));
        foot.addView(plus, new FrameLayout.LayoutParams(dp(52), dp(50), Gravity.CENTER));
        ImageView more = icon(R.drawable.z_more, L.t("Weitere Befehle"), text);
        more.setOnClickListener(this::menu);
        FrameLayout.LayoutParams right = new FrameLayout.LayoutParams(dp(48), dp(48), Gravity.END | Gravity.CENTER_VERTICAL);
        right.setMarginEnd(dp(8));
        foot.addView(more, right);
        addView(foot, new LayoutParams(-1, dp(66)));
        fill();
        toActive();
    }

    int ground() { return ground; }

    boolean secret() { return secret; }

    private int dp(float n) { return Math.round(n * getResources().getDisplayMetrics().density); }

    static int mix(int a, int b, float part) {
        return Color.rgb(Math.round(Color.red(a) * (1 - part) + Color.red(b) * part), Math.round(Color.green(a) * (1 - part) + Color.green(b) * part),
            Math.round(Color.blue(a) * (1 - part) + Color.blue(b) * part));
    }

    private GradientDrawable round(int color, float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(radius));
        return d;
    }

    private TextView label(String s, float size, int color) {
        TextView v = new TextView(getContext());
        v.setText(s);
        v.setTextSize(size);
        v.setTextColor(color);
        return v;
    }

    private ImageView icon(int picture, String what, int color) {
        ImageView v = new ImageView(getContext());
        v.setImageResource(picture);
        v.setColorFilter(color);
        v.setScaleType(ImageView.ScaleType.CENTER);
        v.setContentDescription(what);
        v.setBackground(new RippleDrawable(ColorStateList.valueOf(0x33ffffff), null, round(Color.WHITE, 24)));
        return v;
    }

    private void keyboard(boolean on) {
        InputMethodManager m = (InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
        if (!on) { m.hideSoftInputFromWindow(getWindowToken(), 0); search.clearFocus(); }
    }

    private void choose(boolean secret) {
        this.secret = secret;
        host.turned();
        fill();
        toActive();
    }

    private List<Tab> shown() {
        String[] words = search.getText().toString().trim().toLowerCase(Locale.ROOT).split("\\s+");
        List<Tab> out = new ArrayList<>();
        for (Tab t : host.tabs()) {
            if (t.secret != secret) continue;
            String hay = (t.name() + " " + (Pages.internal(t.address()) ? "" : t.address())).toLowerCase(Locale.ROOT);
            boolean fits = true;
            for (String w : words) fits &= hay.contains(w);
            if (fits) out.add(t);
        }
        return out;
    }

    private void fill() {
        int open = 0;
        for (Tab t : host.tabs()) if (!t.secret) open++;
        count.setText(open > 99 ? ":D" : String.valueOf(open));
        GradientDrawable box = round(Color.TRANSPARENT, 6);
        box.setStroke(dp(1.7f), text);
        count.setBackground(box);
        int chosen = mix(field, text, .14f);
        normal.setBackground(secret ? null : round(chosen, 18));
        hidden.setBackground(secret ? round(chosen, 18) : null);

        grid.removeAllViews();
        List<Tab> list = shown();
        empty.setText(search.length() > 0 ? L.t("Kein Tab passt dazu") : secret ? L.t("Keine privaten Tabs offen") : "");
        empty.setVisibility(list.isEmpty() ? VISIBLE : GONE);
        for (int i = 0; i < list.size(); i += 2) {
            LinearLayout line = new LinearLayout(getContext());
            line.addView(tile(list.get(i)), cell());
            line.addView(i + 1 < list.size() ? tile(list.get(i + 1)) : new View(getContext()), cell());
            grid.addView(line);
        }
    }

    private LayoutParams cell() {
        LayoutParams p = new LayoutParams(0, -2, 1);
        p.setMargins(dp(8), dp(8), dp(8), dp(8));
        return p;
    }

    private View tile(Tab tab) {
        boolean on = tab == host.active();
        LinearLayout t = new LinearLayout(getContext());
        t.setOrientation(VERTICAL);
        t.setBackground(new RippleDrawable(ColorStateList.valueOf(0x22ffffff), round(on ? accent : card, 22), round(Color.WHITE, 22)));
        t.setPadding(dp(4), 0, dp(4), dp(4));
        t.setContentDescription(tab.name() + (on ? L.t(", offen") : ""));
        t.setOnClickListener(v -> { keyboard(false); host.open(tab); });

        LinearLayout head = new LinearLayout(getContext());
        head.setGravity(Gravity.CENTER_VERTICAL);
        ImageView face = new ImageView(getContext());
        if (tab.icon != null) face.setImageBitmap(tab.icon);
        else {
            face.setImageResource(tab.secret ? R.drawable.z_mask : Pages.internal(tab.address()) ? R.drawable.z_home : R.drawable.z_globe);
            face.setColorFilter(on ? onAccent : text);
        }
        LayoutParams small = new LayoutParams(dp(20), dp(20));
        small.setMargins(dp(9), 0, dp(9), 0);
        head.addView(face, small);
        TextView name = label(tab.name(), 14.5f, on ? onAccent : text);
        name.setSingleLine(true);
        name.setTypeface(null, Typeface.BOLD);
        // Langes läuft weich aus, statt mit Punkten zu enden.
        name.setHorizontalFadingEdgeEnabled(true);
        name.setFadingEdgeLength(dp(26));
        name.setEllipsize(TextUtils.TruncateAt.MARQUEE);
        head.addView(name, new LayoutParams(0, -2, 1));
        ImageView shut = icon(R.drawable.z_close, L.t("Tab schließen"), on ? onAccent : text);
        shut.setOnClickListener(v -> {
            int at = scroll.getScrollY();
            host.close(tab);
            fill();
            scroll.post(() -> scroll.scrollTo(0, at));
        });
        head.addView(shut, new LayoutParams(dp(42), dp(42)));
        t.addView(head, new LayoutParams(-1, dp(44)));

        FrameLayout stage = new FrameLayout(getContext()) {
            // Etwas höher als breit, wie der obere Teil einer Seite auf dem Handy.
            @Override protected void onMeasure(int w, int h) { super.onMeasure(w, MeasureSpec.makeMeasureSpec(MeasureSpec.getSize(w) * 118 / 100, MeasureSpec.EXACTLY)); }
        };
        stage.setBackground(round(mix(ground, card, .35f), 18));
        stage.setClipToOutline(true);
        Bitmap b = tab.picture(getContext());
        if (b != null) {
            ImageView picture = new ImageView(getContext());
            picture.setScaleType(ImageView.ScaleType.MATRIX);
            picture.setImageBitmap(b);
            picture.addOnLayoutChangeListener((v, l, top, r, bottom, a, bb, cc, d) -> {
                Matrix m = new Matrix();
                float scale = Math.max((r - l) / (float) b.getWidth(), (bottom - top) / (float) b.getHeight());
                m.setScale(scale, scale);
                picture.setImageMatrix(m);
            });
            stage.addView(picture, new FrameLayout.LayoutParams(-1, -1));
        } else {
            // Noch kein Bild: angedeutete Zeilen.
            LinearLayout lines = new LinearLayout(getContext());
            lines.setOrientation(VERTICAL);
            lines.setGravity(Gravity.CENTER);
            for (float part : new float[] {.8f, .8f, .5f}) {
                View bar = new View(getContext());
                bar.setBackground(round(card, 4));
                LinearLayout row = new LinearLayout(getContext());
                row.addView(bar, new LayoutParams(0, dp(20), part));
                row.addView(new View(getContext()), new LayoutParams(0, 1, .8f - part + .001f));
                LayoutParams p = new LayoutParams(-1, -2);
                p.setMargins(dp(18), dp(5), dp(18), dp(5));
                lines.addView(row, p);
            }
            stage.addView(lines, new FrameLayout.LayoutParams(-1, -1));
        }
        t.addView(stage, new LayoutParams(-1, -2));
        return t;
    }

    /** Der offene Tab soll gleich zu sehen sein. */
    private void toActive() {
        int at = shown().indexOf(host.active());
        if (at < 0) return;
        scroll.post(() -> {
            View line = grid.getChildAt(at / 2);
            if (line != null) scroll.scrollTo(0, Math.max(0, line.getBottom() - scroll.getHeight() + dp(12)));
        });
    }

    private void menu(View at) {
        PopupMenu m = new PopupMenu(getContext(), at, Gravity.END);
        m.getMenu().add(0, 1, 0, L.t("Neuer privater Tab"));
        int n = 0;
        for (Tab t : host.tabs()) if (t.secret == secret) n++;
        int all = n;
        if (n > 0) m.getMenu().add(0, 2, 1, secret ? L.t("Private Tabs schließen") : L.t("Alle Tabs schließen"));
        m.setOnMenuItemClickListener(i -> {
            if (i.getItemId() == 1) host.fresh(true);
            else new AlertDialog.Builder(getContext()).setMessage(all == 1 ? L.t("Diesen Tab schließen?") : secret ? L.t("Alle {0} privaten Tabs schließen?", all) : L.t("Alle {0} Tabs schließen?", all))
                .setNegativeButton(L.t("Abbrechen"), null).setPositiveButton(L.t("Schließen"), (d, w) -> host.closeAll(secret)).show();
            return true;
        });
        m.show();
    }
}
