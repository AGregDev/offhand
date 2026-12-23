package dev.agreg.offhand;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.WindowInsets;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.util.Collections;

/**
 * The PC's page as an app. The page's files are in the APK, so it opens at once and can say that
 * the PC does not answer; only the page's own /api/ requests go to the PC.
 */
public final class MainActivity extends Activity {
    private SharedPreferences saved;
    private FrameLayout root;
    private WebView web;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        saved = getSharedPreferences("pairing", MODE_PRIVATE);
        root = new FrameLayout(this);
        root.setBackgroundColor(getColor(R.color.paper));
        root.setOnApplyWindowInsetsListener(MainActivity::keepClearOfBars);
        setContentView(root);

        Pairing pairing = current();
        if (pairing == null) showUnpaired();
        else showRemote(pairing);
        // A recreated activity still holds the link it was first opened with.
        if (state == null) pairFrom(getIntent());
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        pairFrom(intent);
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (web != null) web.onResume();
    }

    @Override
    protected void onPause() {
        if (web != null) web.onPause();
        super.onPause();
    }

    private Pairing current() {
        return Pairing.read(saved.getString("link", null));
    }

    private void pairFrom(Intent intent) {
        if (!Intent.ACTION_VIEW.equals(intent.getAction())) return;
        // Opening the app again from the recent list repeats the old link.
        if ((intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return;
        pair(Pairing.read(intent.getDataString()));
    }

    /** Any web page can open a pairing link, so a new PC is always confirmed. */
    private void pair(Pairing pairing) {
        if (pairing == null) {
            new AlertDialog.Builder(this)
                    .setMessage("That is not an Offhand address. Copy the whole address from the pairing page on your PC.")
                    .setPositiveButton("OK", null)
                    .show();
            return;
        }
        Pairing now = current();
        if (now != null && now.link().equals(pairing.link())) return;
        new AlertDialog.Builder(this)
                .setTitle("Pair with this PC?")
                .setMessage(pairing.origin.substring("http://".length()))
                .setNegativeButton("Cancel", null)
                .setPositiveButton("Pair", (dialog, which) -> {
                    saved.edit().putString("link", pairing.link()).apply();
                    showRemote(pairing);
                })
                .show();
    }

    private void showUnpaired() {
        int gap = dp(20);
        LinearLayout column = new LinearLayout(this);
        column.setOrientation(LinearLayout.VERTICAL);
        column.setPadding(gap, dp(24), gap, gap);

        TextView title = new TextView(this);
        title.setText("Pair with your PC");
        title.setTextSize(24);
        title.setTextColor(getColor(R.color.ink));
        column.addView(title);

        TextView how = new TextView(this);
        how.setText("Open Offhand on your PC and scan the code with this phone’s camera. "
                + "On the page that opens, tap “Use the Android app”.");
        how.setTextSize(16);
        how.setPadding(0, dp(8), 0, dp(24));
        column.addView(how);

        Button paste = new Button(this);
        paste.setText("Paste the address instead");
        paste.setAllCaps(false);
        paste.setTextSize(16);
        paste.setBackgroundResource(R.drawable.button);
        paste.setStateListAnimator(null);
        paste.setGravity(Gravity.CENTER);
        paste.setOnClickListener(v -> pair(Pairing.read(clipboard())));
        column.addView(paste, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, dp(56)));

        root.removeAllViews();
        root.addView(column);
    }

    private String clipboard() {
        ClipData clip = getSystemService(ClipboardManager.class).getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) return null;
        return String.valueOf(clip.getItemAt(0).coerceToText(this));
    }

    private void showRemote(Pairing pairing) {
        root.removeAllViews();
        if (web != null) web.destroy();
        web = new WebView(this);
        web.setBackgroundColor(getColor(R.color.paper));
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        // Tells the page that it is already in the app.
        settings.setUserAgentString(settings.getUserAgentString() + " OffhandApp");
        web.setWebViewClient(new Client(pairing.origin));
        root.addView(web);
        web.loadUrl(pairing.link());
    }

    private int dp(int size) {
        return Math.round(size * getResources().getDisplayMetrics().density);
    }

    @SuppressWarnings("deprecation") // The only way before Android 11.
    private static WindowInsets keepClearOfBars(View view, WindowInsets insets) {
        if (Build.VERSION.SDK_INT >= 30) {
            android.graphics.Insets bars =
                    insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            view.setPadding(bars.left, bars.top, bars.right, bars.bottom);
            return WindowInsets.CONSUMED;
        }
        view.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
        return insets.consumeSystemWindowInsets();
    }

    /** Serves the page from the APK and lets nothing but the PC's /api/ through. */
    private final class Client extends WebViewClient {
        private final String origin;

        Client(String origin) {
            this.origin = origin;
        }

        @Override
        public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
            // Not the whole address: the first request still carries the key after the #.
            Uri url = request.getUrl();
            String path = origin.equals(url.getScheme() + "://" + url.getAuthority()) ? String.valueOf(url.getPath()) : "";
            if (path.startsWith("/api/")) return null;
            switch (path) {
                case "/": return file("index.html", "text/html");
                case "/app.css": return file("app.css", "text/css");
                case "/app.js": return file("app.js", "text/javascript");
                default: return new WebResourceResponse("text/plain", "utf-8", 404, "Not Found", Collections.emptyMap(),
                        new ByteArrayInputStream(new byte[0]));
            }
        }

        private WebResourceResponse file(String name, String type) {
            try {
                return new WebResourceResponse(type, "utf-8", getAssets().open(name));
            } catch (IOException e) {
                throw new IllegalStateException("The APK has no " + name, e);
            }
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            return true;
        }
    }
}
