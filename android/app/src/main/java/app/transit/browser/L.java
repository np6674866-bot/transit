package app.transit.browser;

import android.content.Context;
import android.content.res.Resources;
import org.json.JSONException;
import org.json.JSONObject;

/** Sprache der Oberfläche. Im Code stehen die Texte auf Deutsch, die englischen in ui/en.json. */
final class L {
    private static JSONObject english;
    private static String source = "";
    private L() {}

    /** {@code wanted}: "de", "en" oder "auto" wie das Handy. */
    static void set(Context c, String wanted) {
        String system = Resources.getSystem().getConfiguration().getLocales().get(0).getLanguage();
        String app = c.getResources().getConfiguration().getLocales().get(0).getLanguage();
        boolean german = wanted.equals("de") || !wanted.equals("en") && (app.equals("de") || app.equals(system) && system.equals("de"));
        if (source.isEmpty()) source = Pages.script(c, "en.json");
        try { english = german ? null : new JSONObject(source); } catch (JSONException e) { english = null; }
    }

    static boolean english() { return english != null; }

    /** Dieselben Texte für die eingebauten Seiten. */
    static String script() { return english() ? "window.LANG = " + source + ";" : ""; }

    /** Ein Text in der eingestellten Sprache; {0}, {1} … sind Lücken. */
    static String t(String text, Object... parts) {
        String s = english == null ? text : english.optString(text, text);
        for (int i = 0; i < parts.length; i++) s = s.replace("{" + i + "}", String.valueOf(parts[i]));
        return s;
    }
}
