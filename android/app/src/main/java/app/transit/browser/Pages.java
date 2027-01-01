package app.transit.browser;

import android.content.Context;
import android.net.Uri;
import android.webkit.WebResourceResponse;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.Map;

/** Eingebaute Seiten. Der Name löst nirgends auf; ausgeliefert wird direkt aus der App. */
final class Pages {
    static final String ORIGIN = "https://transit.localhost";
    private Pages() {}

    static String url(String page) { return ORIGIN + "/" + page; }
    static boolean internal(String url) { return url != null && (url.equals(ORIGIN) || url.startsWith(ORIGIN + "/")); }
    static boolean is(String url, String page) { return internal(url) && page.equals(Uri.parse(url).getPath().substring(1)); }

    static String error(String target, String cause, boolean upgraded) {
        return url("error?c=" + cause + "&u=" + Uri.encode(target) + (upgraded ? "&http=1" : ""));
    }

    /** Ein mitgeliefertes Skript als Text. */
    static String script(Context context, String name) {
        try (InputStream in = context.getAssets().open(name)) {
            java.io.ByteArrayOutputStream out = new java.io.ByteArrayOutputStream();
            byte[] part = new byte[8192];
            for (int n; (n = in.read(part)) > 0; ) out.write(part, 0, n);
            return out.toString("UTF-8");
        } catch (IOException e) { return ""; }
    }

    private static WebResourceResponse data(InputStream in) {
        return new WebResourceResponse("application/octet-stream", null, 200, "OK", Map.of("X-Content-Type-Options", "nosniff", "Cache-Control", "no-store"), in);
    }

    static WebResourceResponse serve(Context context, Uri uri) {
        String path = uri.getPath() == null ? "" : uri.getPath().replaceFirst("^/", "");
        String name = path;
        if (!path.contains(".") && !path.startsWith("foto/")) name = path + ".html";
        if (path.startsWith("foto/")) name = path + ".webp";
        InputStream in;
        int status = 200;
        try {
            if (path.equals("lang.js")) return new WebResourceResponse("text/javascript", "utf-8", 200, "OK", Map.of("Cache-Control", "no-store"), new ByteArrayInputStream(L.script().getBytes("UTF-8")));
            // Rechenmodul und Sprachpakete des Übersetzers.
            if (path.equals("bergamot.wasm")) return data(new java.util.zip.GZIPInputStream(context.getAssets().open("bergamot.bin")));
            if (path.matches("sprachen/[a-z-]+/[a-z]+")) return data(new java.io.FileInputStream(new java.io.File(context.getFilesDir(), path)));
            if (name.contains("..")) throw new IOException();
            in = context.getAssets().open(name);
        } catch (IOException e) {
            in = new ByteArrayInputStream(new byte[0]);
            status = 404;
        }
        String mime = name.endsWith(".html") ? "text/html" : name.endsWith(".js") ? "text/javascript" : name.endsWith(".css") ? "text/css"
            : name.endsWith(".webp") ? "image/webp" : "image/png";
        String compute = path.equals("uebersetzer") ? " 'wasm-unsafe-eval'; worker-src blob:; connect-src " + ORIGIN : "";
        String csp = "default-src 'none'; script-src " + ORIGIN + compute + "; style-src " + ORIGIN + " 'unsafe-inline'; img-src " + ORIGIN
            + " data: blob:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
        return new WebResourceResponse(mime, mime.startsWith("text/") ? "utf-8" : null, status, status == 200 ? "OK" : "Not Found",
            Map.of("Content-Security-Policy", csp, "X-Content-Type-Options", "nosniff", "Cache-Control", "no-store"), in);
    }
}
