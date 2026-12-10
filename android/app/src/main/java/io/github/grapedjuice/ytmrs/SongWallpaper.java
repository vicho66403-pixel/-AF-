package io.github.grapedjuice.ytmrs;

import android.app.WallpaperColors;
import android.content.Context;
import android.content.ComponentName;
import android.content.Intent;
import android.content.ServiceConnection;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ImageDecoder;
import android.graphics.LinearGradient;
import android.graphics.Paint;
import android.graphics.RadialGradient;
import android.graphics.RectF;
import android.graphics.Shader;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.IBinder;
import android.os.Message;
import android.os.Messenger;
import android.os.RemoteException;
import android.service.wallpaper.WallpaperService;
import android.util.AtomicFile;
import android.util.Log;
import android.view.SurfaceHolder;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.util.HashSet;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class SongWallpaper extends WallpaperService {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final ExecutorService PHOTOS = Executors.newSingleThreadExecutor();
    private static final Set<SongEngine> engines = new HashSet<>();
    private static boolean playing, requestedPhoto;
    private static SongPalette palette = SongPalette.NEUTRAL;
    private static Bitmap restPhoto;
    private static WallpaperColors restColors;

    private final Messenger incoming = new Messenger(new Handler(Looper.getMainLooper(), message -> {
        if (message.what == WallpaperPlayback.COLORS) {
            int[] c = message.getData().getIntArray("colors");
            if (c != null && c.length == 4) playback(message.arg1 != 0, new SongPalette(c[0], c[1], c[2], c[3]));
        } else if (message.what == WallpaperPlayback.PHOTO) {
            loadRestPhoto(this, true);
        }
        return true;
    }));
    private final ServiceConnection connection = new ServiceConnection() {
        @Override public void onServiceConnected(ComponentName name, IBinder binder) {
            Message subscribe = Message.obtain(null, WallpaperPlayback.SUBSCRIBE);
            subscribe.replyTo = incoming;
            try { new Messenger(binder).send(subscribe); }
            catch (RemoteException unavailable) { playback(false, SongPalette.NEUTRAL); }
        }
        @Override public void onServiceDisconnected(ComponentName name) { playback(false, SongPalette.NEUTRAL); }
    };
    private boolean bound;

    @Override public void onCreate() {
        super.onCreate();
        bound = bindService(new Intent(this, WallpaperPlayback.class), connection, BIND_AUTO_CREATE | BIND_WAIVE_PRIORITY);
    }
    @Override public void onDestroy() {
        if (bound) unbindService(connection);
        playback(false, SongPalette.NEUTRAL);
        super.onDestroy();
    }
    static void playback(boolean active, SongPalette coverColors) {
        if (active == playing && palette == coverColors) return;
        playing = active;
        palette = coverColors;
        redraw();
    }

    private static void redraw() {
        for (SongEngine engine : engines) {
            if (engine.isVisible()) engine.draw();
            engine.notifyColorsChanged();
        }
    }

    private static AtomicFile photoFile(Context context) {
        return new AtomicFile(new File(context.getFilesDir(), "wallpaper-idle.jpg"));
    }

    private static void publishPhoto(Bitmap image, WallpaperColors colors) {
        restPhoto = image;
        restColors = colors;
        redraw();
    }

    // The picker grants access to the selected item. Keep a bounded private copy so it works offline.
    static void savePhoto(Context context, Uri uri) {
        Context app = context.getApplicationContext();
        PHOTOS.execute(() -> {
            try {
                Bitmap image = ImageDecoder.decodeBitmap(ImageDecoder.createSource(app.getContentResolver(), uri),
                        (decoder, info, source) -> {
                            decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
                            int w = info.getSize().getWidth(), h = info.getSize().getHeight();
                            float scale = Math.min(1f, 2160f / Math.max(w, h));
                            decoder.setTargetSize(Math.max(1, Math.round(w * scale)), Math.max(1, Math.round(h * scale)));
                        });
                AtomicFile file = photoFile(app);
                FileOutputStream out = file.startWrite();
                try {
                    if (!image.compress(Bitmap.CompressFormat.JPEG, 90, out)) throw new IOException("JPEG encode failed");
                    file.finishWrite(out);
                } catch (IOException | RuntimeException e) {
                    file.failWrite(out);
                    throw e;
                }
                MAIN.post(() -> {
                    WallpaperPlayback.photoChanged();
                    Toast.makeText(app, R.string.wallpaper_photo_saved, Toast.LENGTH_SHORT).show();
                });
            } catch (IOException | RuntimeException e) {
                Log.w("ytm-rs", "Reading the selected wallpaper photo", e);
                MAIN.post(() -> Toast.makeText(app, R.string.wallpaper_photo_error, Toast.LENGTH_SHORT).show());
            }
        });
    }

    private static void loadRestPhoto(Context context, boolean reload) {
        if (requestedPhoto && !reload) return;
        requestedPhoto = true;
        Context app = context.getApplicationContext();
        PHOTOS.execute(() -> {
            AtomicFile file = photoFile(app);
            if (!file.getBaseFile().exists()) return;
            try (java.io.FileInputStream input = file.openRead()) {
                Bitmap image = BitmapFactory.decodeStream(input);
                if (image != null) {
                    WallpaperColors colors = WallpaperColors.fromBitmap(image);
                    MAIN.post(() -> publishPhoto(image, colors));
                }
            } catch (IOException | RuntimeException e) {
                Log.w("ytm-rs", "Loading the idle wallpaper", e);
            }
        });
    }

    @Override public Engine onCreateEngine() { return new SongEngine(); }

    static void paint(Canvas canvas, SongPalette colors, Bitmap photo) {
        int w = canvas.getWidth(), h = canvas.getHeight();
        if (w < 1 || h < 1) return;
        Paint paint = new Paint(Paint.FILTER_BITMAP_FLAG | Paint.DITHER_FLAG);
        if (photo != null) {
            float scale = Math.max((float)w / photo.getWidth(), (float)h / photo.getHeight());
            float dx = (w - photo.getWidth() * scale) / 2f, dy = (h - photo.getHeight() * scale) / 2f;
            canvas.drawBitmap(photo, null, new RectF(dx, dy, w - dx, h - dy), paint);
            return;
        }
        paint.setShader(new LinearGradient(0, 0, w * .7f, h, colors.top, colors.bottom, Shader.TileMode.CLAMP));
        canvas.drawRect(0, 0, w, h, paint);
        paint.setShader(new RadialGradient(w * .88f, h * .42f, Math.max(w, h) * .72f,
                colors.glow, colors.glow & 0x00ffffff, Shader.TileMode.CLAMP));
        canvas.drawRect(0, 0, w, h, paint);
    }

    private final class SongEngine extends Engine {
        private boolean surface;

        @Override public void onCreate(SurfaceHolder holder) {
            super.onCreate(holder);
            engines.add(this);
            loadRestPhoto(SongWallpaper.this, false);
        }
        @Override public void onVisibilityChanged(boolean visible) { if (visible) draw(); }
        @Override public void onSurfaceChanged(SurfaceHolder holder, int format, int width, int height) {
            super.onSurfaceChanged(holder, format, width, height);
            surface = true;
            draw();
        }
        @Override public void onSurfaceRedrawNeeded(SurfaceHolder holder) { draw(); }
        @Override public void onSurfaceDestroyed(SurfaceHolder holder) {
            surface = false;
            super.onSurfaceDestroyed(holder);
        }
        @Override public void onDestroy() {
            engines.remove(this);
            super.onDestroy();
        }
        @Override public WallpaperColors onComputeColors() {
            if (!playing && restColors != null) return restColors;
            SongPalette colors = playing ? palette : SongPalette.NEUTRAL;
            return new WallpaperColors(Color.valueOf(colors.top), Color.valueOf(colors.glow), Color.valueOf(colors.bottom));
        }
        void draw() {
            if (!surface) return;
            SurfaceHolder holder = getSurfaceHolder();
            Canvas canvas = holder.lockCanvas();
            if (canvas == null) return;
            try {
                paint(canvas, playing ? palette : SongPalette.NEUTRAL, playing ? null : restPhoto);
            } finally {
                holder.unlockCanvasAndPost(canvas);
            }
        }
    }
}
