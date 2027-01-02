package dev.reminote.trial;

import android.Manifest;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.util.Base64;
import android.view.View;
import android.view.Window;
import android.webkit.JavascriptInterface;
import android.webkit.PermissionRequest;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.Map;
import org.json.JSONObject;

/**
 * The app in Rust as the system's web view draws it. Its files come with the package but stand at the site's own
 * address: the server answers under /api there as it does in a browser, and what is stored stays with that address.
 */
public class MainActivity extends Activity {
    private static final int PICK = 1, SAVE = 2, FILM = 3, NOTIFY = 4;
    private static final Map<String, String> TYPES = Map.of("html", "text/html", "js", "text/javascript", "wasm", "application/wasm",
        "png", "image/png", "css", "text/css", "json", "application/json");

    private WebView web;
    private Uri site;
    private ValueCallback<Uri[]> picking;
    private PermissionRequest filming;
    private byte[] saving;
    private String[] telling;
    private SignIn signing;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        try (BufferedReader r = new BufferedReader(new InputStreamReader(getAssets().open("site.txt")))) {
            site = Uri.parse(r.readLine().trim());
        } catch (IOException e) {
            throw new IllegalStateException(e);
        }
        web = new WebView(this);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setAllowFileAccess(false);
        web.setWebViewClient(new Pages());
        web.setWebChromeClient(new Asks());
        web.addJavascriptInterface(new Shell(), "ReminoteShell");
        setContentView(web);
        boolean night = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        // Dark signs on the light bars
        if (!night) web.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        web.setOnApplyWindowInsetsListener((v, insets) -> {
            v.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(), insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            return insets.consumeSystemWindowInsets();
        });
        if (state == null) web.loadUrl(site + "/");
        else web.restoreState(state);
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        web.saveState(state);
    }

    /** Closes what lies on top, as Escape does with a keyboard; the app goes to the background when nothing does. */
    @Override
    public void onBackPressed() {
        String close = "(() => { const all = document.querySelectorAll('.sheet-back'), top = all[all.length - 1];"
            + " if (!top) return false; (top.querySelector('.ask .btn') ?? top.querySelector('header .icon-btn'))?.click(); return true; })()";
        web.evaluateJavascript(close, closed -> {
            if (!"true".equals(closed)) moveTaskToBack(true);
        });
    }

    private boolean ours(Uri u) {
        return site.getScheme().equals(u.getScheme()) && site.getAuthority().equals(u.getAuthority());
    }

    private class Pages extends WebViewClient {
        @Override
        public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
            String path = r.getUrl().getPath();
            if (!ours(r.getUrl()) || path == null || path.startsWith("/api/") || !"GET".equals(r.getMethod())) return null;
            String name = path.equals("/") ? "index.html" : path.substring(1);
            try {
                InputStream file = getAssets().open("site/" + name);
                String type = TYPES.get(name.substring(name.lastIndexOf('.') + 1));
                return new WebResourceResponse(type == null ? "application/octet-stream" : type, null, file);
            } catch (IOException e) {
                // The models are not in the package: they come from the site.
                return null;
            }
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
            if (ours(r.getUrl())) return false;
            String scheme = r.getUrl().getScheme();
            if ("https".equals(scheme) || "http".equals(scheme) || "mailto".equals(scheme)) open(r.getUrl());
            return true;
        }
    }

    /** False when nothing on this phone opens it. */
    private boolean open(Uri u) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, u));
            return true;
        } catch (ActivityNotFoundException e) {
            return false;
        }
    }

    private void signedIn(String token) {
        signing = null;
        web.evaluateJavascript("window.reminoteSignedIn?.(" + (token == null ? "null" : JSONObject.quote(token)) + ")", null);
    }

    /** Back from the browser without an answer: the user thought better of it. */
    @Override
    protected void onResume() {
        super.onResume();
        SignIn then = signing;
        if (then != null) web.postDelayed(then::close, 1500);
    }

    @Override
    protected void onDestroy() {
        if (signing != null) signing.close();
        super.onDestroy();
    }

    private class Asks extends WebChromeClient {
        @Override
        public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> answer, FileChooserParams p) {
            if (picking != null) picking.onReceiveValue(null);
            picking = answer;
            Intent i = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, p.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE);
            try {
                startActivityForResult(i, PICK);
                return true;
            } catch (ActivityNotFoundException e) {
                picking = null;
                return false;
            }
        }

        @Override
        public void onPermissionRequest(PermissionRequest r) {
            runOnUiThread(() -> {
                if (!ours(r.getOrigin())) {
                    r.deny();
                    return;
                }
                ArrayList<String> wanted = new ArrayList<>();
                for (String what : r.getResources()) {
                    if (what.equals(PermissionRequest.RESOURCE_VIDEO_CAPTURE)) wanted.add(Manifest.permission.CAMERA);
                    else if (what.equals(PermissionRequest.RESOURCE_AUDIO_CAPTURE)) wanted.add(Manifest.permission.RECORD_AUDIO);
                    else {
                        r.deny();
                        return;
                    }
                }
                wanted.removeIf(p -> checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED);
                if (wanted.isEmpty()) r.grant(r.getResources());
                else {
                    filming = r;
                    requestPermissions(wanted.toArray(new String[0]), FILM);
                }
            });
        }
    }

    /** What a web view does not do by itself; called by src/platform/web.rs. */
    private class Shell {
        @JavascriptInterface
        public void save(String name, String type, String data) {
            byte[] bytes = Base64.decode(data, Base64.DEFAULT);
            runOnUiThread(() -> {
                saving = bytes;
                Intent i = new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType(type).putExtra(Intent.EXTRA_TITLE, name);
                try {
                    startActivityForResult(i, SAVE);
                } catch (ActivityNotFoundException e) {
                    saved(false);
                }
            });
        }

        @JavascriptInterface
        public void tell(String title, String body) {
            runOnUiThread(() -> {
                telling = new String[] {title, body};
                if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED)
                    requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, NOTIFY);
                else show();
            });
        }

        /** What rings from now on, by itself: [{at, title, body}]. */
        @JavascriptInterface
        public void plan(String list) {
            Reminders.plan(MainActivity.this, list);
            runOnUiThread(() -> {
                if (Build.VERSION.SDK_INT < 33 || list.length() < 3 || checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return;
                // Once; the system itself keeps quiet after two refusals.
                if (getPreferences(MODE_PRIVATE).getBoolean("asked", false)) return;
                getPreferences(MODE_PRIVATE).edit().putBoolean("asked", true).apply();
                requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, NOTIFY);
            });
        }

        @JavascriptInterface
        public void signIn(String scopes) {
            runOnUiThread(() -> {
                if (signing != null) signing.close();
                signing = new SignIn(site, scopes, token -> runOnUiThread(() -> signedIn(token)));
                String page = signing.page();
                if (page == null || !open(Uri.parse(page))) signing.close();
            });
        }
    }

    private void show() {
        if (telling != null) Reminders.show(this, telling[0], telling[1]);
        telling = null;
    }

    private void saved(boolean done) {
        saving = null;
        web.evaluateJavascript("window.reminoteSaved?.(" + done + ")", null);
    }

    @Override
    public void onRequestPermissionsResult(int what, String[] names, int[] answers) {
        boolean all = answers.length > 0;
        for (int a : answers) all &= a == PackageManager.PERMISSION_GRANTED;
        if (what == NOTIFY && all) show();
        if (what == FILM && filming != null) {
            if (all) filming.grant(filming.getResources());
            else filming.deny();
            filming = null;
        }
    }

    @Override
    protected void onActivityResult(int what, int result, Intent data) {
        if (what == PICK && picking != null) {
            ArrayList<Uri> chosen = new ArrayList<>();
            if (result == RESULT_OK && data != null) {
                if (data.getClipData() != null) for (int i = 0; i < data.getClipData().getItemCount(); i++) chosen.add(data.getClipData().getItemAt(i).getUri());
                else if (data.getData() != null) chosen.add(data.getData());
            }
            picking.onReceiveValue(chosen.isEmpty() ? null : chosen.toArray(new Uri[0]));
            picking = null;
        }
        if (what == SAVE) {
            boolean done = false;
            if (result == RESULT_OK && data != null && data.getData() != null && saving != null) {
                try (OutputStream out = getContentResolver().openOutputStream(data.getData())) {
                    out.write(saving);
                    done = true;
                } catch (IOException e) {
                    // Said in the app
                }
            }
            saved(done);
        }
    }
}
