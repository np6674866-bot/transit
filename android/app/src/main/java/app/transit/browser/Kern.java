package app.transit.browser;

/** Der Werbeblocker in Rust, siehe android/kern. */
final class Kern {
    static { System.loadLibrary("transit"); }
    private Kern() {}

    static native void start(String ordner, String einstellungen);
    static native boolean ready();
    static native void configure(String einstellungen);
    static native String update();
    /** null: durchlassen, leer: sperren, sonst "Typ\nInhalt" als Ersatz. */
    static native byte[] check(String url, String seite, String quelle, String accept, boolean rahmen, String methode);
    static native boolean blocked(String url);
    static native String improve(String url, boolean unverschluesselt);
    static native boolean active(String url);
    static native String base();
    static native String site(String host);
    static native String hello(String url);
    static native String names(String url, String nachricht);

    /** Beim allerersten Start braucht der Blocker ein paar Sekunden; solange warten Anfragen. */
    static boolean await(long millis) {
        long bis = System.nanoTime() + millis * 1_000_000;
        while (!ready() && System.nanoTime() < bis) {
            try { Thread.sleep(25); } catch (InterruptedException e) { return ready(); }
        }
        return ready();
    }
}
