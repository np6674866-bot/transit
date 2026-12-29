package app.transit.browser;

/** Eine als App abgelegte Website: eine Seite im eigenen Fenster, ohne Adressleiste und Tabs. */
public final class AppActivity extends MainActivity {
    @Override boolean isApp() { return true; }
}
