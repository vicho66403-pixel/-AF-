package io.github.grapedjuice.ytmrs;

import android.graphics.Bitmap;
import android.graphics.Color;

/** A dominant cover color, a contrasting secondary hue and a dark surface for lyrics. */
final class SongPalette {
    static final SongPalette NEUTRAL = new SongPalette(0xff4f485d, 0xff313442);
    final int top, glow, bottom, panel;

    SongPalette(int top, int glow, int bottom, int panel) {
        this.top = top;
        this.glow = glow;
        this.bottom = bottom;
        this.panel = panel;
    }

    private SongPalette(int dominant, int accent) {
        top = shade(dominant, 0.89f, 12);
        glow = shade(accent, 0.80f, 12);
        bottom = shade(dominant, 0.21f, 9);
        panel = shade(dominant, 0.30f, 13);
    }

    private static int shade(int color, float scale, int lift) {
        return Color.rgb((int)(Color.red(color) * scale) + lift, (int)(Color.green(color) * scale) + lift,
                (int)(Color.blue(color) * scale) + lift);
    }

    static SongPalette from(Bitmap bitmap) {
        if (bitmap == null) return NEUTRAL;
        int[] count = new int[512], reds = new int[512], greens = new int[512], blues = new int[512];
        int w = bitmap.getWidth(), h = bitmap.getHeight(), best = 0;
        for (int y = 0; y < 30; y++) {
            for (int x = 0; x < 30; x++) {
                int pixel = bitmap.getPixel((x * 2 + 1) * w / 60, (y * 2 + 1) * h / 60);
                if (Color.alpha(pixel) < 128) continue;
                int r = Color.red(pixel), g = Color.green(pixel), b = Color.blue(pixel);
                int bin = (r >> 5) * 64 + (g >> 5) * 8 + (b >> 5);
                count[bin]++;
                reds[bin] += r;
                greens[bin] += g;
                blues[bin] += b;
                if (count[bin] > count[best]) best = bin;
            }
        }
        if (count[best] == 0) return NEUTRAL;
        int dominant = Color.rgb(reds[best] / count[best], greens[best] / count[best], blues[best] / count[best]);
        int accent = dominant, score = 0;
        for (int bin = 0; bin < count.length; bin++) {
            if (count[bin] < 10) continue;
            int r = reds[bin] / count[bin], g = greens[bin] / count[bin], b = blues[bin] / count[bin];
            int distance = Math.abs(r - Color.red(dominant)) + Math.abs(g - Color.green(dominant)) + Math.abs(b - Color.blue(dominant));
            int weight = Math.min(count[bin], 150) * distance;
            if (weight > score) {
                accent = Color.rgb(r, g, b);
                score = weight;
            }
        }
        return new SongPalette(dominant, accent);
    }
}
