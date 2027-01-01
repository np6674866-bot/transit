package app.transit.browser;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.os.Bundle;
import android.webkit.WebView;
import java.io.File;
import java.io.FileOutputStream;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;

/** Ein offener Tab. Seine Ansicht entsteht erst, wenn er gezeigt wird, und kann wieder verschwinden. */
final class Tab {
    private static int next = 1;
    private static final ExecutorService DISK = Executors.newSingleThreadExecutor();
    /** Name, unter dem das Bild für die Übersicht liegt; bleibt über Neustarts gleich. */
    String key = Long.toHexString(System.nanoTime()) + Integer.toHexString(hashCode());
    private Bitmap picture;
    private boolean looked;
    final int id = next++;
    final boolean secret;
    /** Tab, aus dem dieser aufging; "Zurück" führt dorthin. */
    int opener;
    WebView view;
    String url;
    String title = "";
    Bitmap icon;
    /** Verlauf und Stelle der Seite, solange die Ansicht entladen ist. */
    Bundle saved;
    boolean desktop;
    /** Erkannte Fremdsprache; und die, aus der die Seite gerade übersetzt wird. */
    String lang, translated;
    /** Website und Sprache, für die das Übersetzen angestellt wurde: gilt für Folgeseiten. */
    String keepSite, keepLang;
    boolean loading;
    int progress;
    /** Seite, der Anfragen zugerechnet werden; der Blocker liest sie aus anderen Threads. */
    volatile String page = "";
    final AtomicInteger blocked = new AtomicInteger();
    /** Adresse, die nicht laden wollte, solange die Fehlerseite steht. */
    String failed;
    /** Ohne Verschlüsselung erlaubte Hosts und trotz Sperrliste erlaubte Adressen. */
    final java.util.Set<String> allowed = java.util.concurrent.ConcurrentHashMap.newKeySet();
    /** Rahmen der Seite, der zuletzt Ton abgespielt hat. */
    String sounding = "";
    long used = System.currentTimeMillis();

    Tab(String url, boolean secret) { this.url = url; this.secret = secret; }

    private static File folder(Context c) { return new File(c.getCacheDir(), "bilder"); }

    /** Verkleinertes Bild der Seite für die Tab-Übersicht. */
    Bitmap picture(Context c) {
        if (picture == null && !looked && !secret) picture = BitmapFactory.decodeFile(new File(folder(c), key + ".webp").getPath());
        looked = true;
        return picture;
    }

    void picture(Context c, Bitmap b) {
        picture = b;
        looked = true;
        if (secret) return;   // Private Seiten hinterlassen nichts auf dem Handy.
        File file = new File(folder(c), key + ".webp");
        DISK.execute(() -> {
            file.getParentFile().mkdirs();
            try (FileOutputStream out = new FileOutputStream(file)) { b.compress(Bitmap.CompressFormat.WEBP, 70, out); } catch (Exception ignored) { }
        });
    }

    /** Löscht Bilder von Tabs, die es nicht mehr gibt. */
    static void tidy(Context c, Set<String> keep) {
        DISK.execute(() -> {
            File[] all = folder(c).listFiles();
            for (int i = 0; all != null && i < all.length; i++) if (!keep.contains(all[i].getName().replace(".webp", ""))) all[i].delete();
        });
    }

    String address() { return failed != null ? failed : url; }

    String name() {
        if (Pages.is(address(), "home")) return secret ? L.t("Privater Tab") : L.t("Startseite");
        return title.isEmpty() ? Store.shorten(address()) : title;
    }
}
