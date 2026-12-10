package io.github.grapedjuice.ytmrs;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.view.View;
import android.net.Uri;
import android.widget.RemoteViews;

public final class PlaybackWidget extends AppWidgetProvider {
    static final String SAVE = "io.github.grapedjuice.ytmrs.widget.SAVE";
    static final String PREVIOUS = "io.github.grapedjuice.ytmrs.widget.PREVIOUS";
    static final String TOGGLE = "io.github.grapedjuice.ytmrs.widget.TOGGLE";
    static final String NEXT = "io.github.grapedjuice.ytmrs.widget.NEXT";

    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        PlaybackService.updateWidgets(context);
    }

    @Override
    public void onReceive(Context context, Intent intent) {
        String action = intent.getAction();
        if (SAVE.equals(action)) {
            PlaybackService.saveFromWidget(context, intent);
        } else if (PREVIOUS.equals(action) || TOGGLE.equals(action) || NEXT.equals(action)) {
            PlaybackService.widgetButton(context, action);
        } else {
            super.onReceive(context, intent);
        }
    }

    static void clear(Context context) {
        WallpaperPlayback.playback(false, SongPalette.NEUTRAL);
        update(context, false, false, "", "", null, "", 0, false, false, SongPalette.NEUTRAL, -1, "", "");
    }

    static void update(Context context, boolean active, boolean playing,
                       String title, String artist, Bitmap art, String trackId, long generation, boolean signedIn, boolean saved,
                       SongPalette palette, int lyricStatus, String line, String nextLine) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        ComponentName provider = new ComponentName(context, PlaybackWidget.class);
        int[] ids = manager.getAppWidgetIds(provider);
        if (ids.length == 0) return;

        RemoteViews views = new RemoteViews(context.getPackageName(), R.layout.playback_widget);
        views.setInt(R.id.lyric_panel, "setBackgroundColor", active ? palette.panel : SongPalette.NEUTRAL.panel);
        bindLyrics(context, views, lyricStatus, line, nextLine);
        views.setTextViewText(R.id.track, active && !title.isEmpty() ? title : context.getString(R.string.widget_brand));
        views.setTextViewText(R.id.artist, active ? artist : context.getString(R.string.widget_open));
        if (active && art != null) {
            // Launcher updates cross a Binder boundary. Send only a thumbnail.
            int edge = Math.max(art.getWidth(), art.getHeight());
            float scale = Math.min(1f, 480f / edge);
            Bitmap thumb = Bitmap.createScaledBitmap(art, Math.max(1, Math.round(art.getWidth() * scale)),
                    Math.max(1, Math.round(art.getHeight() * scale)), true);
            views.setImageViewBitmap(R.id.cover, thumb);
        } else {
            views.setImageViewResource(R.id.cover, R.drawable.widget_fallback);
        }
        int visibility = active ? View.VISIBLE : View.INVISIBLE;
        views.setViewVisibility(R.id.previous, visibility);
        views.setViewVisibility(R.id.next, visibility);
        views.setViewVisibility(R.id.save, visibility);
        views.setImageViewResource(R.id.save, saved ? R.drawable.widget_heart_filled : R.drawable.widget_heart);
        views.setContentDescription(R.id.save, context.getString(saved ? R.string.widget_saved
                : signedIn ? R.string.widget_save : R.string.widget_sign_in));
        views.setImageViewResource(R.id.toggle, active && playing
                ? R.drawable.widget_pause : R.drawable.widget_play);
        int label = !active ? R.string.widget_open : (playing ? R.string.widget_pause : R.string.widget_play);
        views.setContentDescription(R.id.toggle, context.getString(label));

        Intent open = new Intent(context, MainActivity.class)
                .setAction("io.github.grapedjuice.ytmrs.widget.OPEN")
                .putExtra(MainActivity.PLAYER, active)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        PendingIntent player = PendingIntent.getActivity(context, 0, open,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        views.setOnClickPendingIntent(R.id.info, player);
        PendingIntent save = null;
        if (active && !signedIn) {
            save = player;
        } else if (active && !saved && !trackId.isEmpty()) {
            Uri identity = new Uri.Builder().scheme("ytmrs-widget").authority("save")
                    .appendPath(trackId).appendPath(Long.toString(generation)).build();
            Intent intent = new Intent(context, PlaybackWidget.class).setAction(SAVE).setData(identity)
                    .putExtra("track", trackId).putExtra("generation", generation);
            save = PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE);
        }
        views.setOnClickPendingIntent(R.id.save, save);
        views.setOnClickPendingIntent(R.id.toggle, active ? button(context, TOGGLE) : player);
        views.setOnClickPendingIntent(R.id.previous, active ? button(context, PREVIOUS) : null);
        views.setOnClickPendingIntent(R.id.next, active ? button(context, NEXT) : null);
        manager.updateAppWidget(ids, views);
    }

    static void updateLyrics(Context context, int status, String line, String nextLine) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        int[] ids = manager.getAppWidgetIds(new ComponentName(context, PlaybackWidget.class));
        if (ids.length == 0) return;
        RemoteViews views = new RemoteViews(context.getPackageName(), R.layout.playback_widget);
        bindLyrics(context, views, status, line, nextLine);
        manager.partiallyUpdateAppWidget(ids, views);
    }

    private static void bindLyrics(Context context, RemoteViews views, int status, String line, String nextLine) {
        String text = switch (status) {
            case 0 -> context.getString(R.string.widget_loading);
            case 1 -> context.getString(R.string.widget_no_sync);
            case 2 -> context.getString(R.string.widget_break);
            case 3 -> line;
            default -> context.getString(R.string.widget_idle);
        };
        views.setTextViewText(R.id.lyric_line, text);
        views.setTextViewText(R.id.lyric_next, nextLine);
        views.setViewVisibility(R.id.lyric_next, status >= 2 && !nextLine.isEmpty() ? View.VISIBLE : View.GONE);
    }

    private static PendingIntent button(Context context, String action) {
        Intent intent = new Intent(context, PlaybackWidget.class).setAction(action);
        return PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE);
    }
}
