package app.transit.browser;

import android.graphics.Bitmap;
import android.os.Bundle;
import android.webkit.WebView;
import java.util.concurrent.atomic.AtomicInteger;

/** Ein offener Tab. Seine Ansicht entsteht erst, wenn er gezeigt wird, und kann wieder verschwinden. */
final class Tab {
    private static int next = 1;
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
    boolean loading;
    int progress;
    /** Seite, der Anfragen zugerechnet werden; der Blocker liest sie aus anderen Threads. */
    volatile String page = "";
    final AtomicInteger blocked = new AtomicInteger();
    /** Adresse, die nicht laden wollte, solange die Fehlerseite steht. */
    String failed;
    /** Ohne Verschlüsselung erlaubte Hosts und trotz Sperrliste erlaubte Adressen. */
    final java.util.Set<String> allowed = java.util.concurrent.ConcurrentHashMap.newKeySet();
    long used = System.currentTimeMillis();

    Tab(String url, boolean secret) { this.url = url; this.secret = secret; }

    String address() { return failed != null ? failed : url; }

    String name() {
        if (Pages.is(address(), "home")) return secret ? "Privater Tab" : "Startseite";
        return title.isEmpty() ? Store.shorten(address()) : title;
    }
}
