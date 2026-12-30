package app.transit.browser;

import android.annotation.SuppressLint;
import android.content.Context;
import android.view.MotionEvent;
import android.webkit.WebView;

/** Ansicht einer Webseite, die merkt, wenn man sie über ihren Anfang hinaus nach unten zieht. */
@SuppressLint("ViewConstructor")
final class PageView extends WebView {
    interface Puller {
        /** Weg des Fingers seit dem oberen Ende der Seite, in Pixeln. */
        void pull(float distance);
        void release(float distance);
    }

    private final Puller puller;
    private float now, from = -1, distance;
    private boolean touching;

    PageView(Context context, Puller puller) {
        super(context);
        this.puller = puller;
        setOverScrollMode(OVER_SCROLL_ALWAYS);
    }

    /**
     * Die Engine meldet hier nur, was weder die Seite noch ein Bereich darin zum Blättern gebraucht
     * hat. Karten, Spiele und Listen mitten in der Seite lösen darum nichts aus.
     */
    @Override protected void onOverScrolled(int x, int y, boolean clampedX, boolean clampedY) {
        super.onOverScrolled(x, y, clampedX, clampedY);
        android.util.Log.d("Transit", "über " + y + " " + clampedY + " " + touching + " " + getScrollY() + " " + down + " " + now + " " + from);
        if (clampedY && touching && from < 0 && getScrollY() == 0 && now > down) from = now;
    }

    private float down;

    @SuppressLint("ClickableViewAccessibility")
    @Override public boolean onTouchEvent(MotionEvent e) {
        switch (e.getActionMasked()) {
            case MotionEvent.ACTION_DOWN -> { touching = true; from = -1; distance = 0; down = now = e.getY(); }
            case MotionEvent.ACTION_POINTER_DOWN -> stop(false);
            case MotionEvent.ACTION_MOVE -> {
                now = e.getY();
                if (from >= 0) {
                    distance = Math.max(0, now - from);
                    puller.pull(distance);
                    if (now < from) from = -1;   // Wieder hoch: Ab jetzt blättert man nur.
                }
            }
            case MotionEvent.ACTION_UP -> stop(true);
            case MotionEvent.ACTION_CANCEL -> stop(false);
            default -> { }
        }
        return super.onTouchEvent(e);
    }

    private void stop(boolean finished) {
        if (from >= 0) puller.release(finished ? distance : 0);
        touching = false;
        from = -1;
        distance = 0;
    }
}
