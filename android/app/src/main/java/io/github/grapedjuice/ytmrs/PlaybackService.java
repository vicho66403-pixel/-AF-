package io.github.grapedjuice.ytmrs;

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
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import android.os.Process;
import android.os.SystemClock;
import android.util.Log;

import java.io.InputStream;
import java.net.URL;
import java.net.URLConnection;

/**
 * Keeps the app playing in the background, with the media notification, lock screen and
 * headphone buttons. The audio itself is the Rust library's. All static state is touched
 * on the main thread only.
 */
public class PlaybackService extends Service {
    private static final String TAG = "ytm-rs";
    private static final String CHANNEL = "playback";
    private static final int ID = 1;

    // controls.rs's event numbers.
    private static final int PLAY = 0, PAUSE = 1, TOGGLE = 2, NEXT = 3, PREVIOUS = 4, STOP = 5, SEEK = 6;
    // controls.rs's states.
    private static final int STOPPED = 0, PLAYING = 2;

    private static PlaybackService running;
    private static boolean starting;
    private static String title = "", artist = "", album = "", cover = "";
    private static long duration, position;
    /** When `position` was the position: the system counts on from there while playing. */
    private static long positionAt;
    private static int state = STOPPED;
    private static boolean linear;
    private static Bitmap art;
    private static SongPalette palette = SongPalette.NEUTRAL;
    private static String lyricLine = "", nextLine = "";
    private static int lyricStatus;

    private MediaSession session;
    private PowerManager.WakeLock wake;
    private AudioFocusRequest focus;
    private boolean focused;
    /** Paused by a call or another app for a moment: play again after it. */
    private boolean interrupted;
    private boolean promoted;

    private final BroadcastReceiver noisy = new BroadcastReceiver() {
        @Override
        public void onReceive(Context context, Intent intent) {
            // A later focus gain must not undo a headphone disconnect.
            transport(PAUSE, 0);
        }
    };

    private static String saveId = "";
    private static long saveGeneration;
    private static boolean signedIn, saved;

    static void setWidgetRating(Context context, String id, long generation, boolean auth, boolean liked) {
        if (!saveId.equals(id) || saveGeneration != generation) {
            if (running != null) running.interrupted = false;
            lyricStatus = 0;
            lyricLine = "";
            nextLine = "";
        }
        saveId = id;
        saveGeneration = generation;
        signedIn = auth;
        saved = liked;
        updateWidgets(context);
    }

    static void setWidgetLyrics(Context context, String id, long generation, int status, String line, String next) {
        if (!saveId.equals(id) || saveGeneration != generation) return;
        lyricStatus = status;
        lyricLine = line;
        nextLine = next;
        if (running != null && state != STOPPED) PlaybackWidget.updateLyrics(context, status, line, next);
    }

    static void saveFromWidget(Context context, Intent intent) {
        if (running != null && state != STOPPED && signedIn && !saved && !saveId.isEmpty()
                && saveId.equals(intent.getStringExtra("track"))
                && saveGeneration == intent.getLongExtra("generation", -1)) {
            nativeSave(saveId, saveGeneration);
        } else {
            updateWidgets(context);
        }
    }

    static native void nativeSave(String id, long generation);

    static void updateWidgets(Context context) {
        boolean active = running != null && state != STOPPED;
        WallpaperPlayback.playback(active && state == PLAYING, palette);
        PlaybackWidget.update(context, active, state == PLAYING, title, artist, art, saveId, saveGeneration,
                signedIn, saved, palette, active ? lyricStatus : -1, lyricLine, nextLine);
    }

    static void widgetButton(Context context, String action) {
        if (running == null || state == STOPPED) {
            updateWidgets(context);
            return;
        }
        if (PlaybackWidget.PREVIOUS.equals(action)) running.transport(PREVIOUS, 0);
        if (PlaybackWidget.TOGGLE.equals(action)) running.transport(TOGGLE, 0);
        if (PlaybackWidget.NEXT.equals(action)) running.transport(NEXT, 0);
    }

    static native void nativeMedia(int code, long millis);

    static void metadata(String newTitle, String newArtist, String newAlbum, String newCover, long millis) {
        boolean changed = !newCover.equals(cover);
        boolean widgetChanged = changed || !newTitle.equals(title) || !newArtist.equals(artist);
        title = newTitle;
        artist = newArtist;
        album = newAlbum;
        duration = millis;
        if (changed) {
            cover = newCover;
            art = null;
            palette = SongPalette.NEUTRAL;
            load(newCover);
        }
        if (running != null) {
            running.show();
            if (widgetChanged) updateWidgets(running);
        }
    }

    static void state(Context context, int newState, long millis) {
        boolean stateChanged = state != newState;
        state = newState;
        position = millis;
        positionAt = SystemClock.elapsedRealtime();
        if (running != null) {
            if (stateChanged && newState == PLAYING) running.interrupted = false;
            running.show();
            if (stateChanged) updateWidgets(context);
        } else {
            ensureStarted(context);
        }
    }

    static void linearPlayback(boolean enabled) {
        if (linear == enabled) return;
        linear = enabled;
        if (running != null) running.show();
    }

    static void ensureStarted(Context context) {
        if (running == null && state == PLAYING && !starting) {
            try {
                context.startForegroundService(new Intent(context, PlaybackService.class));
                starting = true;
            } catch (IllegalStateException e) {
                Log.w(TAG, "couldn't start the playback service", e);
            }
        }
    }

    private static void load(String from) {
        if (from.isEmpty()) {
            return;
        }
        Handler main = new Handler(Looper.getMainLooper());
        new Thread(() -> {
            try {
                URLConnection connection = new URL(from.contains("://") ? from : "file://" + from).openConnection();
                connection.setConnectTimeout(10_000);
                connection.setReadTimeout(10_000);
                try (InputStream in = connection.getInputStream()) {
                    Bitmap loaded = BitmapFactory.decodeStream(in);
                    SongPalette colors = SongPalette.from(loaded);
                    main.post(() -> {
                        if (from.equals(cover)) {
                            art = loaded;
                            palette = colors;
                            if (running != null) {
                                running.show();
                                updateWidgets(running);
                            }
                        }
                    });
                }
            } catch (Exception e) {
                Log.w(TAG, "couldn't load the cover", e);
            }
        }).start();
    }

    @Override
    public void onCreate() {
        super.onCreate();
        NotificationChannel channel = new NotificationChannel(CHANNEL, getString(R.string.app_name), NotificationManager.IMPORTANCE_LOW);
        getSystemService(NotificationManager.class).createNotificationChannel(channel);
        session = new MediaSession(this, TAG);
        session.setSessionActivity(player());
        session.setCallback(new MediaSession.Callback() {
            @Override
            public void onPlay() {
                transport(PLAY, 0);
            }

            @Override
            public void onPause() {
                transport(PAUSE, 0);
            }

            @Override
            public void onSkipToNext() {
                transport(NEXT, 0);
            }

            @Override
            public void onSkipToPrevious() {
                transport(PREVIOUS, 0);
            }

            @Override
            public void onStop() {
                transport(STOP, 0);
            }

            @Override
            public void onSeekTo(long millis) {
                transport(SEEK, millis);
            }
        });
        session.setActive(true);
        wake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "ytm-rs:playback");
        wake.setReferenceCounted(false);
        focus = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                        .build())
                .setOnAudioFocusChangeListener(this::focusChanged)
                .build();
        registerReceiver(noisy, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY));
        running = this;
        starting = false;
        updateWidgets(this);
    }

    private void transport(int command, long millis) {
        if (linear && (command == SEEK || command == PREVIOUS || command == NEXT)) return;
        if (command != SEEK) interrupted = false;
        nativeMedia(command, millis);
    }

    private void focusChanged(int change) {
        if (change == AudioManager.AUDIOFOCUS_GAIN) {
            if (interrupted) {
                interrupted = false;
                nativeMedia(PLAY, 0);
            }
        } else if (change == AudioManager.AUDIOFOCUS_LOSS_TRANSIENT) {
            // Android can deliver another loss after the player has acknowledged the first pause.
            if (state == PLAYING && !interrupted) {
                interrupted = true;
                nativeMedia(PAUSE, 0);
            }
        } else if (change == AudioManager.AUDIOFOCUS_LOSS) {
            focused = false;
            transport(PAUSE, 0);
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        startForeground(ID, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
        promoted = true;
        int button = intent == null ? -1 : intent.getIntExtra("button", -1);
        if (button >= 0) {
            transport(button, 0);
        }
        show();
        return START_NOT_STICKY;
    }

    private void show() {
        if (!promoted) return;
        if (state == STOPPED) {
            stopSelf();
            return;
        }
        boolean playing = state == PLAYING;
        MediaMetadata.Builder metadata = new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putString(MediaMetadata.METADATA_KEY_ALBUM, album)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, duration > 0 ? duration : -1);
        if (art != null) {
            metadata.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art);
        }
        session.setMetadata(metadata.build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE
                        | PlaybackState.ACTION_STOP | (linear ? 0L : PlaybackState.ACTION_SKIP_TO_NEXT
                        | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO))
                // Stamped with when it was read: this is also redrawn for a new cover or a
                // button, long after, which mustn't wind the progress bar back.
                .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, position, playing ? 1f : 0f, positionAt)
                .build());
        if (playing) {
            if (!wake.isHeld()) wake.acquire();
            if (!focused) {
                focused = getSystemService(AudioManager.class).requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            }
        } else if (wake.isHeld()) {
            wake.release();
        }
        getSystemService(NotificationManager.class).notify(ID, notification());
    }

    private Notification notification() {
        boolean playing = state == PLAYING;
        Notification.Builder builder = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_af)
                .setContentTitle(title)
                .setContentText(artist)
                .setContentIntent(player())
                .setOngoing(playing)
                .setOnlyAlertOnce(true)
                .setVisibility(Notification.VISIBILITY_PUBLIC);
        if (!linear) builder.addAction(action(android.R.drawable.ic_media_previous, PREVIOUS));
        builder.addAction(action(playing ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play, TOGGLE));
        if (!linear) builder.addAction(action(android.R.drawable.ic_media_next, NEXT));
        builder.setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken())
                .setShowActionsInCompactView(linear ? new int[]{0} : new int[]{0, 1, 2}));
        if (art != null) {
            builder.setLargeIcon(art);
        }
        return builder.build();
    }

    /** What a tap on the notification or media panel opens: the app, on Now playing. */
    private PendingIntent player() {
        Intent intent = new Intent(this, MainActivity.class).putExtra(MainActivity.PLAYER, true).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(this, 0, intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private Notification.Action action(int icon, int button) {
        Intent intent = new Intent(this, PlaybackService.class).putExtra("button", button);
        PendingIntent send = PendingIntent.getService(this, button + 1, intent, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Action.Builder(Icon.createWithResource(this, icon), "", send).build();
    }

    @Override
    public void onTaskRemoved(Intent root) {
        // Swiped away from the recent apps: the music goes with it. The audio and the one
        // event loop belong to the process, so the whole of it ends.
        PlaybackWidget.clear(this);
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
        Process.killProcess(Process.myPid());
    }

    @Override
    public void onDestroy() {
        running = null;
        starting = false;
        updateWidgets(this);
        unregisterReceiver(noisy);
        getSystemService(AudioManager.class).abandonAudioFocusRequest(focus);
        if (wake.isHeld()) {
            wake.release();
        }
        session.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
