package io.github.grapedjuice.ytmrs;

import android.app.Service;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Message;
import android.os.Messenger;
import android.os.RemoteException;

/** A private, bound connection from the wallpaper process to the player. */
public final class WallpaperPlayback extends Service {
    static final int SUBSCRIBE = 0, COLORS = 1, PHOTO = 2;
    private static Messenger listener;
    private static boolean playing;
    private static SongPalette palette = SongPalette.NEUTRAL;
    private final Messenger incoming = new Messenger(new Handler(Looper.getMainLooper(), message -> {
        if (message.what == SUBSCRIBE && message.replyTo != null) {
            listener = message.replyTo;
            sendColors();
        }
        return true;
    }));

    static void playback(boolean active, SongPalette colors) {
        if (active == playing && colors == palette) return;
        playing = active;
        palette = colors;
        sendColors();
    }

    private static void sendColors() {
        if (listener == null) return;
        Message message = Message.obtain(null, COLORS);
        message.arg1 = playing ? 1 : 0;
        Bundle data = new Bundle();
        data.putIntArray("colors", new int[]{palette.top, palette.glow, palette.bottom, palette.panel});
        message.setData(data);
        send(message);
    }

    static void photoChanged() { send(Message.obtain(null, PHOTO)); }

    private static void send(Message message) {
        if (listener == null) return;
        try { listener.send(message); }
        catch (RemoteException disconnected) { listener = null; }
    }

    @Override public IBinder onBind(Intent intent) { return incoming.getBinder(); }
    @Override public boolean onUnbind(Intent intent) {
        listener = null;
        return super.onUnbind(intent);
    }
}
