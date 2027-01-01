package app.transit.browser;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.DownloadManager;
import android.app.PictureInPictureParams;
import android.app.role.RoleManager;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ShortcutInfo;
import android.content.pm.ShortcutManager;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.Icon;
import android.graphics.drawable.RippleDrawable;
import android.content.res.ColorStateList;
import android.net.ConnectivityManager;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.text.Editable;
import android.text.InputType;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.util.Rational;
import android.view.Gravity;
import android.view.PixelCopy;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.webkit.CookieManager;
import android.webkit.GeolocationPermissions;
import android.webkit.HttpAuthHandler;
import android.webkit.JavascriptInterface;
import android.webkit.MimeTypeMap;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ServiceWorkerClient;
import android.webkit.ServiceWorkerController;
import android.webkit.SslErrorHandler;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;
import androidx.webkit.JavaScriptReplyProxy;
import androidx.webkit.ProfileStore;
import androidx.webkit.UserAgentMetadata;
import androidx.webkit.WebSettingsCompat;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Consumer;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Der Browser: Leiste unten, darüber die Seite. */
@SuppressWarnings("deprecation")
public class MainActivity extends Activity {
    private static final int GROUND = 0xff0b0d13, STRIP = 0xff10131b, FIELD = 0xff05070c, RAISED = 0xff1c202b, TEXT = 0xffeceae4,
        MUTED = 0xff9a9ca6, FOCUS = 0xff5b74f5, LINE = 0xff2b303d;
    private static final int ASK_FILE = 1, ASK_PERMISSION = 2, ASK_ROLE = 3;
    /** So viele Seiten bleiben höchstens gleichzeitig geladen. */
    private static final int ALIVE = 5;
    private static final String PRIVATE = "privat";
    /** Eigene große Skripte dieser Websites laufen vor allem anderen. */
    private static final String[][] SITES = {
        {"m.youtube.com", "https://m.youtube.com"}, {"www.youtube.com", "https://www.youtube.com"},
        {"music.youtube.com", "https://music.youtube.com"}, {"www.youtube-nocookie.com", "https://www.youtube-nocookie.com"},
        {"twitch.tv", "https://*.twitch.tv"},
    };

    private final Handler main = new Handler(Looper.getMainLooper());
    private final List<Tab> tabs = new ArrayList<>();
    private Tab active;
    private Store store;
    private FrameLayout root, pageArea;
    private LinearLayout body, bar, hintBox, findBar;
    private EditText address;
    private TextView count, blockedCount;
    private ImageView shield, translate, spinner;
    private ProgressBar progress;
    private Overview tabSheet;
    private View custom;
    private WebChromeClient.CustomViewCallback customDone;
    private boolean typing;
    private boolean unseen, started;
    private ValueCallback<Uri[]> fileAnswer;
    private Consumer<Boolean> permissionAnswer;
    private String updateState = "";
    private Updates.Found update;
    private int userAgentTrim;

    boolean isApp() { return false; }

    // --- Leben ------------------------------------------------------------------------------------

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        store = Store.get(this);
        if ((getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0) WebView.setWebContentsDebuggingEnabled(true);
        L.set(this, store.settings.optString("language", "auto"));
        Kern.start(new java.io.File(getFilesDir(), "listen").getPath(), kernSettings());
        WebView.startSafeBrowsing(this, null);
        guardWorkers(ServiceWorkerController.getInstance());
        build();
        if (isApp()) {
            Tab tab = new Tab(String.valueOf(getIntent().getData()), false);
            tabs.add(tab);
            show(tab);
            describeTask(getIntent().getStringExtra("name"), null);
            return;
        }
        JSONArray saved = store.session.optJSONArray("tabs");
        for (int i = 0; saved != null && i < saved.length(); i++) {
            JSONObject t = saved.optJSONObject(i);
            Tab tab = new Tab(t.optString("url"), false);
            tab.title = t.optString("title");
            tab.desktop = t.optBoolean("desktop");
            if (!t.optString("key").isEmpty()) tab.key = t.optString("key");
            tabs.add(tab);
        }
        int at = store.session.optInt("active");
        if (!open(getIntent())) {
            if (tabs.isEmpty()) newTab(Pages.url("home"), false);
            else show(tabs.get(Math.max(0, Math.min(at, tabs.size() - 1))));
        }
        main.postDelayed(this::routine, 20_000);
    }

    /** Selten nötige Arbeit, die den Start nicht aufhalten soll. */
    private void routine() {
        if (isDestroyed()) return;
        long day = 86_400_000, now = System.currentTimeMillis();
        if (now - store.settings.optLong("lists_at") > day) {
            store.set("lists_at", now);
            boolean twitch = store.on("twitch_updates", false);
            new Thread(() -> Kern.update(twitch)).start();
        }
        if (store.on("updates", true)) lookForUpdate(false);
        tidyPictures();
    }

    private void tidyPictures() {
        Set<String> keys = new HashSet<>();
        for (Tab t : tabs) keys.add(t.key);
        Tab.tidy(this, keys);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        if (!isApp()) open(intent);
    }

    /** Öffnet einen Link aus einer anderen App. */
    private boolean open(Intent intent) {
        if (intent == null || (intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return false;
        String url = intent.getDataString();
        if (Intent.ACTION_WEB_SEARCH.equals(intent.getAction())) url = store.resolve(String.valueOf(intent.getStringExtra("query")));
        if (url == null || !url.matches("(?i)https?://.*")) return false;
        intent.setData(null);
        closeSheets();
        newTab(url, false);
        return true;
    }

    @Override protected void onPause() {
        super.onPause();
        save();
    }

    @Override protected void onStart() { super.onStart(); started = true; }

    @Override protected void onStop() { super.onStop(); started = false; }

    private final Runnable saver = this::save;

    /** Android darf die App jederzeit beenden; darum nicht erst beim Verlassen sichern. */
    private void saveSoon() {
        main.removeCallbacks(saver);
        main.postDelayed(saver, 800);
    }

    private void save() {
        store.saveHistory();
        if (isApp()) return;
        JSONArray out = new JSONArray();
        int at = 0;
        for (Tab t : tabs) {
            if (t.secret) continue;
            if (t == active) at = out.length();
            try { out.put(new JSONObject().put("url", t.address()).put("title", t.title).put("desktop", t.desktop).put("key", t.key)); }
            catch (JSONException ignored) { }
        }
        store.saveSession(out, at);
    }

    @Override protected void onDestroy() {
        main.removeCallbacksAndMessages(null);
        for (Tab t : tabs) unload(t, false);
        dropPrivateData();
        super.onDestroy();
    }

    @Override public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level >= TRIM_MEMORY_RUNNING_CRITICAL && level != TRIM_MEMORY_UI_HIDDEN) for (Tab t : tabs) if (t != active) unload(t, true);
    }

    // --- Oberfläche -----------------------------------------------------------------------------------

    int dp(float n) { return Math.round(n * getResources().getDisplayMetrics().density); }

    private GradientDrawable round(int color, float radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(radius));
        return d;
    }

    private ImageView button(int icon, String label, View.OnClickListener click) {
        ImageView v = new ImageView(this);
        v.setImageResource(icon);
        v.setScaleType(ImageView.ScaleType.CENTER);
        v.setContentDescription(label);
        v.setBackground(new RippleDrawable(ColorStateList.valueOf(0x33ffffff), null, round(Color.WHITE, 24)));
        v.setOnClickListener(click);
        return v;
    }

    private TextView text(String s, float size, int color) {
        TextView v = new TextView(this);
        v.setText(s);
        v.setTextSize(size);
        v.setTextColor(color);
        return v;
    }

    private void build() {
        root = new FrameLayout(this) {
            // Erfährt die Seite, dass niemand mehr hinsieht, hält sie den Ton an. Solange welcher
            // läuft, bleibt sie darum im Glauben, sichtbar zu sein.
            @Override public void dispatchWindowVisibilityChanged(int how) {
                unseen = how != View.VISIBLE;
                if (unseen && active != null && Audio.playing(active) && store.on("background_audio", true)) return;
                super.dispatchWindowVisibilityChanged(how);
            }
        };
        root.setBackgroundColor(GROUND);
        body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        pageArea = new FrameLayout(this);
        // Verschwindet eine Seite, fällt der Fokus hierher und nicht in die Adressleiste.
        pageArea.setFocusableInTouchMode(true);
        pageArea.setDefaultFocusHighlightEnabled(false);
        spinner = new ImageView(this);
        spinner.setImageResource(R.drawable.z_reload);
        spinner.setScaleType(ImageView.ScaleType.CENTER);
        spinner.setBackground(round(RAISED, 21));
        spinner.setElevation(dp(6));
        spinner.setVisibility(View.GONE);
        pageArea.addView(spinner, new FrameLayout.LayoutParams(dp(42), dp(42), Gravity.TOP | Gravity.CENTER_HORIZONTAL));
        body.addView(pageArea, new LinearLayout.LayoutParams(-1, 0, 1));

        hintBox = new LinearLayout(this);
        hintBox.setOrientation(LinearLayout.VERTICAL);
        hintBox.setBackgroundColor(STRIP);
        hintBox.setVisibility(View.GONE);
        body.addView(hintBox, new LinearLayout.LayoutParams(-1, -2));

        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setMax(100);
        progress.setProgressTintList(ColorStateList.valueOf(FOCUS));
        progress.setProgressBackgroundTintList(ColorStateList.valueOf(STRIP));
        progress.setVisibility(View.INVISIBLE);
        body.addView(progress, new LinearLayout.LayoutParams(-1, dp(2)));

        bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(STRIP);
        bar.setPadding(dp(6), dp(6), dp(6), dp(6));
        LinearLayout field = new LinearLayout(this);
        field.setGravity(Gravity.CENTER_VERTICAL);
        GradientDrawable frame = round(FIELD, 22);
        frame.setStroke(dp(1), LINE);
        field.setBackground(frame);

        FrameLayout guard = new FrameLayout(this);
        shield = button(R.drawable.z_shield, L.t("Werbeblocker"), v -> shieldSheet());
        guard.addView(shield, new FrameLayout.LayoutParams(dp(42), dp(42)));
        blockedCount = text("", 9, TEXT);
        blockedCount.setPadding(dp(3), 0, dp(3), 0);
        blockedCount.setBackground(round(FOCUS, 7));
        FrameLayout.LayoutParams corner = new FrameLayout.LayoutParams(-2, dp(13), Gravity.TOP | Gravity.END);
        corner.setMargins(0, dp(5), dp(3), 0);
        guard.addView(blockedCount, corner);
        field.addView(guard);

        address = new EditText(this);
        address.setBackground(null);
        address.setTextColor(TEXT);
        address.setHintTextColor(MUTED);
        address.setHint(L.t("Suchen oder Adresse"));
        address.setTextSize(15);
        address.setSingleLine(true);
        address.setSelectAllOnFocus(true);
        address.setPadding(0, 0, dp(14), 0);
        address.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        address.setImeOptions(EditorInfo.IME_ACTION_GO | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        address.setOnEditorActionListener((v, a, e) -> { go(address.getText().toString()); return true; });
        address.setOnFocusChangeListener((v, on) -> focusAddress(on));
        address.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) { }
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) { }
            @Override public void afterTextChanged(Editable s) { if (typing) hints(s.toString()); }
        });
        field.addView(address, new LinearLayout.LayoutParams(0, dp(44), 1));
        translate = button(R.drawable.z_translate, L.t("Übersetzen"), v -> { if (active.translated != null) stopTranslation(active); else translateFrom(active, active.lang); });
        translate.setOnLongClickListener(v -> { translateSheet(); return true; });
        translate.setVisibility(View.GONE);
        field.addView(translate, new LinearLayout.LayoutParams(dp(42), dp(42)));
        bar.addView(button(R.drawable.z_home, L.t("Startseite"), v -> load(active, Pages.url("home"))), new LinearLayout.LayoutParams(dp(44), dp(44)));
        bar.addView(field, new LinearLayout.LayoutParams(0, dp(44), 1));

        count = text("1", 12, TEXT);
        count.setGravity(Gravity.CENTER);
        count.setTypeface(null, android.graphics.Typeface.BOLD);
        GradientDrawable box = round(Color.TRANSPARENT, 6);
        box.setStroke(dp(1.7f), TEXT);
        FrameLayout tabsButton = new FrameLayout(this);
        label(tabsButton, "Tabs");
        tabsButton.setBackground(new RippleDrawable(ColorStateList.valueOf(0x33ffffff), null, round(Color.WHITE, 24)));
        count.setBackground(box);
        tabsButton.addView(count, new FrameLayout.LayoutParams(dp(22), dp(22), Gravity.CENTER));
        tabsButton.setOnClickListener(v -> showTabs());
        bar.addView(tabsButton, new LinearLayout.LayoutParams(dp(46), dp(44)));
        bar.addView(button(R.drawable.z_more, L.t("Menü"), v -> menu()), new LinearLayout.LayoutParams(dp(42), dp(44)));
        label(shield, "Werbeblocker");
        label(bar.getChildAt(0), "Startseite");
        label(bar.getChildAt(bar.getChildCount() - 1), "Menü");
        if (isApp()) bar.setVisibility(View.GONE);
        body.addView(bar, new LinearLayout.LayoutParams(-1, -2));
        root.addView(body, new FrameLayout.LayoutParams(-1, -1));

        // Unter Status- und Navigationsleiste freihalten; die Tastatur schiebt alles hoch.
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                Insets in = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                body.setPadding(in.left, in.top, in.right, in.bottom);
                if (tabSheet != null) tabSheet.setPadding(in.left, in.top, in.right, in.bottom);
                return WindowInsets.CONSUMED;
            }
            body.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(), insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            if (tabSheet != null) tabSheet.setPadding(body.getPaddingLeft(), body.getPaddingTop(), body.getPaddingRight(), body.getPaddingBottom());
            return insets.consumeSystemWindowInsets();
        });
        setContentView(root);
        if (Build.VERSION.SDK_INT >= 30) getWindow().setDecorFitsSystemWindows(false);
        getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        getWindow().setStatusBarColor(GROUND);
        getWindow().setNavigationBarColor(STRIP);
    }

    private void toast(String s) { Toast.makeText(this, s, Toast.LENGTH_SHORT).show(); }

    // --- Adressleiste ------------------------------------------------------------------------------------

    private void focusAddress(boolean on) {
        typing = on;
        if (on) {
            translate.setVisibility(View.GONE);
            String url = active == null ? "" : active.address();
            address.setText(Pages.internal(url) ? "" : url);
            address.selectAll();
        } else {
            hintBox.setVisibility(View.GONE);
            ((InputMethodManager) getSystemService(INPUT_METHOD_SERVICE)).hideSoftInputFromWindow(address.getWindowToken(), 0);
            refresh();
        }
    }

    private void hints(String input) {
        hintBox.removeAllViews();
        List<Store.Hint> found = store.hints(input);
        // Das Wichtigste steht unten, direkt über der Leiste und damit beim Daumen.
        for (int i = found.size() - 1; i >= 0; i--) {
            Store.Hint h = found.get(i);
            hintBox.addView(row(R.drawable.z_globe, h.title(), Store.shorten(h.url()), v -> go(h.url())));
        }
        if (!input.isBlank()) hintBox.addView(row(R.drawable.z_search, input.trim(), Store.asUrl(input) != null ? L.t("Öffnen") : L.t("Suchen"), v -> go(input)));
        hintBox.setVisibility(hintBox.getChildCount() > 0 ? View.VISIBLE : View.GONE);
    }

    private void go(String input) {
        if (input.isBlank()) return;
        String url = store.resolve(input);
        leaveAddress();
        load(active, url);
    }

    private void leaveAddress() {
        address.clearFocus();
        if (active.view != null) active.view.requestFocus();
    }

    /** Bringt Leiste und Knöpfe auf den Stand des offenen Tabs. */
    private void refresh() {
        if (active == null) return;
        String url = active.address();
        if (!typing) {
            String host = Uri.parse(url).getHost();
            address.setText(Pages.internal(url) ? "" : host == null ? url : host.replaceFirst("^(www|m)\\.", ""));
            address.setHint(Pages.is(url, "history") ? L.t("Verlauf") : Pages.is(url, "bookmarks") ? L.t("Lesezeichen") : Pages.is(url, "einstellungen") ? L.t("Einstellungen")
                : active.secret ? L.t("Privat suchen") : L.t("Suchen oder Adresse"));
        }
        int n = 0;
        for (Tab t : tabs) if (t.secret == active.secret) n++;
        count.setText(n > 99 ? ":D" : String.valueOf(n));
        bar.setBackgroundColor(active.secret ? 0xff241c3d : STRIP);
        colorBars();
        shield.setAlpha(Kern.active(url) && !Pages.internal(url) ? 1f : .4f);
        int blocked = active.blocked.get();
        blockedCount.setVisibility(blocked > 0 ? View.VISIBLE : View.GONE);
        blockedCount.setText(blocked > 999 ? "999+" : String.valueOf(blocked));
        progress.setVisibility(active.loading ? View.VISIBLE : View.INVISIBLE);
        progress.setProgress(active.progress);
        translate.setVisibility(!typing && (active.lang != null || active.translated != null) ? View.VISIBLE : View.GONE);
        translate.setColorFilter(active.translated != null ? 0xff93a4ff : TEXT);
        translate.setContentDescription(active.translated != null ? L.t("Original zeigen") : L.t("Übersetzen"));
        translate.setAlpha(active.translated != null && learning != null ? .45f : 1f);
        protect();
    }

    /** Privates erscheint weder auf Bildschirmfotos noch in Androids App-Übersicht. */
    private void protect() {
        if (active != null && active.secret || tabSheet != null && tabSheet.secret()) getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
    }

    // --- Tabs -----------------------------------------------------------------------------------------------

    private Tab newTab(String url, boolean secret) {
        Tab tab = new Tab(url, secret);
        if (active != null) tab.opener = active.id;
        int at = active == null ? tabs.size() : tabs.indexOf(active) + 1;
        tabs.add(at, tab);
        show(tab);
        return tab;
    }

    private void show(Tab tab) {
        if (active != null && active != tab && active.view != null) {
            active.used = System.currentTimeMillis();
            if (tabSheet == null && tabs.contains(active)) photograph(active, null);
            active.view.onPause();
            pageArea.removeView(active.view);
        }
        active = tab;
        if (tab.view == null) wake(tab);
        if (tab.view.getParent() == null) pageArea.addView(tab.view, 0, new FrameLayout.LayoutParams(-1, -1));
        settle();
        latestPage = tab.address();
        tab.view.onResume();
        tab.view.requestFocus();
        typing = false;
        refresh();
        saveSoon();
        // Die am längsten unbenutzten Seiten geben ihren Speicher her; sie laden beim Öffnen neu.
        List<Tab> alive = new ArrayList<>();
        for (Tab t : tabs) if (t.view != null && t != active) alive.add(t);
        alive.sort((a, b) -> Long.compare(a.used, b.used));
        for (int i = 0; i < alive.size() - ALIVE + 1; i++) unload(alive.get(i), true);
    }

    private void unload(Tab tab, boolean keep) {
        if (tab.view == null) return;
        if (keep && !Pages.internal(tab.url) && tab.failed == null) {
            Bundle b = new Bundle();
            if (tab.view.saveState(b) != null) tab.saved = b;
        }
        Audio.drop(tab);
        pageArea.removeView(tab.view);
        tab.view.stopLoading();
        tab.view.destroy();
        tab.view = null;
        tab.loading = false;
    }

    private void wake(Tab tab) {
        tab.view = makeView(tab);
        if (tab.saved != null) {
            Bundle b = tab.saved;
            tab.saved = null;
            tab.page = tab.url;
            if (tab.view.restoreState(b) != null) return;
        }
        load(tab, tab.address());
    }

    private void close(Tab tab) {
        int i = tabs.indexOf(tab);
        if (i < 0) return;
        if (isApp()) { finishAndRemoveTask(); return; }
        tabs.remove(tab);
        // Erst den nächsten Tab zeigen, dann den alten auflösen: So gibt es immer einen offenen.
        if (tab == active) {
            if (custom != null) leaveFullscreen();
            if (tabs.isEmpty()) newTab(Pages.url("home"), false);
            else {
                Tab next = null;
                for (Tab t : tabs) if (t.id == tab.opener) next = t;
                if (next == null) for (Tab t : tabs) if (t.secret == tab.secret) next = t;
                show(next != null ? next : tabs.get(Math.min(i, tabs.size() - 1)));
            }
        }
        unload(tab, false);
        tidyPictures();
        boolean secrets = false;
        for (Tab t : tabs) secrets |= t.secret;
        if (tab.secret && !secrets) dropPrivateData();
        refresh();
        saveSoon();
    }

    private void dropPrivateData() {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) return;
        main.postDelayed(() -> {
            // Geht erst, wenn keine Ansicht das Profil mehr benutzt; sonst beim nächsten Mal.
            try { ProfileStore.getInstance().deleteProfile(PRIVATE); } catch (IllegalStateException | IllegalArgumentException ignored) { }
        }, 500);
    }

    // --- Herunterziehen zum Neuladen ----------------------------------------------------------------------

    /** So weit muss der Finger ziehen, damit beim Loslassen neu geladen wird. */
    private float enough() { return dp(150); }

    private void pull(Tab tab, float distance) {
        if (tab != active || Pages.internal(tab.address()) || custom != null) return;
        float part = Math.min(1.25f, distance / enough());
        boolean ready = part >= 1;
        if (ready && spinner.getTag() == null) spinner.performHapticFeedback(android.view.HapticFeedbackConstants.CLOCK_TICK);
        spinner.setTag(ready ? "bereit" : null);
        spinner.animate().cancel();
        spinner.setVisibility(View.VISIBLE);
        spinner.setAlpha(Math.min(1, part * 1.4f));
        spinner.setTranslationY(-dp(42) + part * dp(84));
        spinner.setRotation(part * 300);
        spinner.setColorFilter(ready ? 0xff93a4ff : TEXT);
    }

    private void release(Tab tab, float distance) {
        if (tab != active || spinner.getVisibility() != View.VISIBLE) return;
        if (distance < enough() || Pages.internal(tab.address())) {
            spinner.animate().translationY(-dp(42)).alpha(0).setDuration(160).withEndAction(this::settle);
            return;
        }
        load(tab, tab.address());
        spinner.animate().translationY(dp(20)).rotationBy(1080).setDuration(1500).withEndAction(this::settle);
    }

    private void settle() {
        spinner.animate().cancel();
        spinner.setVisibility(View.GONE);
        spinner.setTag(null);
    }

    // --- Übersetzen -----------------------------------------------------------------------------------------

    /** Sprache, deren Paket gerade geladen wird. */
    private String learning;

    private String languageName(String code) {
        try {
            JSONArray all = new JSONArray(Kern.languages());
            for (int i = 0; i < all.length(); i++) if (all.getJSONArray(i).getString(0).equals(code)) return all.getJSONArray(i).getString(1);
        } catch (JSONException ignored) { }
        return code;
    }

    private static String site(String url) {
        String host = Uri.parse(url).getHost();
        return host == null ? "" : host.replaceFirst("^(www|m)\\.", "");
    }

    /** Eine Seite hat eine Textprobe geschickt; sie bleibt auf dem Handy. */
    private void heardLanguage(Tab tab, JSONObject m) {
        String page = tab.page;
        new Thread(() -> {
            String found = Kern.language(m.optString("lang"), m.optString("sample"));
            main.post(() -> {
                if (isDestroyed() || !page.equals(tab.page) || tab.translated != null || (found == null && tab.lang != null)) return;
                tab.lang = found;
                if (tab == active) refresh();
                if (found == null) return;
                // Wer auf einer Website übersetzt, will das auch auf der nächsten Seite dort.
                boolean goesOn = found.equals(tab.keepLang) && site(page).equals(tab.keepSite);
                if ((goesOn || always().contains(found)) && Kern.speaks(getFilesDir().getPath(), found)) startTranslation(tab, found);
            });
        }).start();
    }

    private List<String> always() { return Store.strings(store.settings.optJSONArray("always_translate")); }

    /** Übersetzt; fehlt das Sprachpaket noch, wird erst gefragt, denn es kostet Datenvolumen. */
    private void translateFrom(Tab tab, String lang) {
        if (lang == null) { translateSheet(); return; }
        if (!Translator.works()) { toast(L.t("Dafür ist „Android System WebView“ zu alt")); return; }
        if (Kern.speaks(getFilesDir().getPath(), lang)) { startTranslation(tab, lang); return; }
        if (learning != null) { toast(L.t("Es wird schon ein Sprachpaket geladen")); return; }
        new AlertDialog.Builder(this).setTitle(L.t("Sprachpaket {0}", languageName(lang))).setMessage(L.t("Transit übersetzt auf deinem Handy, der Text wird nicht verschickt. Dafür lädt es einmalig ein Sprachpaket mit 25 bis 80 MB."))
            .setNegativeButton(L.t("Abbrechen"), null).setPositiveButton(L.t("Laden"), (d, w) -> learn(tab, lang)).show();
    }

    private void learn(Tab tab, String lang) {
        learning = lang;
        tab.translated = lang;
        refresh();
        toast(L.t("Sprachpaket wird geladen …"));
        Runnable show = new Runnable() {
            @Override public void run() {
                if (learning == null || isDestroyed()) return;
                toast(L.t("Sprachpaket: {0} %", Kern.learned()));
                main.postDelayed(this, 4000);
            }
        };
        main.postDelayed(show, 4000);
        String dir = getFilesDir().getPath(), page = tab.page;
        new Thread(() -> {
            String error = Kern.learn(dir, lang);
            main.post(() -> {
                learning = null;
                if (isDestroyed()) return;
                boolean same = page.equals(tab.page) && lang.equals(tab.translated);
                if (same) tab.translated = null;
                if (error != null) toast(L.t("Das Sprachpaket konnte nicht geladen werden"));
                else if (same) startTranslation(tab, lang);
                if (active != null) refresh();
            });
        }).start();
    }

    private void startTranslation(Tab tab, String lang) {
        if (tab.view == null) return;
        stopTranslation(tab);
        tab.translated = lang;
        tab.keepSite = site(tab.page);
        tab.keepLang = lang;
        tab.view.evaluateJavascript(Kern.translator(), null);
        if (tab == active) refresh();
    }

    private void stopTranslation(Tab tab) {
        String handle = Kern.handle();
        if (tab.view != null && tab.translated != null) tab.view.evaluateJavascript(handle + "&&" + handle + ".stop()", null);
        tab.translated = tab.keepLang = tab.keepSite = null;
        if (tab == active) refresh();
    }

    /** Die Seite bittet um Übersetzungen für einige Absätze. */
    private void translate(Tab tab, JSONObject m) {
        if (tab.translated == null || learning != null) return;
        String run = JSONObject.quote(m.optString("run")), handle = Kern.handle();
        int seq = m.optInt("seq");
        Translator.compute(this, Kern.pairs(tab.translated), m.optJSONArray("texts"), texts -> {
            if (tab.view != null) tab.view.evaluateJavascript(handle + "&&" + handle + ".result(" + run + "," + seq + "," + texts + ")", null);
        });
    }

    private void translateSheet() {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        l.setPadding(0, dp(10), 0, dp(10));
        android.app.Dialog[] open = new android.app.Dialog[1];
        Tab tab = active;
        String lang = tab.translated != null ? tab.translated : tab.lang;
        if (tab.translated != null) add(l, open, R.drawable.z_back, L.t("Original zeigen"), null, () -> stopTranslation(tab));
        else if (lang != null) add(l, open, R.drawable.z_translate, L.t("Auf Deutsch übersetzen"), L.t("Erkannt: {0}", languageName(lang)), () -> translateFrom(tab, lang));
        if (lang != null) {
            boolean on = always().contains(lang);
            add(l, open, on ? R.drawable.z_close : R.drawable.z_star, on ? L.t("{0} nicht mehr immer übersetzen", languageName(lang)) : L.t("{0} immer übersetzen", languageName(lang)), null, () -> {
                List<String> list = always();
                if (on) list.remove(lang); else list.add(lang);
                store.set("always_translate", new JSONArray(list));
                if (!on && tab.translated == null) translateFrom(tab, lang);
            });
        }
        add(l, open, R.drawable.z_globe, lang == null ? L.t("Sprache der Seite wählen") : L.t("Andere Sprache wählen"), null, () -> {
            try {
                JSONArray all = new JSONArray(Kern.languages());
                String[] names = new String[all.length()];
                for (int i = 0; i < names.length; i++) names[i] = all.getJSONArray(i).getString(1);
                new AlertDialog.Builder(this).setTitle(L.t("Die Seite ist auf")).setItems(names, (d, i) -> translateFrom(tab, all.optJSONArray(i).optString(0))).show();
            } catch (JSONException ignored) { }
        });
        open[0] = sheet(l);
    }

    // --- Dunkler Modus ----------------------------------------------------------------------------------------

    /** Seiten mit eigenem dunklen Aussehen benutzen es ohnehin; alle anderen färbt die Engine um. */
    private void applyDark(Tab tab, String url) {
        boolean own = Pages.internal(url), dark = store.on("dark", false) && !own;
        tab.view.setBackgroundColor(own || dark ? GROUND : Color.WHITE);
        if (WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) WebSettingsCompat.setAlgorithmicDarkeningAllowed(tab.view.getSettings(), dark);
    }

    private void setDark(boolean on) {
        store.set("dark", on);
        if (on && !WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) toast(L.t("Dafür ist „Android System WebView“ zu alt"));
        for (Tab t : tabs) if (t.view != null) applyDark(t, t.address());
    }

    // --- Seiten laden ------------------------------------------------------------------------------------------

    private void load(Tab tab, String url) {
        if (tab.view == null) { tab.url = url; tab.failed = null; show(tab); return; }
        String better = url.startsWith("http") && !Pages.internal(url) ? Kern.improve(url, insecure(tab, url)) : null;
        if (better != null) url = better;
        if (refused(tab, url)) return;
        tab.failed = null;
        tab.page = tab.url = url;
        tab.view.loadUrl(url);
        if (tab == active) refresh();
    }

    private static boolean insecure(Tab tab, String url) {
        String host = Uri.parse(url).getHost();
        return host != null && tab.allowed.contains(host);
    }

    /** Zeigt statt einer gesperrten Seite den Hinweis darauf. */
    private boolean refused(Tab tab, String url) {
        if (Pages.internal(url) || tab.allowed.contains(url) || !Kern.blocked(url)) return false;
        tab.view.loadUrl(Pages.url("blocked?u=" + Uri.encode(url)));
        return true;
    }

    private String userAgent(boolean desktop) {
        // Transit ist ein Browser und kein eingebettetes Fenster: ohne die Kennzeichen von WebView,
        // sonst verweigern zum Beispiel Google und viele andere die Anmeldung.
        String ua = WebSettings.getDefaultUserAgent(this).replace("; wv)", ")").replaceFirst("Version/[\\d.]+ ", "").replaceFirst(" Build/[^;)]+", "");
        return desktop ? ua.replaceFirst("\\(Linux; Android[^)]*\\)", "(X11; Linux x86_64)").replace(" Mobile ", " ") : ua;
    }

    private void applyMode(Tab tab) {
        WebSettings s = tab.view.getSettings();
        s.setUserAgentString(userAgent(tab.desktop));
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(true);
        if (WebViewFeature.isFeatureSupported(WebViewFeature.USER_AGENT_METADATA)) {
            String full = WebSettings.getDefaultUserAgent(this).replaceFirst(".*Chrome/([\\d.]+).*", "$1");
            List<UserAgentMetadata.BrandVersion> brands = List.of(
                new UserAgentMetadata.BrandVersion.Builder().setBrand("Chromium").setMajorVersion(full.split("\\.")[0]).setFullVersion(full).build(),
                new UserAgentMetadata.BrandVersion.Builder().setBrand("Not/A)Brand").setMajorVersion("99").setFullVersion("99.0.0.0").build());
            UserAgentMetadata.Builder b = new UserAgentMetadata.Builder().setBrandVersionList(brands).setFullVersion(full).setMobile(!tab.desktop);
            b.setPlatform(tab.desktop ? "Linux" : "Android").setPlatformVersion(tab.desktop ? "" : Build.VERSION.RELEASE).setModel("");
            WebSettingsCompat.setUserAgentMetadata(s, b.build());
        }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private WebView makeView(Tab tab) {
        WebView view = new PageView(this, new PageView.Puller() {
            @Override public void pull(float distance) { MainActivity.this.pull(tab, distance); }
            @Override public void release(float distance) { MainActivity.this.release(tab, distance); }
        });
        if (tab.secret && WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) {
            guardWorkers(ProfileStore.getInstance().getOrCreateProfile(PRIVATE).getServiceWorkerController());
            WebViewCompat.setProfile(view, PRIVATE);
        }
        WebSettings s = view.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setSupportMultipleWindows(true);
        s.setJavaScriptCanOpenWindowsAutomatically(false);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setGeolocationEnabled(true);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE);
        tab.view = view;
        applyMode(tab);
        applyDark(tab, tab.url);
        cookies(tab).setAcceptThirdPartyCookies(view, true);

        // Nachrichten der Seiten. Befehle nimmt `message` nur von unseren eigenen an.
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            WebViewCompat.addWebMessageListener(view, "ipc", Set.of("*"), (v, m, origin, frame, reply) -> {
                if (m.getData() != null && m.getData().startsWith("{\"t\":\"ton\"")) { sound(tab, m.getData(), reply); return; }
                if (frame && m.getData() != null) message(tab, m.getData(), Pages.ORIGIN.equals(origin.toString()));
            });
        }
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            // Das Objekt von Android verträgt es nicht, wenn man seine Funktion einzeln aufhebt.
            String shim = "(()=>{const i=window.ipc;if(!i)return;const p=i.postMessage.bind(i);"
                + "Object.defineProperty(window,'ipc',{value:Object.freeze({postMessage:p}),configurable:true})})();\n";
            if (soundScript == null) soundScript = Pages.script(this, "ton.js");
            String base = Kern.base();
            WebViewCompat.addDocumentStartJavaScript(view, soundScript + shim + (base == null ? "" : base), Set.of("*"));
            for (String[] site : SITES) {
                String script = Kern.site(site[0]);
                if (script != null) WebViewCompat.addDocumentStartJavaScript(view, script, Set.of(site[1]));
            }
        }
        view.setWebViewClient(new Client(tab));
        view.setWebChromeClient(new Chrome(tab));
        view.setDownloadListener((url, agent, disposition, mime, length) -> download(tab, url, agent, disposition, mime));
        view.setOnLongClickListener(v -> linkSheet(tab));
        return view;
    }

    private CookieManager cookies(Tab tab) {
        if (tab.secret && WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)) return ProfileStore.getInstance().getOrCreateProfile(PRIVATE).getCookieManager();
        return CookieManager.getInstance();
    }

    // --- Nachrichten der Seiten -----------------------------------------------------------------------------------

    private void message(Tab tab, String text, boolean own) {
        try {
            JSONObject m = new JSONObject(text);
            if (own) command(tab, m);
            else if (tab.view != null) {
                String script = switch (m.optString("t")) {
                    case "hello" -> Kern.hello(tab.page);
                    case "names" -> Kern.names(tab.page, text);
                    case "lang" -> { heardLanguage(tab, m); yield null; }
                    case "tr" -> { translate(tab, m); yield null; }
                    default -> null;
                };
                if (script != null) tab.view.evaluateJavascript(script, null);
            }
        } catch (JSONException ignored) { }
    }

    private static String soundScript;

    /** Eine Seite meldet, dass etwas mit Ton spielt oder pausiert. */
    private void sound(Tab tab, String text, JavaScriptReplyProxy reply) {
        if (tab.view == null || isDestroyed()) return;
        try {
            JSONObject m = new JSONObject(text);
            boolean on = m.optBoolean("on");
            String id = m.optString("id");
            // Jeder Rahmen der Seite meldet für sich; eine Pause zählt nur von dem, der gespielt hat.
            if (!on && !id.equals(tab.sounding)) return;
            if (m.optBoolean("gone")) { Audio.drop(tab); return; }
            tab.sounding = id;
            Audio.Sound s = new Audio.Sound();
            s.owner = tab;
            s.playing = on;
            // Was in einem privaten Tab läuft, geht den Sperrbildschirm nichts an.
            s.title = tab.secret ? L.t("Privater Tab") : m.optString("title").isBlank() ? tab.name() : m.optString("title");
            s.by = tab.secret ? "" : m.optString("by").isBlank() ? Store.shorten(tab.url).replaceFirst("/.*", "") : m.optString("by");
            s.icon = tab.secret ? null : tab.icon;
            s.length = m.optDouble("len", 0);
            s.at = m.optDouble("at", 0);
            s.rate = (float) m.optDouble("rate", 1);
            s.open = isApp() ? new Intent(getIntent()).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                : new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            s.command = what -> { if (tab.view != null) reply.postMessage(what); };
            // Spielt lange nichts mehr, darf die Seite schlafen.
            s.idle = () -> { if (unseen && tab == active && !isDestroyed()) root.dispatchWindowVisibilityChanged(View.GONE); };
            Audio.report(this, s);
        } catch (JSONException ignored) { }
    }

    private void tell(Tab tab, String what, Object data) {
        if (tab.view != null) tab.view.evaluateJavascript("window.transit&&transit." + what + "&&transit." + what + "(" + data + ")", null);
    }

    /** Befehle der eingebauten Seiten, dieselben wie unter Windows. */
    private void command(Tab tab, JSONObject m) throws JSONException {
        String url = m.optString("url"), title = m.optString("title").trim();
        switch (m.optString("cmd")) {
            case "home" -> sendHome(tab);
            case "go" -> load(tab, store.resolve(m.optString("text")));
            case "back" -> back();
            case "retry" -> load(tab, tab.address());
            case "proceed" -> { tab.allowed.add(url); load(tab, url); }
            case "insecure" -> {
                String host = Uri.parse(url).getHost();
                if (host != null) { tab.allowed.add(host); load(tab, url.replaceFirst("^https:", "http:")); }
            }
            case "tile_save" -> {
                String good = Store.asUrl(url);
                if (good == null) { toast(L.t("Das ist keine gültige Adresse")); return; }
                store.saveTile(m.isNull("old") ? null : m.optString("old"), title.isEmpty() ? Store.shorten(good) : title, good);
                sendHome(tab);
            }
            case "tile_remove" -> { store.removeTile(url); sendHome(tab); }
            case "history" -> sendHistory(tab);
            case "history_forget" -> {
                long now = System.currentTimeMillis() / 1000;
                long since = m.optBoolean("all") ? 0 : m.has("hours") ? now - m.optLong("hours") * 3600 : Long.MAX_VALUE;
                store.forget(new HashSet<>(Store.strings(m.optJSONArray("urls"))), since);
                sendHistory(tab);
            }
            case "bookmarks" -> tell(tab, "bookmarks", store.bookmarks);
            case "bookmark_save" -> {
                String good = Store.asUrl(url);
                if (good == null) { toast(L.t("Das ist keine gültige Adresse")); return; }
                store.saveMark(m.optLong("id", -1), title.isEmpty() ? Store.shorten(good) : title, good, m.optString("folder").trim());
                tell(tab, "bookmarks", store.bookmarks);
            }
            case "bookmark_remove" -> { store.removeMark(m.optLong("id")); tell(tab, "bookmarks", store.bookmarks); }
            case "bookmark_step" -> { store.stepMark(m.optLong("id"), m.optBoolean("up")); tell(tab, "bookmarks", store.bookmarks); }
            case "folder_rename" -> { store.folder(m.optString("old"), m.optString("new").trim()); tell(tab, "bookmarks", store.bookmarks); }
            case "folder_remove" -> { store.folder(m.optString("name"), null); tell(tab, "bookmarks", store.bookmarks); }
            case "settings" -> sendSettings(tab);
            case "set" -> {
                String key = m.optString("key");
                if (key.equals("dark")) setDark(m.optBoolean("value")); else store.set(key, m.get("value"));
                if (Set.of("shield", "twitch", "tracking", "cookies", "https", "clean_links", "translate").contains(key)) reconfigure();
                if (key.equals("language")) { changeLanguage(); return; }
                if (key.equals("history") && !m.optBoolean("value")) store.forget(Set.of(), 0);
                sendSettings(tab);
            }
            case "exception_remove" -> { store.except(m.optString("site"), false); reconfigure(); sendSettings(tab); }
            case "translate_forget" -> { Translator.quit(); Kern.forget(getFilesDir().getPath()); sendSettings(tab); }
            case "default_browser" -> askDefault();
            case "lists" -> {
                toast(L.t("Filterlisten werden geladen …"));
                new Thread(() -> {
                    String error = Kern.update(store.on("twitch_updates", false));
                    main.post(() -> { store.set("lists_at", System.currentTimeMillis()); toast(error == null ? L.t("Filterlisten sind aktuell") : L.t("Filterlisten konnten nicht ganz geladen werden")); sendSettings(tab); });
                }).start();
            }
            case "update" -> { if (update != null) installUpdate(); else lookForUpdate(true); }
            case "clear" -> {
                CookieManager.getInstance().removeAllCookies(null);
                WebStorage.getInstance().deleteAllData();
                if (tab.view != null) tab.view.clearCache(true);
                store.forget(Set.of(), 0);
                toast(L.t("Browserdaten gelöscht"));
            }
            default -> { }
        }
    }

    private void sendHome(Tab tab) {
        try {
            tell(tab, "home", new JSONObject().put("tiles", store.tiles).put("background", store.settings.optString("background", "halfdome"))
                .put("show_tiles", true).put("animated", true).put("private", tab.secret));
        } catch (JSONException ignored) { }
    }

    private void sendHistory(Tab tab) {
        try { tell(tab, "history", new JSONObject().put("list", new JSONArray(store.sorted())).put("on", store.on("history", true))); }
        catch (JSONException ignored) { }
    }

    private void sendSettings(Tab tab) {
        try {
            JSONArray engines = new JSONArray();
            for (String[] e : Store.ENGINES) engines.put(new JSONArray(List.of(e[0], e[1])));
            long age = System.currentTimeMillis() - store.settings.optLong("lists_at");
            String lists = store.settings.optLong("lists_at") == 0 ? L.t("Eingebauter Stand") : age < 3_600_000 ? L.t("Gerade aktualisiert")
                : age < 172_800_000 ? L.t("Vor {0} Stunden aktualisiert", age / 3_600_000) : L.t("Vor {0} Tagen aktualisiert", age / 86_400_000);
            tell(tab, "settings", new JSONObject().put("settings", store.settings).put("engines", engines).put("lists", lists).put("languages", Kern.stored(getFilesDir().getPath()))
                .put("version", Updates.version(this)).put("news", updateState).put("ready", update != null)
                .put("is_default", isDefault()).put("exceptions", new JSONArray(new ArrayList<>(store.exceptions()))));
        } catch (JSONException ignored) { }
    }

    private String kernSettings() {
        try { return new JSONObject(store.settings.toString()).put("language", L.english() ? "en" : "de").toString(); }
        catch (JSONException e) { return store.settings.toString(); }
    }

    /** Alles, was Transit selbst anzeigt, erscheint in der neuen Sprache neu. */
    private void changeLanguage() {
        L.set(this, store.settings.optString("language", "auto"));
        updateState = update != null ? L.t("Version {0} ist da", update.version()) : "";
        reconfigure();
        for (Runnable r : labels) r.run();
        for (Tab t : tabs) if (t.view != null && Pages.internal(t.url)) t.view.reload();
        refresh();
    }

    /** Beschriftet einen festen Knopf, jetzt und nach jedem Wechsel der Sprache. */
    private void label(View v, String german) {
        Runnable r = () -> v.setContentDescription(L.t(german));
        labels.add(r);
        r.run();
    }

    private final List<Runnable> labels = new ArrayList<>();

    private void reconfigure() {
        Kern.configure(kernSettings());
        refresh();
    }

    private static volatile String latestPage = "";

    /** Manche Seiten laden über einen Hintergrunddienst; dessen Anfragen kommen nicht am Tab vorbei. */
    private static void guardWorkers(ServiceWorkerController workers) {
        workers.setServiceWorkerClient(new ServiceWorkerClient() {
            @Override public WebResourceResponse shouldInterceptRequest(WebResourceRequest r) {
                Map<String, String> h = r.getRequestHeaders();
                // Meist steht nicht dabei, zu welcher Seite der Dienst gehört; dann gilt die zuletzt geöffnete.
                String from = h.getOrDefault("Referer", h.getOrDefault("Origin", ""));
                return filter(r, from.startsWith("http") ? from : latestPage);
            }
        });
    }

    /** Antwort des Blockers auf eine Anfrage oder null, wenn sie durchdarf. */
    private static WebResourceResponse filter(WebResourceRequest r, String page) {
        String scheme = r.getUrl().getScheme();
        if (scheme == null || !scheme.startsWith("http") || !Kern.await(8000)) return null;
        Map<String, String> h = r.getRequestHeaders();
        byte[] answer = Kern.check(r.getUrl().toString(), page, h.getOrDefault("Referer", ""), h.getOrDefault("Accept", ""), false, r.getMethod());
        if (answer == null) return null;
        Map<String, String> free = Map.of("Access-Control-Allow-Origin", "*");
        int line = 0;
        while (line < answer.length && answer[line] != '\n') line++;
        if (line == answer.length) return new WebResourceResponse("text/plain", "utf-8", 403, "Blocked", free, new ByteArrayInputStream(new byte[0]));
        String mime = new String(answer, 0, line).split(";")[0];
        return new WebResourceResponse(mime, "utf-8", 200, "OK", free, new ByteArrayInputStream(answer, line + 1, answer.length - line - 1));
    }

    // --- Ereignisse der Engine ----------------------------------------------------------------------------------------

    private final class Client extends WebViewClient {
        private final Tab tab;
        Client(Tab tab) { this.tab = tab; }

        @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest r) {
            Uri uri = r.getUrl();
            if ("transit.localhost".equals(uri.getHost())) return Pages.serve(MainActivity.this, uri);
            if (r.isForMainFrame()) return null;
            WebResourceResponse answer = filter(r, tab.page);
            if (answer != null && tab.blocked.incrementAndGet() % 5 == 1) main.postDelayed(() -> { if (tab == active) refresh(); }, 250);
            return answer;
        }

        @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest r) {
            String url = r.getUrl().toString();
            if (!url.matches("(?i)https?://.*")) {
                if (r.isForMainFrame()) external(url, r.hasGesture());
                return true;
            }
            if (!r.isForMainFrame()) return false;
            // Von außen führt kein Weg auf die eingebauten Seiten.
            if (Pages.internal(url)) return !Pages.internal(tab.page);
            String better = Kern.improve(url, insecure(tab, url));
            if (better != null) { load(tab, better); return true; }
            if (refused(tab, url)) return true;
            tab.page = url;
            return false;
        }

        @Override public void onPageStarted(WebView view, String url, Bitmap icon) {
            Audio.drop(tab);
            tab.blocked.set(0);
            tab.loading = true;
            tab.progress = 5;
            if (!Pages.is(url, "error")) tab.failed = null;
            tab.page = tab.url = latestPage = url;
            tab.title = "";
            tab.icon = null;
            tab.lang = tab.translated = null;
            applyDark(tab, url);
            if (tab == active) refresh();
        }

        @Override public void doUpdateVisitedHistory(WebView view, String url, boolean reload) {
            tab.page = tab.url = latestPage = url;
            if (!tab.secret && !isApp()) store.visit(url, "");
            if (tab == active) refresh();
        }

        @Override public void onPageFinished(WebView view, String url) {
            tab.loading = false;
            if (tab == active) refresh();
            saveSoon();
        }

        @Override public void onReceivedError(WebView view, WebResourceRequest r, WebResourceError e) {
            if (!r.isForMainFrame()) return;
            int code = e.getErrorCode();
            boolean online = getSystemService(ConnectivityManager.class).getActiveNetwork() != null;
            fail(r.getUrl().toString(), !online ? "offline" : code == ERROR_HOST_LOOKUP ? "dns" : code == ERROR_TIMEOUT ? "timeout"
                : code == ERROR_FAILED_SSL_HANDSHAKE ? "tls" : "connect");
        }

        @Override public void onReceivedSslError(WebView view, SslErrorHandler handler, SslError error) {
            handler.cancel();   // nie trotzdem laden
            if (error.getUrl() != null && error.getUrl().equals(tab.url)) fail(error.getUrl(), "tls");
        }

        private void fail(String url, String cause) {
            tab.failed = url;
            tab.loading = false;
            // `improve` kann eine http-Adresse umgestellt haben; dann bietet die Seite den Weg zurück an.
            boolean upgraded = url.startsWith("https://") && !insecure(tab, url);
            tab.view.loadUrl(Pages.error(url, cause, upgraded));
        }

        @Override public void onReceivedHttpAuthRequest(WebView view, HttpAuthHandler handler, String host, String realm) {
            LinearLayout form = column();
            EditText user = input(L.t("Benutzername"), false), pass = input(L.t("Passwort"), true);
            form.addView(user);
            form.addView(pass);
            new AlertDialog.Builder(MainActivity.this).setTitle(host).setView(form).setOnCancelListener(d -> handler.cancel())
                .setNegativeButton(L.t("Abbrechen"), (d, w) -> handler.cancel())
                .setPositiveButton(L.t("Anmelden"), (d, w) -> handler.proceed(user.getText().toString(), pass.getText().toString())).show();
        }

        @Override public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            // Die Seite ist abgestürzt oder Android brauchte den Speicher: neu laden statt mit abzustürzen.
            Audio.drop(tab);
            pageArea.removeView(view);
            view.destroy();
            tab.view = null;
            tab.loading = false;
            if (tab == active) main.post(() -> { if (tab == active && !isDestroyed()) show(tab); });
            return true;
        }
    }

    private final class Chrome extends WebChromeClient {
        private final Tab tab;
        Chrome(Tab tab) { this.tab = tab; }

        @Override public void onProgressChanged(WebView view, int p) {
            tab.progress = p;
            if (p >= 100) tab.loading = false;
            if (tab == active) refresh();
        }

        @Override public void onReceivedTitle(WebView view, String title) {
            if (tab.failed != null) return;
            tab.title = title == null ? "" : title;
            if (!tab.secret && !isApp()) store.visit(tab.url, tab.title);
            if (isApp()) describeTask(null, null);
        }

        @Override public void onReceivedIcon(WebView view, Bitmap icon) {
            tab.icon = icon;
            if (isApp()) describeTask(null, icon);
            if (tab.secret) return;
            String data = null;
            String site = Uri.parse(tab.url).getHost();
            for (JSONArray list : new JSONArray[] {store.tiles, store.marks()}) {
                for (int i = 0; i < list.length(); i++) {
                    JSONObject o = list.optJSONObject(i);
                    if (!o.optString("icon").isEmpty() || site == null || !site.equals(Uri.parse(o.optString("url")).getHost())) continue;
                    if (data == null) data = "data:image/png;base64," + png(icon);
                    try { o.put("icon", data); } catch (JSONException ignored) { }
                }
            }
            if (data != null) { store.saveTiles(); store.saveMarks(); }
        }

        @Override public boolean onCreateWindow(WebView view, boolean dialog, boolean gesture, android.os.Message result) {
            if (!gesture) { toast(L.t("Pop-up blockiert")); return false; }
            // Die neue Seite muss mit der alten verbunden sein, sonst scheitern viele Anmeldungen.
            Tab fresh = new Tab("about:blank", tab.secret);
            fresh.opener = tab.id;
            fresh.desktop = tab.desktop;
            fresh.view = makeView(fresh);
            tabs.add(tabs.indexOf(tab) + 1, fresh);
            ((WebView.WebViewTransport) result.obj).setWebView(fresh.view);
            result.sendToTarget();
            show(fresh);
            return true;
        }

        @Override public void onCloseWindow(WebView window) { close(tab); }

        @Override public boolean onConsoleMessage(android.webkit.ConsoleMessage m) {
            String text = m.message();
            if (tab.secret || text == null || !text.startsWith("[AD DEBUG]")) return false;
            if (TWITCH_LOG.size() >= 400) TWITCH_LOG.removeFirst();
            TWITCH_LOG.add(java.time.LocalTime.now().withNano(0) + " " + text.substring(10).trim());
            return false;
        }

        /** Ohne dies legt Android ein riesiges graues Abspielzeichen über jedes Video. */
        @Override public Bitmap getDefaultVideoPoster() { return Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888); }

        @Override public void onShowCustomView(View view, CustomViewCallback callback) {
            if (custom != null) { callback.onCustomViewHidden(); return; }
            custom = view;
            customDone = callback;
            view.setBackgroundColor(Color.BLACK);
            root.addView(view, new FrameLayout.LayoutParams(-1, -1));
            body.setVisibility(View.INVISIBLE);
            bars(false);
            getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            if (Build.VERSION.SDK_INT >= 31) setPictureInPictureParams(new PictureInPictureParams.Builder().setAspectRatio(new Rational(16, 9)).setAutoEnterEnabled(true).build());
        }

        @Override public void onHideCustomView() { leaveFullscreen(); }

        @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> answer, FileChooserParams params) {
            if (fileAnswer != null) fileAnswer.onReceiveValue(null);
            fileAnswer = answer;
            try { startActivityForResult(params.createIntent(), ASK_FILE); return true; }
            catch (ActivityNotFoundException e) { fileAnswer = null; return false; }
        }

        @Override public void onPermissionRequest(PermissionRequest request) {
            List<String> needed = new ArrayList<>(), names = new ArrayList<>();
            for (String r : request.getResources()) {
                if (r.equals(PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID)) continue;
                if (r.equals(PermissionRequest.RESOURCE_VIDEO_CAPTURE)) { needed.add(Manifest.permission.CAMERA); names.add(L.t("die Kamera")); }
                else if (r.equals(PermissionRequest.RESOURCE_AUDIO_CAPTURE)) { needed.add(Manifest.permission.RECORD_AUDIO); names.add(L.t("das Mikrofon")); }
                else { request.deny(); return; }
            }
            // Kopierschutz für Filme braucht keine Nachfrage, Kamera und Mikrofon schon.
            if (needed.isEmpty()) { request.grant(request.getResources()); return; }
            ask(request.getOrigin().getHost(), String.join(L.t(" und "), names), needed, ok -> { if (ok) request.grant(request.getResources()); else request.deny(); });
        }

        @Override public void onGeolocationPermissionsShowPrompt(String origin, GeolocationPermissions.Callback callback) {
            ask(Uri.parse(origin).getHost(), L.t("deinen Standort"), List.of(Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION),
                ok -> callback.invoke(origin, ok, false));
        }
    }

    private void ask(String site, String what, List<String> needed, Consumer<Boolean> answer) {
        new AlertDialog.Builder(this).setMessage(L.t("{0} möchte {1} benutzen.", site, what)).setOnCancelListener(d -> answer.accept(false))
            .setNegativeButton(L.t("Nein"), (d, w) -> answer.accept(false))
            .setPositiveButton(L.t("Erlauben"), (d, w) -> {
                needed.removeIf(p -> checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED);
                if (needed.isEmpty()) { answer.accept(true); return; }
                permissionAnswer = answer;
                requestPermissions(needed.toArray(new String[0]), ASK_PERMISSION);
            }).show();
    }

    @Override public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        super.onRequestPermissionsResult(code, names, results);
        if (code != ASK_PERMISSION || permissionAnswer == null) return;
        boolean ok = false;
        for (int r : results) ok |= r == PackageManager.PERMISSION_GRANTED;
        permissionAnswer.accept(ok);
        permissionAnswer = null;
    }

    @Override protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (code == ASK_FILE && fileAnswer != null) {
            Uri[] files = WebChromeClient.FileChooserParams.parseResult(result, data);
            if (files == null && result == RESULT_OK && data != null && data.getClipData() != null) {
                files = new Uri[data.getClipData().getItemCount()];
                for (int i = 0; i < files.length; i++) files[i] = data.getClipData().getItemAt(i).getUri();
            }
            fileAnswer.onReceiveValue(files);
            fileAnswer = null;
        }
        if (code == ASK_ROLE && active != null) sendSettings(active);
    }

    /** Links zu anderen Apps, etwa mailto: oder intent:. */
    private void external(String url, boolean gesture) {
        Intent intent;
        try { intent = Intent.parseUri(url, url.startsWith("intent:") ? Intent.URI_INTENT_SCHEME : 0); } catch (Exception e) { return; }
        // Eine Webseite darf nur öffnen, was sich ohnehin für Links anbietet.
        intent.addCategory(Intent.CATEGORY_BROWSABLE).setComponent(null).setSelector(null);
        String fallback = intent.getStringExtra("browser_fallback_url");
        intent.replaceExtras((Bundle) null);
        if (!gesture) return;
        if (getPackageManager().resolveActivity(intent, 0) == null) {
            if (fallback != null && fallback.matches("(?i)https?://.*")) load(active, fallback); else toast(L.t("Dafür ist keine App installiert"));
            return;
        }
        new AlertDialog.Builder(this).setMessage(L.t("Diese Seite möchte eine andere App öffnen.")).setNegativeButton(L.t("Hier bleiben"), null)
            .setPositiveButton(L.t("Öffnen"), (d, w) -> { try { startActivity(intent); } catch (ActivityNotFoundException | SecurityException e) { toast(L.t("Das hat nicht geklappt")); } }).show();
    }

    private void download(Tab tab, String url, String agent, String disposition, String mime) {
        if (!url.startsWith("http")) { toast(L.t("Diese Datei lässt sich nicht speichern")); return; }
        String name = URLUtil.guessFileName(url, disposition, mime);
        new AlertDialog.Builder(this).setMessage(L.t("„{0}“ herunterladen?", name)).setNegativeButton(L.t("Abbrechen"), null).setPositiveButton(L.t("Laden"), (d, w) -> {
            Runnable start = () -> {
                DownloadManager.Request r = new DownloadManager.Request(Uri.parse(url));
                String cookie = cookies(tab).getCookie(url);
                if (cookie != null) r.addRequestHeader("Cookie", cookie);
                r.addRequestHeader("User-Agent", agent);
                if (!Pages.internal(tab.page)) r.addRequestHeader("Referer", tab.page);
                String kind = mime == null || mime.isEmpty() ? MimeTypeMap.getSingleton().getMimeTypeFromExtension(MimeTypeMap.getFileExtensionFromUrl(url)) : mime;
                r.setMimeType(kind).setTitle(name).setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
                r.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name);
                try { getSystemService(DownloadManager.class).enqueue(r); toast(L.t("Wird geladen: {0}", name)); } catch (RuntimeException e) { toast(L.t("Der Download ging nicht los")); }
            };
            if (Build.VERSION.SDK_INT > 28 || checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED) start.run();
            else { permissionAnswer = ok -> { if (ok) start.run(); }; requestPermissions(new String[] {Manifest.permission.WRITE_EXTERNAL_STORAGE}, ASK_PERMISSION); }
        }).show();
    }

    // --- Vollbild und Mini-Player ---------------------------------------------------------------------------------------

    private void bars(boolean on) {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController c = getWindow().getInsetsController();
            if (c == null) return;
            c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            if (on) c.show(WindowInsets.Type.systemBars()); else c.hide(WindowInsets.Type.systemBars());
        } else {
            int base = View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
            getWindow().getDecorView().setSystemUiVisibility(on ? base : base | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }
    }

    private void leaveFullscreen() {
        if (custom == null) return;
        root.removeView(custom);
        custom = null;
        body.setVisibility(View.VISIBLE);
        bars(true);
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (Build.VERSION.SDK_INT >= 31) setPictureInPictureParams(new PictureInPictureParams.Builder().setAutoEnterEnabled(false).build());
        if (customDone != null) customDone.onCustomViewHidden();
        customDone = null;
    }

    /** Beim Verlassen der App läuft ein Video im Vollbild als Mini-Player weiter. */
    @Override protected void onUserLeaveHint() {
        super.onUserLeaveHint();
        if (custom == null || Build.VERSION.SDK_INT >= 31) return;
        try { enterPictureInPictureMode(new PictureInPictureParams.Builder().setAspectRatio(new Rational(16, 9)).build()); } catch (IllegalStateException ignored) { }
    }

    @Override public void onPictureInPictureModeChanged(boolean on, Configuration c) {
        super.onPictureInPictureModeChanged(on, c);
        if (!on && custom != null) bars(false);
        // Mini-Player weggewischt: Dann soll auch der Ton aufhören.
        if (!on && !started && active != null) Audio.halt(active);
    }

    @Override public void onBackPressed() { back(); }

    private void back() {
        if (custom != null) { leaveFullscreen(); return; }
        if (tabSheet != null) { closeSheets(); return; }
        if (findBar != null) { closeFind(); return; }
        if (typing) { leaveAddress(); return; }
        WebView v = active.view;
        // Hinter der Fehlerseite liegt der gescheiterte Versuch.
        if (active.failed != null && v.canGoBackOrForward(-2)) { v.goBackOrForward(-2); return; }
        if (active.failed == null && v.canGoBack()) { v.goBack(); return; }
        boolean opened = false;
        for (Tab t : tabs) opened |= t.id == active.opener;
        if (opened && !isApp()) { close(active); return; }
        moveTaskToBack(true);
    }

    // --- Menüs ------------------------------------------------------------------------------------------------------------

    private LinearLayout column() {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        l.setPadding(dp(20), dp(8), dp(20), 0);
        return l;
    }

    private EditText input(String hint, boolean secret) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setSingleLine(true);
        e.setInputType(InputType.TYPE_CLASS_TEXT | (secret ? InputType.TYPE_TEXT_VARIATION_PASSWORD : InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS));
        return e;
    }

    private LinearLayout row(int icon, String title, String detail, View.OnClickListener click) {
        LinearLayout r = new LinearLayout(this);
        r.setGravity(Gravity.CENTER_VERTICAL);
        r.setPadding(dp(18), 0, dp(14), 0);
        r.setMinimumHeight(dp(52));
        r.setBackground(new RippleDrawable(ColorStateList.valueOf(0x22ffffff), null, new ColorDrawable(Color.WHITE)));
        ImageView i = new ImageView(this);
        i.setImageResource(icon);
        i.setAlpha(.8f);
        r.addView(i, new LinearLayout.LayoutParams(dp(22), dp(22)));
        LinearLayout words = new LinearLayout(this);
        words.setOrientation(LinearLayout.VERTICAL);
        words.setPadding(dp(16), dp(7), dp(8), dp(7));
        TextView t = text(title, 15, TEXT);
        t.setSingleLine(true);
        t.setEllipsize(TextUtils.TruncateAt.END);
        words.addView(t);
        if (detail != null) {
            TextView d = text(detail, 12, MUTED);
            d.setSingleLine(true);
            d.setEllipsize(TextUtils.TruncateAt.END);
            words.addView(d);
        }
        r.addView(words, new LinearLayout.LayoutParams(0, -2, 1));
        r.setOnClickListener(click);
        return r;
    }

    /** Blatt, das von unten hereinkommt. */
    private android.app.Dialog sheet(View content) {
        android.app.Dialog d = new android.app.Dialog(this, R.style.Blatt);
        ScrollView scroll = new ScrollView(this);
        GradientDrawable back = new GradientDrawable();
        back.setColor(STRIP);
        float r = dp(18);
        back.setCornerRadii(new float[] {r, r, r, r, 0, 0, 0, 0});
        scroll.setBackground(back);
        scroll.setClipToOutline(true);
        scroll.addView(content);
        scroll.setOnApplyWindowInsetsListener((v, in) -> { v.setPadding(0, 0, 0, in.getSystemWindowInsetBottom()); return in; });
        d.setContentView(scroll);
        Window w = d.getWindow();
        w.setGravity(Gravity.BOTTOM);
        w.setLayout(-1, -2);
        w.setNavigationBarColor(STRIP);
        d.show();
        return d;
    }

    private void menu() {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        l.setPadding(0, dp(8), 0, dp(8));
        android.app.Dialog[] open = new android.app.Dialog[1];
        String url = active.address();
        boolean web = url.startsWith("http") && !Pages.internal(url);
        LinearLayout quick = new LinearLayout(this);
        quick.setPadding(dp(10), 0, dp(10), dp(4));
        boolean marked = store.mark(url) != null;
        Object[][] top = {
            {R.drawable.z_forward, L.t("Vor"), active.view.canGoForward(), (Runnable) () -> active.view.goForward()},
            {active.loading ? R.drawable.z_stop : R.drawable.z_reload, L.t("Neu laden"), true, (Runnable) () -> { if (active.loading) active.view.stopLoading(); else load(active, active.address()); }},
            {R.drawable.z_star, marked ? L.t("Lesezeichen entfernen") : L.t("Lesezeichen"), web, (Runnable) this::toggleMark},
            {R.drawable.z_share, L.t("Teilen"), web, (Runnable) () -> startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url), null))},
        };
        for (Object[] q : top) {
            ImageView b = button((int) q[0], (String) q[1], v -> { open[0].dismiss(); ((Runnable) q[3]).run(); });
            b.setEnabled((boolean) q[2]);
            b.setAlpha((boolean) q[2] ? 1f : .3f);
            if (q[0].equals(R.drawable.z_star) && marked) b.setColorFilter(0xffffb84d);
            quick.addView(b, new LinearLayout.LayoutParams(0, dp(50), 1));
        }
        l.addView(quick);
        add(l, open, R.drawable.z_plus, L.t("Neuer Tab"), null, () -> newTab(Pages.url("home"), false));
        add(l, open, R.drawable.z_mask, L.t("Neuer privater Tab"), null, () -> newTab(Pages.url("home"), true));
        add(l, open, R.drawable.z_star, L.t("Lesezeichen"), null, () -> openPage("bookmarks"));
        add(l, open, R.drawable.z_clock, L.t("Verlauf"), null, () -> openPage("history"));
        add(l, open, R.drawable.z_download, L.t("Downloads"), null, () -> {
            try { startActivity(new Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)); } catch (ActivityNotFoundException e) { toast(L.t("Sie liegen im Ordner „Download“")); }
        });
        if (web) {
            add(l, open, R.drawable.z_search, L.t("Auf der Seite suchen"), null, this::find);
            add(l, open, R.drawable.z_desktop, active.desktop ? L.t("Handy-Ansicht") : L.t("PC-Ansicht"), null, () -> { active.desktop = !active.desktop; applyMode(active); load(active, active.address()); });
            add(l, open, R.drawable.z_translate, L.t("Übersetzen"), active.translated != null ? L.t("Original: {0}", languageName(active.translated)) : null, this::translateSheet);
            boolean dark = store.on("dark", false);
            add(l, open, R.drawable.z_dark, dark ? L.t("Dunkler Modus aus") : L.t("Dunkler Modus an"), null, () -> setDark(!dark));
            if (!active.secret) add(l, open, R.drawable.z_app, L.t("Als App installieren"), null, this::pin);
        }
        add(l, open, R.drawable.z_gear, L.t("Einstellungen"), null, () -> openPage("einstellungen"));
        open[0] = sheet(l);
    }

    private void add(LinearLayout l, android.app.Dialog[] open, int icon, String title, String detail, Runnable run) {
        l.addView(row(icon, title, detail, v -> { open[0].dismiss(); run.run(); }));
    }

    private void openPage(String page) {
        String url = Pages.url(page);
        for (Tab t : tabs) if (Pages.is(t.url, page)) { show(t); return; }
        if (Pages.is(active.url, "home") && !active.secret) load(active, url); else newTab(url, false);
    }

    private void toggleMark() {
        String url = active.address();
        JSONObject m = store.mark(url);
        try {
            if (m != null) { store.removeMark(m.optLong("id")); toast(L.t("Lesezeichen entfernt")); return; }
            store.saveMark(-1, active.name(), url, "");
            if (active.icon != null) { store.mark(url).put("icon", "data:image/png;base64," + png(active.icon)); store.saveMarks(); }
            toast(L.t("Lesezeichen gespeichert"));
        } catch (JSONException ignored) { }
    }

    /** Was das Twitch-Skript zuletzt getan hat. Bleibt im Speicher und verlässt das Handy nur, wenn man es teilt. */
    private static final java.util.ArrayDeque<String> TWITCH_LOG = new java.util.ArrayDeque<>();

    private void shareTwitchLog() {
        String text = "Transit " + Updates.version(this) + ", Android " + Build.VERSION.RELEASE + ", "
            + userAgent(false).replaceFirst(".*(Chrome/[\\d.]+).*", "$1") + ", Twitch-Schutz " + (store.on("twitch", true) ? "an" : "aus")
            + ", Blocker " + (Kern.active(active.address()) ? "an" : "aus") + ", gesperrt " + active.blocked.get() + "\n" + String.join("\n", TWITCH_LOG);
        startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), null));
    }

    private void shieldSheet() {
        String url = active.address(), host = Uri.parse(url).getHost();
        boolean web = host != null && !Pages.internal(url);
        LinearLayout l = column();
        l.setPadding(dp(20), dp(18), dp(20), dp(20));
        TextView head = text(web ? host.replaceFirst("^www\\.", "") : L.t("Werbeblocker"), 17, TEXT);
        head.setTypeface(null, android.graphics.Typeface.BOLD);
        l.addView(head);
        boolean on = web && Kern.active(url);
        int n = active.blocked.get();
        l.addView(text(!web ? L.t("Auf dieser Seite gibt es nichts zu blockieren.") : on ? n + " " + (n == 1 ? L.t("Anfrage blockiert") : L.t("Anfragen blockiert")) : L.t("Hier wird nichts blockiert."), 14, MUTED));
        if (web && (host.equals("twitch.tv") || host.endsWith(".twitch.tv"))) {
            android.widget.Button log = new android.widget.Button(this, null, android.R.attr.borderlessButtonStyle);
            log.setText(L.t("Twitch-Protokoll teilen ({0} Zeilen)", TWITCH_LOG.size()));
            log.setAllCaps(false);
            log.setTextColor(0xff93a4ff);
            log.setTextSize(15);
            log.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
            log.setPadding(0, 0, 0, 0);
            log.setOnClickListener(v -> shareTwitchLog());
            l.addView(log);
        }
        if (web && store.on("shield", true)) {
            CheckBox c = new CheckBox(this);
            c.setText(L.t("Auf dieser Seite blockieren"));
            c.setTextColor(TEXT);
            c.setTextSize(15);
            c.setChecked(on);
            c.setMinHeight(dp(52));
            android.app.Dialog[] open = new android.app.Dialog[1];
            c.setOnCheckedChangeListener((b, yes) -> {
                store.except(host.replaceFirst("^www\\.", ""), !yes);
                reconfigure();
                open[0].dismiss();
                load(active, active.address());
            });
            l.addView(c);
            open[0] = sheet(l);
        } else sheet(l);
    }

    private boolean linkSheet(Tab tab) {
        WebView.HitTestResult hit = tab.view.getHitTestResult();
        int type = hit.getType();
        boolean link = type == WebView.HitTestResult.SRC_ANCHOR_TYPE, picture = type == WebView.HitTestResult.IMAGE_TYPE || type == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE;
        if ((!link && !picture) || Pages.internal(tab.url)) return false;
        String extra = hit.getExtra();
        if (extra == null) return false;
        if (type == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE) {
            // Bei verlinkten Bildern nennt Android nur das Bild; die Adresse des Links muss man erfragen.
            android.os.Message m = new Handler(Looper.getMainLooper(), msg -> { linkMenu(tab, msg.getData().getString("url"), extra); return true; }).obtainMessage();
            tab.view.requestFocusNodeHref(m);
        } else linkMenu(tab, link ? extra : null, picture ? extra : null);
        return true;
    }

    private void linkMenu(Tab tab, String link, String picture) {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        l.setPadding(0, dp(10), 0, dp(8));
        android.app.Dialog[] open = new android.app.Dialog[1];
        if (link != null && link.startsWith("http")) {
            TextView where = text(Store.shorten(link), 13, MUTED);
            where.setPadding(dp(20), dp(6), dp(20), dp(8));
            where.setMaxLines(2);
            where.setEllipsize(TextUtils.TruncateAt.END);
            l.addView(where);
            add(l, open, R.drawable.z_plus, L.t("In neuem Tab öffnen"), null, () -> newTab(link, tab.secret));
            if (!tab.secret) add(l, open, R.drawable.z_mask, L.t("In privatem Tab öffnen"), null, () -> newTab(link, true));
            add(l, open, R.drawable.z_share, L.t("Link teilen"), null, () -> startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, link), null)));
            add(l, open, R.drawable.z_globe, L.t("Link kopieren"), null, () -> getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("Link", link)));
        }
        if (picture != null && picture.startsWith("http")) add(l, open, R.drawable.z_download, L.t("Bild speichern"), null, () -> download(tab, picture, userAgent(false), null, null));
        if (l.getChildCount() > 0) open[0] = sheet(l);
    }

    // --- Tab-Übersicht -------------------------------------------------------------------------------------------------------

    /** Macht ein kleines Bild der sichtbaren Seite und ruft danach {@code then} auf. */
    private void photograph(Tab tab, Runnable then) {
        int w = pageArea.getWidth(), h = Math.min(pageArea.getHeight(), w * 5 / 4);
        boolean visible = tab.view != null && tab.view.getParent() == pageArea && body.getVisibility() == View.VISIBLE && w > 0 && h > 0;
        Runnable[] once = {then};
        Runnable go = () -> { Runnable x = once[0]; once[0] = null; if (x != null && !isDestroyed()) x.run(); };
        if (!visible) { go.run(); return; }
        int[] at = new int[2];
        pageArea.getLocationInWindow(at);
        int small = Math.min(w, 420);
        Bitmap b = Bitmap.createBitmap(small, Math.max(1, small * h / w), Bitmap.Config.RGB_565);
        try {
            PixelCopy.request(getWindow(), new Rect(at[0], at[1], at[0] + w, at[1] + h), b, result -> {
                if (result == PixelCopy.SUCCESS) tab.picture(this, b);
                go.run();
            }, main);
            main.postDelayed(go, 300);   // Dauert es länger, eben ohne neues Bild.
        } catch (IllegalArgumentException e) { go.run(); }
    }

    private void showTabs() {
        if (typing) leaveAddress();
        closeFind();
        photograph(active, () -> { if (tabSheet == null) overview(); });
    }

    private void overview() {
        Overview o = new Overview(this, new Overview.Host() {
            @Override public List<Tab> tabs() { return tabs; }
            @Override public Tab active() { return active; }
            @Override public void open(Tab tab) { show(tab); closeSheets(); }
            @Override public void close(Tab tab) {
                boolean last = tabs.size() == 1;
                MainActivity.this.close(tab);
                if (last) closeSheets();
            }
            @Override public void turned() { protect(); }
            @Override public void fresh(boolean secret) { newTab(Pages.url("home"), secret); closeSheets(); }
            @Override public void closeAll(boolean secret) {
                for (Tab t : new ArrayList<>(tabs)) if (t.secret == secret && t != active) MainActivity.this.close(t);
                if (active.secret == secret) MainActivity.this.close(active);
                closeSheets();
            }
        }, active.secret);
        o.setPadding(body.getPaddingLeft(), body.getPaddingTop(), body.getPaddingRight(), body.getPaddingBottom());
        root.addView(o, new FrameLayout.LayoutParams(-1, -1));
        tabSheet = o;
        o.setAlpha(0);
        o.animate().alpha(1).setDuration(130);
        // Vorleseprogramme sollen nicht auf das treffen, was darunter liegt.
        body.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
        colorBars();
    }

    private void colorBars() {
        int below = tabSheet != null ? tabSheet.ground() : isApp() ? GROUND : active != null && active.secret ? 0xff241c3d : STRIP;
        getWindow().setNavigationBarColor(below);
        getWindow().setStatusBarColor(tabSheet != null ? tabSheet.ground() : GROUND);
    }

    private void closeSheets() {
        if (tabSheet == null) return;
        root.removeView(tabSheet);
        tabSheet = null;
        protect();
        body.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_AUTO);
        colorBars();
    }

    // --- Auf der Seite suchen ----------------------------------------------------------------------------------------------------

    private void find() {
        closeFind();
        findBar = new LinearLayout(this);
        findBar.setGravity(Gravity.CENTER_VERTICAL);
        findBar.setBackgroundColor(STRIP);
        findBar.setPadding(dp(14), dp(4), dp(6), dp(4));
        EditText words = input(L.t("Auf der Seite suchen"), false);
        words.setBackground(null);
        words.setTextColor(TEXT);
        TextView hits = text("", 13, MUTED);
        WebView v = active.view;
        v.setFindListener((at, n, done) -> hits.setText(n == 0 ? "0" : (at + 1) + "/" + n));
        words.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int a, int b, int c) { }
            @Override public void onTextChanged(CharSequence s, int a, int b, int c) { }
            @Override public void afterTextChanged(Editable s) { v.findAllAsync(s.toString()); }
        });
        findBar.addView(words, new LinearLayout.LayoutParams(0, dp(46), 1));
        findBar.addView(hits);
        findBar.addView(button(R.drawable.z_up, L.t("Vorheriger Treffer"), x -> v.findNext(false)), new LinearLayout.LayoutParams(dp(44), dp(44)));
        findBar.addView(button(R.drawable.z_down, L.t("Nächster Treffer"), x -> v.findNext(true)), new LinearLayout.LayoutParams(dp(44), dp(44)));
        findBar.addView(button(R.drawable.z_close, L.t("Suche schließen"), x -> closeFind()), new LinearLayout.LayoutParams(dp(44), dp(44)));
        body.addView(findBar, body.indexOfChild(bar));
        bar.setVisibility(View.GONE);
        words.requestFocus();
        ((InputMethodManager) getSystemService(INPUT_METHOD_SERVICE)).showSoftInput(words, 0);
    }

    private void closeFind() {
        if (findBar == null) return;
        ((InputMethodManager) getSystemService(INPUT_METHOD_SERVICE)).hideSoftInputFromWindow(findBar.getWindowToken(), 0);
        body.removeView(findBar);
        findBar = null;
        if (!isApp()) bar.setVisibility(View.VISIBLE);
        if (active.view != null) active.view.clearMatches();
    }

    // --- Apps, Standardbrowser, Updates --------------------------------------------------------------------------------------------

    private static String png(Bitmap b) {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        b.compress(Bitmap.CompressFormat.PNG, 100, out);
        return android.util.Base64.encodeToString(out.toByteArray(), android.util.Base64.NO_WRAP);
    }

    private void describeTask(String name, Bitmap icon) {
        if (name == null) name = active == null ? null : active.name();
        setTaskDescription(icon == null ? new android.app.ActivityManager.TaskDescription(name) : new android.app.ActivityManager.TaskDescription(name, icon));
    }

    /** Symbol für den Startbildschirm: das der Website auf einer Kachel, sonst ihr Anfangsbuchstabe. */
    private Bitmap tile(String name, Bitmap icon) {
        int size = 432;
        Bitmap b = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b);
        Paint p = new Paint(Paint.ANTI_ALIAS_FLAG | Paint.FILTER_BITMAP_FLAG);
        if (icon != null && icon.getWidth() >= 48) {
            c.drawColor(Color.WHITE);
            c.drawBitmap(icon, null, new android.graphics.Rect(116, 116, 316, 316), p);
        } else {
            c.drawColor(Color.HSVToColor(new float[] {Math.abs(name.hashCode()) % 360, .5f, .55f}));
            p.setColor(Color.WHITE);
            p.setTextSize(190);
            p.setTextAlign(Paint.Align.CENTER);
            p.setFakeBoldText(true);
            c.drawText(name.substring(0, 1).toUpperCase(java.util.Locale.ROOT), size / 2f, size / 2f + 66, p);
        }
        return b;
    }

    private void pin() {
        ShortcutManager m = getSystemService(ShortcutManager.class);
        if (!m.isRequestPinShortcutSupported()) { toast(L.t("Dein Startbildschirm unterstützt das nicht")); return; }
        LinearLayout form = column();
        EditText name = input(L.t("Name"), false);
        name.setText(active.name());
        name.selectAll();
        form.addView(name);
        String url = active.address();
        Bitmap icon = active.icon;
        new AlertDialog.Builder(this).setTitle(L.t("Als App installieren")).setView(form).setNegativeButton(L.t("Abbrechen"), null).setPositiveButton(L.t("Hinzufügen"), (d, w) -> {
            String n = name.getText().toString().trim();
            if (n.isEmpty()) n = Store.shorten(url);
            Intent open = new Intent(this, AppActivity.class).setAction(Intent.ACTION_VIEW).setData(Uri.parse(url)).putExtra("name", n);
            m.requestPinShortcut(new ShortcutInfo.Builder(this, "app-" + Integer.toHexString(url.hashCode())).setShortLabel(n)
                .setIcon(Icon.createWithAdaptiveBitmap(tile(n, icon))).setIntent(open).build(), null);
        }).show();
    }

    private boolean isDefault() {
        android.content.pm.ResolveInfo r = getPackageManager().resolveActivity(new Intent(Intent.ACTION_VIEW, Uri.parse("https://example.com/")).addCategory(Intent.CATEGORY_BROWSABLE), PackageManager.MATCH_DEFAULT_ONLY);
        return r != null && getPackageName().equals(r.activityInfo.packageName);
    }

    private void askDefault() {
        RoleManager roles = Build.VERSION.SDK_INT >= 29 ? getSystemService(RoleManager.class) : null;
        if (roles != null && roles.isRoleAvailable(RoleManager.ROLE_BROWSER) && !roles.isRoleHeld(RoleManager.ROLE_BROWSER)) {
            startActivityForResult(roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER), ASK_ROLE);
        } else startActivity(new Intent(android.provider.Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS));
    }

    private void lookForUpdate(boolean asked) {
        updateState = L.t("Suche läuft …");
        if (asked) sendSettings(active);
        Updates.check(this, (found, error) -> {
            update = found;
            updateState = found != null ? L.t("Version {0} ist da", found.version()) : error != null ? error : L.t("Du hast die neueste Version");
            if (found != null && !asked) {
                new AlertDialog.Builder(this).setTitle(L.t("Transit {0} ist da", found.version())).setMessage(L.t("Jetzt laden und installieren?"))
                    .setNegativeButton(L.t("Später"), null).setPositiveButton(L.t("Installieren"), (d, w) -> installUpdate()).show();
            }
            if (active != null && Pages.is(active.url, "einstellungen")) sendSettings(active);
        });
    }

    private void installUpdate() {
        toast(L.t("Update wird geladen …"));
        updateState = L.t("Wird geladen …");
        Updates.install(this, update, (found, error) -> { if (error != null) toast(error); updateState = error == null ? L.t("Android fragt jetzt nach der Installation") : error; });
    }
}
