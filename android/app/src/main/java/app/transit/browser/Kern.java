package app.transit.browser;

/** Der Werbeblocker in Rust, siehe android/kern. */
final class Kern {
    static { System.loadLibrary("transit"); }
    private Kern() {}

    static native void start(String ordner, String einstellungen);
    static native boolean ready();
    static native void configure(String einstellungen);
    static native String update(boolean twitch);
    /** null: durchlassen, leer: sperren, sonst "Typ\nInhalt" als Ersatz. */
    static native byte[] check(String url, String seite, String quelle, String accept, boolean rahmen, String methode);
    static native boolean blocked(String url);
    static native String improve(String url, boolean unverschluesselt);
    static native boolean active(String url);
    static native String base();
    static native String site(String host);
    static native String hello(String url);
    static native String names(String url, String nachricht);

    static native String language(String angabe, String probe);
    static native String languages();
    static native String pairs(String sprache);
    static native boolean speaks(String ordner, String sprache);
    static native String learn(String ordner, String sprache);
    static native int learned();
    static native int stored(String ordner);
    static native void forget(String ordner);
    static native String translator();
    static native String handle();

    /** Beim allerersten Start braucht der Blocker ein paar Sekunden; solange warten Anfragen. */
    static boolean await(long millis) {
        long bis = System.nanoTime() + millis * 1_000_000;
        while (!ready() && System.nanoTime() < bis) {
            try { Thread.sleep(25); } catch (InterruptedException e) { return ready(); }
        }
        return ready();
    }
}
