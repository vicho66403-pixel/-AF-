package io.github.grapedjuice.ytmrs;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Insets;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.webkit.CookieManager;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.net.URI;
import java.net.URISyntaxException;

/** Signs in on Spotify's own site, with a browser profile isolated from the rest of the app. */
public final class SpotifySignInActivity extends Activity {
    static final String SESSION = "spotify-session";
    private static final String PLAYER = "https://open.spotify.com/";
    private static final String LOGIN = "https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
    private static boolean profileInitialized;

    private CookieManager cookies;
    private WebView browser;
    private TextView status;
    private Button retry;
    private int statusMessage;
    private boolean resumed;
    private int checksRemaining;
    private final Runnable checkSession = this::checkSession;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        try {
            if (!profileInitialized) {
                // Set before touching any WebView API in this activity's process.
                WebView.setDataDirectorySuffix("spotify_sign_in");
                profileInitialized = true;
            }
            cookies = CookieManager.getInstance();
            cookies.setAcceptCookie(true);
            browser = new WebView(this);
        } catch (RuntimeException unavailable) {
            setResult(RESULT_FIRST_USER);
            finish();
            return;
        }

        WebSettings settings = browser.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        cookies.setAcceptThirdPartyCookies(browser, false);
        browser.setWebViewClient(new SpotifyPage());
        setContentView(layout());
        showStatus(R.string.spotify_sign_in_loading, false);
        // A new connection can use a different account. Only this process's jar is cleared.
        cookies.removeAllCookies(ignored -> {
            if (browser != null && !isFinishing()) loadLogin();
        });
    }

    private View layout() {
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            Insets margin = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            view.setPadding(margin.left, margin.top, margin.right, margin.bottom);
            return WindowInsets.CONSUMED;
        });
        LinearLayout header = new LinearLayout(this);
        header.setGravity(Gravity.CENTER_VERTICAL);
        int gap = Math.round(16 * getResources().getDisplayMetrics().density);
        header.setPadding(gap, 0, gap / 2, 0);
        TextView title = new TextView(this);
        title.setText(R.string.spotify_sign_in_title);
        title.setTextSize(18);
        header.addView(title, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1));
        Button close = new Button(this);
        close.setText(R.string.spotify_sign_in_close);
        close.setOnClickListener(v -> finish());
        header.addView(close);
        root.addView(header);

        status = new TextView(this);
        status.setPadding(gap, gap / 2, gap, gap / 2);
        status.setVisibility(View.GONE);
        root.addView(status);
        retry = new Button(this);
        retry.setText(R.string.spotify_sign_in_retry);
        retry.setVisibility(View.GONE);
        retry.setOnClickListener(v -> loadLogin());
        root.addView(retry);
        root.addView(browser, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        return root;
    }

    private void loadLogin() {
        showStatus(R.string.spotify_sign_in_loading, false);
        browser.loadUrl(LOGIN);
    }

    private void showStatus(int message, boolean canRetry) {
        statusMessage = message;
        status.setText(message);
        status.setVisibility(View.VISIBLE);
        retry.setVisibility(canRetry ? View.VISIBLE : View.GONE);
    }

    private void pageAvailable(String url) {
        if (statusMessage == R.string.spotify_sign_in_loading) {
            status.setVisibility(View.GONE);
            statusMessage = 0;
        }
        startSessionCheck(url);
    }

    private final class SpotifyPage extends WebViewClient {
        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            if (!request.isForMainFrame() || allowedHost(request.getUrl().toString()) != null) return false;
            showStatus(R.string.spotify_sign_in_use_spotify, true);
            return true;
        }

        @Override
        public void onPageStarted(WebView view, String url, android.graphics.Bitmap favicon) {
            view.removeCallbacks(checkSession);
            if (allowedHost(url) == null) {
                view.stopLoading();
                showStatus(R.string.spotify_sign_in_use_spotify, true);
            }
        }

        @Override
        public void onPageCommitVisible(WebView view, String url) {
            // The session may be ready before the player finishes loading its assets.
            pageAvailable(url);
        }

        @Override
        public void onPageFinished(WebView view, String url) {
            pageAvailable(url);
        }

        @Override
        public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
            if (request.isForMainFrame()) showStatus(R.string.spotify_sign_in_load_failed, true);
        }

        @Override
        public void onReceivedHttpError(WebView view, WebResourceRequest request, WebResourceResponse error) {
            if (request.isForMainFrame()) showStatus(R.string.spotify_sign_in_load_failed, true);
        }

        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            destroyBrowser();
            setResult(RESULT_FIRST_USER);
            finish();
            return true;
        }
    }

    private void startSessionCheck(String url) {
        if (!"open.spotify.com".equals(allowedHost(url))) return;
        checksRemaining = 20;
        browser.removeCallbacks(checkSession);
        checkSession();
    }

    private void checkSession() {
        if (!resumed || browser == null || isFinishing() || !"open.spotify.com".equals(allowedHost(browser.getUrl()))) return;
        String session = spotifySession(cookies.getCookie(PLAYER));
        if (session != null) {
            setResult(RESULT_OK, new Intent().putExtra(SESSION, session));
            finish();
        } else if (--checksRemaining > 0) {
            browser.postDelayed(checkSession, 350);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
        if (browser != null) {
            browser.onResume();
            startSessionCheck(browser.getUrl());
        }
    }

    @Override
    protected void onPause() {
        resumed = false;
        if (browser != null) {
            browser.removeCallbacks(checkSession);
            browser.onPause();
        }
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        destroyBrowser();
        if (cookies != null) cookies.removeAllCookies(ignored -> cookies.flush());
        super.onDestroy();
    }

    private void destroyBrowser() {
        if (browser != null) {
            browser.removeCallbacks(checkSession);
            if (browser.getParent() instanceof ViewGroup parent) parent.removeView(browser);
            browser.destroy();
            browser = null;
        }
    }

    static String allowedHost(String address) {
        if (address == null) return null;
        try {
            URI uri = new URI(address);
            if (!"https".equalsIgnoreCase(uri.getScheme()) || uri.getRawUserInfo() != null
                    || (uri.getPort() != -1 && uri.getPort() != 443)) return null;
            String host = uri.getHost();
            if ("accounts.spotify.com".equalsIgnoreCase(host)) return "accounts.spotify.com";
            if ("open.spotify.com".equalsIgnoreCase(host)) return "open.spotify.com";
            if ("www.spotify.com".equalsIgnoreCase(host)) return "www.spotify.com";
        } catch (URISyntaxException invalid) {
            return null;
        }
        return null;
    }

    static String spotifySession(String header) {
        if (header == null) return null;
        for (String item : header.split(";")) {
            String pair = item.trim();
            if (pair.startsWith("sp_dc=") && pair.length() > 6 && pair.length() <= 4096
                    && pair.chars().allMatch(c -> c > 32 && c < 127 && c != '"' && c != '\\' && c != ',')) {
                return pair;
            }
        }
        return null;
    }
}
