package app.transit.browser;

import android.content.Context;
import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Einstellungen, Kacheln, Lesezeichen, Verlauf und offene Tabs, im selben Format wie unter Windows. */
final class Store {
    static final String[][] ENGINES = {
        {"duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="}, {"google", "Google", "https://www.google.com/search?q="},
        {"bing", "Bing", "https://www.bing.com/search?q="}, {"startpage", "Startpage", "https://www.startpage.com/do/search?q="},
        {"ecosia", "Ecosia", "https://www.ecosia.org/search?q="},
    };
    private static final int MAX_HISTORY = 3000;
    private static Store only;

    private final File dir;
    private final ExecutorService writer = Executors.newSingleThreadExecutor();
    final JSONObject settings;
    JSONArray tiles;
    final JSONObject bookmarks;
    JSONArray history;
    final JSONObject session;

    static synchronized Store get(Context context) {
        if (only == null) only = new Store(context.getApplicationContext());
        return only;
    }

    private Store(Context context) {
        dir = new File(context.getFilesDir(), "profil");
        dir.mkdirs();
        settings = object("settings.json");
        JSONArray saved = array("tiles.json");
        if (saved == null) {
            saved = new JSONArray();
            saved.put(tile("YouTube", "https://m.youtube.com/")).put(tile("Twitch", "https://m.twitch.tv/")).put(tile("Wikipedia", "https://de.m.wikipedia.org/"));
        }
        tiles = saved;
        bookmarks = object("bookmarks.json");
        try {
            if (!bookmarks.has("list")) bookmarks.put("list", new JSONArray());
            if (!bookmarks.has("folders")) bookmarks.put("folders", new JSONArray());
        } catch (JSONException e) { throw new AssertionError(e); }
        JSONArray h = array("history.json");
        history = h == null ? new JSONArray() : h;
        session = object("session.json");
    }

    File dir() { return dir; }

    // --- Dateien ---------------------------------------------------------------------------

    private String read(String name) {
        try { return new String(Files.readAllBytes(new File(dir, name).toPath()), StandardCharsets.UTF_8); }
        catch (Exception e) { return null; }
    }

    private JSONObject object(String name) {
        try { return new JSONObject(read(name)); } catch (Exception e) { return new JSONObject(); }
    }

    private JSONArray array(String name) {
        try { return new JSONArray(read(name)); } catch (Exception e) { return null; }
    }

    private void write(String name, Object value) {
        byte[] data = value.toString().getBytes(StandardCharsets.UTF_8);
        writer.execute(() -> {
            // Erst daneben schreiben: Bricht Android die App ab, bleibt die alte Datei heil.
            File part = new File(dir, name + ".tmp");
            try (FileOutputStream out = new FileOutputStream(part)) { out.write(data); out.getFD().sync(); }
            catch (Exception e) { return; }
            part.renameTo(new File(dir, name));
        });
    }

    // --- Einstellungen -----------------------------------------------------------------------

    boolean on(String key, boolean standard) { return settings.optBoolean(key, standard); }

    void set(String key, Object value) {
        try { settings.put(key, value); } catch (JSONException e) { return; }
        write("settings.json", settings);
    }

    Set<String> exceptions() { return new HashSet<>(strings(settings.optJSONArray("exceptions"))); }

    void except(String site, boolean off) {
        List<String> list = strings(settings.optJSONArray("exceptions"));
        list.removeIf(e -> site.equals(e) || site.endsWith("." + e));
        if (off) list.add(site);
        set("exceptions", new JSONArray(list));
    }

    static List<String> strings(JSONArray a) {
        List<String> out = new ArrayList<>();
        for (int i = 0; a != null && i < a.length(); i++) out.add(a.optString(i));
        return out;
    }

    String search(String words) {
        String wanted = settings.optString("search_engine", "duckduckgo");
        for (String[] e : ENGINES) if (e[0].equals(wanted)) return e[2] + android.net.Uri.encode(words);
        return ENGINES[0][2] + android.net.Uri.encode(words);
    }

    /** Eingabe in der Adressleiste: Adresse oder Suche. */
    String resolve(String input) {
        String url = asUrl(input);
        return url != null ? url : search(input.trim());
    }

    static String asUrl(String input) {
        String t = input.trim();
        if (t.isEmpty()) return null;
        String low = t.toLowerCase(Locale.ROOT);
        if (low.startsWith("http://") || low.startsWith("https://")) return t.contains(" ") ? null : t;
        if (t.contains(" ") || t.contains("://")) return null;
        String host = t.split("[/?#]", 2)[0].split(":", 2)[0].toLowerCase(Locale.ROOT);
        boolean local = host.equals("localhost") || host.matches("\\d{1,3}(\\.\\d{1,3}){3}");
        boolean name = host.matches("([\\p{L}\\d]([\\p{L}\\d-]*[\\p{L}\\d])?\\.)+\\p{L}{2,}");
        return local ? "http://" + t : name ? "https://" + t : null;
    }

    // --- Kacheln -----------------------------------------------------------------------------

    static JSONObject tile(String title, String url) {
        try { return new JSONObject().put("title", title).put("url", url).put("icon", ""); }
        catch (JSONException e) { throw new AssertionError(e); }
    }

    int tileAt(String url) {
        for (int i = 0; i < tiles.length(); i++) if (url.equals(tiles.optJSONObject(i).optString("url"))) return i;
        return -1;
    }

    void saveTile(String old, String title, String url) throws JSONException {
        int i = old == null ? -1 : tileAt(old);
        if (i < 0) tiles.put(tile(title, url));
        else {
            JSONObject t = tiles.getJSONObject(i);
            if (!url.equals(old)) t.put("icon", "");
            t.put("title", title).put("url", url);
        }
        saveTiles();
    }

    void removeTile(String url) {
        int i = tileAt(url);
        if (i >= 0) { tiles.remove(i); saveTiles(); }
    }

    void saveTiles() { write("tiles.json", tiles); }

    // --- Lesezeichen ---------------------------------------------------------------------------

    JSONArray marks() { return bookmarks.optJSONArray("list"); }

    JSONObject mark(String url) {
        for (int i = 0; i < marks().length(); i++) if (url.equals(marks().optJSONObject(i).optString("url"))) return marks().optJSONObject(i);
        return null;
    }

    void saveMark(long id, String title, String url, String folder) throws JSONException {
        JSONObject found = null;
        long top = 0;
        for (int i = 0; i < marks().length(); i++) {
            JSONObject m = marks().getJSONObject(i);
            top = Math.max(top, m.optLong("id"));
            if (m.optLong("id") == id) found = m;
        }
        if (found == null) marks().put(found = new JSONObject().put("id", top + 1).put("icon", ""));
        found.put("title", title).put("url", url).put("folder", folder);
        List<String> folders = strings(bookmarks.optJSONArray("folders"));
        if (!folder.isEmpty() && !folders.contains(folder)) bookmarks.optJSONArray("folders").put(folder);
        saveMarks();
    }

    void removeMark(long id) {
        for (int i = marks().length() - 1; i >= 0; i--) if (marks().optJSONObject(i).optLong("id") == id) marks().remove(i);
        saveMarks();
    }

    void stepMark(long id, boolean up) throws JSONException {
        JSONArray a = marks();
        for (int i = 0; i < a.length(); i++) {
            if (a.getJSONObject(i).optLong("id") != id) continue;
            String folder = a.getJSONObject(i).optString("folder");
            for (int k = i + (up ? -1 : 1); k >= 0 && k < a.length(); k += up ? -1 : 1) {
                if (!folder.equals(a.getJSONObject(k).optString("folder"))) continue;
                Object x = a.get(i);
                a.put(i, a.get(k)).put(k, x);
                saveMarks();
                return;
            }
            return;
        }
    }

    /** Benennt einen Ordner um; {@code neu == null} löscht ihn samt Inhalt. */
    void folder(String old, String neu) throws JSONException {
        if (old.isEmpty() || (neu != null && neu.isEmpty())) return;
        JSONArray names = new JSONArray();
        for (String f : strings(bookmarks.optJSONArray("folders"))) {
            String name = f.equals(old) ? neu : f;
            if (name != null && !strings(names).contains(name)) names.put(name);
        }
        bookmarks.put("folders", names);
        for (int i = marks().length() - 1; i >= 0; i--) {
            if (!old.equals(marks().getJSONObject(i).optString("folder"))) continue;
            if (neu == null) marks().remove(i); else marks().getJSONObject(i).put("folder", neu);
        }
        saveMarks();
    }

    void saveMarks() { write("bookmarks.json", bookmarks); }

    // --- Verlauf -------------------------------------------------------------------------------

    void visit(String url, String title) {
        if (!on("history", true) || !url.startsWith("http") || Pages.internal(url)) return;
        long now = System.currentTimeMillis() / 1000;
        try {
            for (int i = 0; i < history.length(); i++) {
                JSONObject v = history.getJSONObject(i);
                if (!url.equals(v.optString("url"))) continue;
                if (now > v.optLong("last") + 5) v.put("count", v.optInt("count") + 1);
                v.put("last", now);
                if (!title.isEmpty()) v.put("title", title);
                return;
            }
            history.put(new JSONObject().put("url", url).put("title", title).put("count", 1).put("last", now));
            if (history.length() > MAX_HISTORY) {
                List<JSONObject> all = sorted();
                history = new JSONArray(all.subList(0, MAX_HISTORY * 9 / 10));
            }
        } catch (JSONException ignored) { }
    }

    List<JSONObject> sorted() {
        List<JSONObject> all = new ArrayList<>();
        for (int i = 0; i < history.length(); i++) all.add(history.optJSONObject(i));
        Collections.sort(all, (a, b) -> Long.compare(b.optLong("last"), a.optLong("last")));
        return all;
    }

    void forget(Set<String> urls, long since) {
        JSONArray rest = new JSONArray();
        for (int i = 0; i < history.length(); i++) {
            JSONObject v = history.optJSONObject(i);
            if (!urls.contains(v.optString("url")) && v.optLong("last") < since) rest.put(v);
        }
        history = rest;
        saveHistory();
    }

    void saveHistory() { write("history.json", history); }

    void saveSession(JSONArray tabs, int active) {
        try { session.put("tabs", tabs).put("active", active); } catch (JSONException e) { return; }
        write("session.json", session);
    }

    // --- Vorschläge ------------------------------------------------------------------------------

    record Hint(String title, String url) {}

    List<Hint> hints(String input) {
        String[] words = input.trim().toLowerCase(Locale.ROOT).split("\\s+");
        List<Object[]> found = new ArrayList<>();
        Set<String> seen = new HashSet<>();
        long now = System.currentTimeMillis() / 1000;
        for (JSONArray a : new JSONArray[] {tiles, marks(), history}) {
            for (int i = 0; i < a.length(); i++) {
                JSONObject o = a.optJSONObject(i);
                String url = o.optString("url"), title = o.optString("title"), plain = shorten(url).toLowerCase(Locale.ROOT);
                String hay = title.toLowerCase(Locale.ROOT) + " " + plain;
                boolean fits = !words[0].isEmpty();
                for (String w : words) fits &= hay.contains(w);
                if (!fits || !seen.add(url)) continue;
                double score = a == history ? o.optInt("count") / (1 + (now - o.optLong("last")) / 604800.0) : 1000;
                if (plain.startsWith(words[0])) score *= 8;
                found.add(new Object[] {score, new Hint(title.isEmpty() ? shorten(url) : title, url)});
            }
        }
        found.sort((x, y) -> Double.compare((double) y[0], (double) x[0]));
        List<Hint> out = new ArrayList<>();
        for (int i = 0; i < Math.min(5, found.size()); i++) out.add((Hint) found.get(i)[1]);
        return out;
    }

    static String shorten(String url) { return url.replaceFirst("^https?://(www\\.)?", "").replaceFirst("/$", ""); }
}
