package app.transit.browser;

import android.annotation.SuppressLint;
import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Consumer;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Übersetzt für alle Tabs, in einer unsichtbaren Seite mit demselben Rechenmodul wie unter Windows.
 * Sie entsteht beim ersten Auftrag und verschwindet kurz nach dem letzten.
 */
final class Translator {
    private static final long REST = 45_000;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final Map<Integer, Consumer<JSONArray>> OPEN = new HashMap<>();
    private static final List<String> WAITING = new ArrayList<>();
    private static final Runnable QUIT = Translator::quit;
    private static WebView view;
    private static boolean ready;
    private static int next = 1;

    private Translator() {}

    static boolean works() { return WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER); }

    /** `answer` bekommt die Texte in derselben Reihenfolge oder null. Alles läuft im Hauptthread. */
    static void compute(Context context, String pairs, JSONArray texts, Consumer<JSONArray> answer) {
        MAIN.removeCallbacks(QUIT);
        if (view == null) start(context.getApplicationContext());
        int job = next++;
        OPEN.put(job, answer);
        try {
            String call = "transit.compute(" + new JSONObject().put("job", job).put("pairs", new JSONArray(pairs)).put("texts", texts) + ")";
            if (ready) view.evaluateJavascript(call, null); else WAITING.add(call);
        } catch (JSONException e) { OPEN.remove(job); answer.accept(null); }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private static void start(Context context) {
        view = new WebView(context);
        view.getSettings().setJavaScriptEnabled(true);
        view.getSettings().setAllowFileAccess(false);
        view.setWebViewClient(new WebViewClient() {
            @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) { return Pages.serve(context, r.getUrl()); }
            @Override public boolean onRenderProcessGone(WebView v, android.webkit.RenderProcessGoneDetail d) { quit(); return true; }
        });
        WebViewCompat.addWebMessageListener(view, "ipc", Set.of(Pages.ORIGIN), (v, m, origin, frame, reply) -> hear(m.getData()));
        view.loadUrl(Pages.url("uebersetzer"));
    }

    private static void hear(String text) {
        try {
            JSONObject m = new JSONObject(text);
            if (m.optString("cmd").equals("ready")) {
                ready = true;
                for (String call : WAITING) view.evaluateJavascript(call, null);
                WAITING.clear();
                return;
            }
            Consumer<JSONArray> answer = OPEN.remove(m.optInt("job"));
            if (answer != null) answer.accept(m.optJSONArray("texts"));
            if (OPEN.isEmpty()) { MAIN.removeCallbacks(QUIT); MAIN.postDelayed(QUIT, REST); }
        } catch (JSONException ignored) { }
    }

    static void quit() {
        MAIN.removeCallbacks(QUIT);
        if (view != null) view.destroy();
        view = null;
        ready = false;
        WAITING.clear();
        List<Consumer<JSONArray>> left = new ArrayList<>(OPEN.values());
        OPEN.clear();
        for (Consumer<JSONArray> answer : left) answer.accept(null);
    }
}
