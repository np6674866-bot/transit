package app.transit.browser;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;

/**
 * Hält die App wach, solange eine Seite Ton abspielt, auch hinter anderen Apps und bei
 * ausgeschaltetem Bildschirm, und zeigt dafür die Steuerung von Android.
 */
public final class Audio extends Service {
    /** Was gerade spielt. Alles hier läuft im Hauptthread. */
    static final class Sound {
        Object owner;
        String title = "", by = "";
        Bitmap icon;
        boolean playing;
        double length, at;
        float rate = 1;
        Intent open;
        java.util.function.Consumer<String> command;
        /** Aufgerufen, wenn länger nichts mehr spielt. */
        Runnable idle;
    }

    private static final int ID = 1;
    private static final String CHANNEL = "ton";
    /** So lange bleibt die Steuerung nach einer Pause stehen. */
    private static final long PATIENCE = 10 * 60_000;
    private static Sound now;
    private static Audio running;
    private static boolean starting;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final Runnable GIVE_UP = Audio::end;

    private MediaSession session;
    private PowerManager.WakeLock wake;
    private final BroadcastReceiver unplugged = new BroadcastReceiver() {
        @Override public void onReceive(Context c, Intent i) { command("pause"); }
    };

    static void report(Context c, Sound s) {
        // Was pausiert ist, verdrängt nichts, was anderswo spielt.
        if (!s.playing && (now == null || now.owner != s.owner)) return;
        if (now != null && now.owner != s.owner && now.playing) now.command.accept("pause");
        now = s;
        MAIN.removeCallbacks(GIVE_UP);
        if (!s.playing) MAIN.postDelayed(GIVE_UP, PATIENCE);
        if (running != null) { running.show(); return; }
        if (starting || !s.playing) return;
        try {
            c.getApplicationContext().startForegroundService(new Intent(c, Audio.class));
            starting = true;
        } catch (IllegalStateException e) { /* Android erlaubt es gerade nicht; der Ton läuft ohne Steuerung */ }
    }

    /** Der Tab ist zu oder zeigt eine andere Seite. */
    static void drop(Object owner) { if (now != null && now.owner == owner) end(); }

    static void halt(Object owner) { if (now != null && now.owner == owner) { now.command.accept("pause"); end(); } }

    static boolean playing(Object owner) { return now != null && now.owner == owner && now.playing; }

    private static void end() {
        MAIN.removeCallbacks(GIVE_UP);
        Sound s = now;
        now = null;
        Audio old = running;
        running = null;   // Spielt gleich wieder etwas, soll ein neuer Dienst entstehen.
        if (old != null) old.stopSelf();
        if (s != null && s.idle != null) s.idle.run();
    }

    private static void command(String what) { if (now != null) now.command.accept(what); }

    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public void onCreate() {
        super.onCreate();
        running = this;
        starting = false;
        NotificationChannel channel = new NotificationChannel(CHANNEL, L.t("Wiedergabe"), NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);
        wake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "transit:ton");
        wake.setReferenceCounted(false);
        session = new MediaSession(this, "Transit");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { command("play"); }
            @Override public void onPause() { command("pause"); }
            @Override public void onStop() { command("pause"); }
            @Override public void onSeekTo(long at) { command("seek " + at / 1000.0); }
        });
        session.setActive(true);
        IntentFilter noisy = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(unplugged, noisy, RECEIVER_NOT_EXPORTED); else registerReceiver(unplugged, noisy);
    }

    @Override public int onStartCommand(Intent intent, int flags, int id) {
        String what = intent == null ? null : intent.getAction();
        show();   // Android verlangt die Benachrichtigung auch dann, wenn es gleich wieder vorbei ist.
        if (now == null) stopSelf();
        else if ("ende".equals(what)) { running = this; command("pause"); end(); }
        else if (what != null) command(what);
        return START_NOT_STICKY;
    }

    /** Transit wurde aus der App-Übersicht gewischt. */
    @Override public void onTaskRemoved(Intent root) { command("pause"); end(); }

    private PendingIntent action(String what) {
        return PendingIntent.getService(this, 0, new Intent(this, Audio.class).setAction(what), PendingIntent.FLAG_IMMUTABLE);
    }

    private void show() {
        Sound s = now != null ? now : new Sound();
        MediaMetadata.Builder about = new MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, s.title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, s.by).putLong(MediaMetadata.METADATA_KEY_DURATION, s.length > 0 ? (long) (s.length * 1000) : -1);
        if (s.icon != null) about.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, s.icon);
        session.setMetadata(about.build());
        session.setPlaybackState(new PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_STOP | (s.length > 0 ? PlaybackState.ACTION_SEEK_TO : 0))
            .setState(s.playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, (long) (s.at * 1000), s.playing ? s.rate : 0).build());
        Notification.Action toggle = new Notification.Action.Builder(Icon.createWithResource(this, s.playing ? R.drawable.z_pause : R.drawable.z_play),
            s.playing ? L.t("Pause") : L.t("Abspielen"), action(s.playing ? "pause" : "play")).build();
        Notification.Builder b = new Notification.Builder(this, CHANNEL).setSmallIcon(R.drawable.z_planet).setContentTitle(s.title).setContentText(s.by)
            .setLargeIcon(s.icon).setShowWhen(false).setOngoing(s.playing).setVisibility(Notification.VISIBILITY_PUBLIC).setCategory(Notification.CATEGORY_TRANSPORT)
            .addAction(toggle).setDeleteIntent(action("ende"))
            .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0));
        if (Build.VERSION.SDK_INT >= 31) b.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE);
        if (s.open != null) b.setContentIntent(PendingIntent.getActivity(this, 1, s.open, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT));
        if (Build.VERSION.SDK_INT >= 29) startForeground(ID, b.build(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        else startForeground(ID, b.build());
        if (s.playing) wake.acquire(6 * 3600_000L); else if (wake.isHeld()) wake.release();
    }

    @Override public void onDestroy() {
        if (running == this) running = null;
        unregisterReceiver(unplugged);
        if (wake.isHeld()) wake.release();
        session.release();
        super.onDestroy();
    }
}
