package app.transit.browser;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.os.Build;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import org.json.JSONArray;
import org.json.JSONObject;

/** Neue Versionen aus den Veröffentlichungen auf GitHub. Installieren muss sie der Nutzer selbst bestätigen. */
final class Updates {
    static final String REPO = "np6674866-bot/transit";
    private static final String ASSET = "Transit-Android.apk";

    record Found(String version, String url, String hash) {}
    interface Result { void done(Found found, String error); }

    private Updates() {}

    static String version(Context c) {
        try { return c.getPackageManager().getPackageInfo(c.getPackageName(), 0).versionName; } catch (Exception e) { return "0.0.0"; }
    }

    static void check(Activity activity, Result result) {
        String now = version(activity);
        new Thread(() -> {
            Found found = null;
            String error = null;
            try {
                HttpURLConnection c = open("https://api.github.com/repos/" + REPO + "/releases/latest");
                if (c.getResponseCode() == 200) found = newer(new JSONObject(new String(all(c.getInputStream(), 4_000_000), "UTF-8")), now);
                else if (c.getResponseCode() != 404) error = L.t("GitHub antwortet nicht ({0})", c.getResponseCode());
            } catch (Exception e) { error = L.t("Keine Verbindung zu GitHub"); }
            Found f = found;
            String e = error;
            activity.runOnUiThread(() -> { if (!activity.isDestroyed()) result.done(f, e); });
        }).start();
    }

    static Found newer(JSONObject release, String now) {
        String tag = release.optString("tag_name").replaceFirst("^v", "");
        if (release.optBoolean("draft") || release.optBoolean("prerelease") || compare(tag, now) <= 0) return null;
        JSONArray assets = release.optJSONArray("assets");
        for (int i = 0; assets != null && i < assets.length(); i++) {
            JSONObject a = assets.optJSONObject(i);
            String url = a.optString("browser_download_url"), digest = a.optString("digest");
            boolean ours = url.toLowerCase(java.util.Locale.ROOT).startsWith("https://github.com/" + REPO + "/releases/download/");
            if (ASSET.equals(a.optString("name")) && ours && digest.startsWith("sha256:")) return new Found(tag, url, digest.substring(7));
        }
        return null;
    }

    /** Kleiner, gleich oder größer null wie bei Zahlen; Unlesbares gilt als älter. */
    static int compare(String a, String b) {
        String[] x = a.split("\\."), y = b.split("\\.");
        try {
            for (int i = 0; i < 3; i++) {
                int d = Integer.compare(i < x.length ? Integer.parseInt(x[i]) : 0, i < y.length ? Integer.parseInt(y[i]) : 0);
                if (d != 0) return d;
            }
            return 0;
        } catch (NumberFormatException e) { return -1; }
    }

    static void install(Activity activity, Found found, Result result) {
        new Thread(() -> {
            String error = null;
            try {
                byte[] apk = all(open(found.url).getInputStream(), 120_000_000);
                StringBuilder hash = new StringBuilder();
                for (byte b : MessageDigest.getInstance("SHA-256").digest(apk)) hash.append(String.format("%02x", b));
                if (!hash.toString().equals(found.hash)) throw new IOException("Prüfsumme");
                // Android prüft außerdem, dass die neue Fassung mit demselben Schlüssel signiert ist.
                PackageInstaller installer = activity.getPackageManager().getPackageInstaller();
                PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
                params.setAppPackageName(activity.getPackageName());
                try (PackageInstaller.Session s = installer.openSession(installer.createSession(params))) {
                    try (OutputStream out = s.openWrite("transit", 0, apk.length)) { out.write(apk); s.fsync(out); }
                    int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
                    s.commit(PendingIntent.getBroadcast(activity, 1, new Intent(activity, Antwort.class), flags).getIntentSender());
                }
            } catch (Exception e) { error = L.t("Das Update konnte nicht geladen werden"); }
            String e = error;
            activity.runOnUiThread(() -> { if (!activity.isDestroyed()) result.done(found, e); });
        }).start();
    }

    /** Android will die Installation vom Nutzer bestätigt haben und schickt dafür einen Dialog. */
    public static final class Antwort extends BroadcastReceiver {
        @Override public void onReceive(Context context, Intent intent) {
            if (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, -1) != PackageInstaller.STATUS_PENDING_USER_ACTION) return;
            @SuppressWarnings("deprecation") Intent ask = intent.getParcelableExtra(Intent.EXTRA_INTENT);
            if (ask != null) context.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        }
    }

    private static HttpURLConnection open(String url) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(15_000);
        c.setReadTimeout(30_000);
        c.setRequestProperty("User-Agent", "Transit");
        return c;
    }

    static byte[] all(InputStream in, int limit) throws IOException {
        try (in; ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] part = new byte[65536];
            for (int n; (n = in.read(part)) > 0; ) {
                out.write(part, 0, n);
                if (out.size() > limit) throw new IOException("zu groß");
            }
            return out.toByteArray();
        }
    }
}
