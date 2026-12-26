package dev.reminote.life_os.update;

import android.app.DownloadManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;

import androidx.core.content.ContextCompat;
import androidx.core.content.FileProvider;

import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;

import java.io.File;

/** Downloads a new version of the app from our own site and hands it to Android's installer. */
@CapacitorPlugin(name = "AppUpdater")
public class AppUpdater extends Plugin {
    /** Updates come only from our own site (VITE_SITE_URL, built in by app/build.gradle). */
    private static final String HOST = dev.reminote.life_os.BuildConfig.SITE_URL + "/";
    private long downloadId = -1;
    private BroadcastReceiver receiver;

    @PluginMethod
    public void canInstall(PluginCall call) {
        JSObject res = new JSObject();
        res.put("allowed", Build.VERSION.SDK_INT < Build.VERSION_CODES.O || getContext().getPackageManager().canRequestPackageInstalls());
        call.resolve(res);
    }

    /** Opens the system page where "install unknown apps" is allowed for Reminote. */
    @PluginMethod
    public void allowInstalls(PluginCall call) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Intent intent = new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getContext().getPackageName()));
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            getContext().startActivity(intent);
        }
        call.resolve();
    }

    @PluginMethod
    public void download(PluginCall call) {
        String url = call.getString("url", "");
        String version = call.getString("version", "new");
        // Only our own site: nothing else may be installed through this.
        if (url == null || !url.startsWith(HOST) || !url.endsWith(".apk")) {
            call.reject("Bad address");
            return;
        }
        Context ctx = getContext();
        File dir = new File(ctx.getExternalFilesDir(null), "updates");
        File[] old = dir.listFiles();
        if (old != null) for (File f : old) f.delete();
        dir.mkdirs();
        File target = new File(dir, "reminote-" + version.replaceAll("[^0-9A-Za-z.]", "") + ".apk");
        DownloadManager dm = (DownloadManager) ctx.getSystemService(Context.DOWNLOAD_SERVICE);
        DownloadManager.Request req = new DownloadManager.Request(Uri.parse(url))
            .setTitle("Reminote " + version)
            .setMimeType("application/vnd.android.package-archive")
            .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE)
            .setDestinationUri(Uri.fromFile(target));
        downloadId = dm.enqueue(req);
        if (receiver != null) { try { ctx.unregisterReceiver(receiver); } catch (Exception ignored) {} }
        receiver = new BroadcastReceiver() {
            @Override
            public void onReceive(Context c, Intent intent) {
                if (intent.getLongExtra(DownloadManager.EXTRA_DOWNLOAD_ID, -2) != downloadId) return;
                try { ctx.unregisterReceiver(this); } catch (Exception ignored) {}
                receiver = null;
                boolean ok = false;
                try (Cursor cur = dm.query(new DownloadManager.Query().setFilterById(downloadId))) {
                    if (cur != null && cur.moveToFirst()) ok = cur.getInt(cur.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS)) == DownloadManager.STATUS_SUCCESSFUL;
                }
                JSObject ev = new JSObject();
                ev.put("ok", ok);
                notifyListeners("downloaded", ev);
                if (ok) install(target);
            }
        };
        ContextCompat.registerReceiver(ctx, receiver, new IntentFilter(DownloadManager.ACTION_DOWNLOAD_COMPLETE), ContextCompat.RECEIVER_EXPORTED);
        call.resolve();
    }

    private void install(File apk) {
        Context ctx = getContext();
        Uri uri = FileProvider.getUriForFile(ctx, ctx.getPackageName() + ".fileprovider", apk);
        Intent intent = new Intent(Intent.ACTION_VIEW);
        intent.setDataAndType(uri, "application/vnd.android.package-archive");
        intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
        ctx.startActivity(intent);
    }
}
