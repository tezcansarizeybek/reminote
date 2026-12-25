package dev.reminote.life_os.share;

import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import androidx.core.content.IntentCompat;
import com.getcapacitor.JSArray;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * What other apps share with Reminote. Files are copied at once, since the right to read them ends with
 * the share; the web app (src/share.ts) asks for the next one when it is unlocked and says when it is done.
 */
@CapacitorPlugin(name = "ShareReceiver")
public class ShareReceiver extends Plugin {

    private static final int MAX_FILES = 20;
    private static final long MAX_BYTES = 40L * 1024 * 1024;

    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    /** Waiting to be saved, oldest first. */
    private final Map<String, JSObject> waiting = new LinkedHashMap<>();

    public static boolean isShare(Intent intent) {
        String action = intent == null ? null : intent.getAction();
        return Intent.ACTION_SEND.equals(action) || Intent.ACTION_SEND_MULTIPLE.equals(action);
    }

    @Override
    public void load() {
        // Left behind when the app was closed before saving.
        worker.execute(() -> delete(root()));
    }

    @Override
    protected void handleOnNewIntent(Intent intent) {
        super.handleOnNewIntent(intent);
        if (!isShare(intent) || (intent.getFlags() & Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return;
        worker.execute(() -> receive(intent));
    }

    @Override
    protected void handleOnDestroy() {
        worker.shutdown();
    }

    private void receive(Intent intent) {
        String id = UUID.randomUUID().toString();
        CharSequence text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT);
        String subject = intent.getStringExtra(Intent.EXTRA_SUBJECT);
        List<Uri> uris = new ArrayList<>();
        if (Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction())) {
            List<Uri> many = IntentCompat.getParcelableArrayListExtra(intent, Intent.EXTRA_STREAM, Uri.class);
            if (many != null) uris.addAll(many);
        } else {
            Uri one = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri.class);
            if (one != null) uris.add(one);
        }
        JSArray files = new JSArray();
        int skipped = 0;
        for (Uri uri : uris) {
            JSObject file = files.length() < MAX_FILES ? copy(uri, intent.getType(), new File(root(), id), files.length()) : null;
            if (file != null) files.put(file);
            else skipped++;
        }
        if ((text == null || text.length() == 0) && files.length() == 0 && skipped == 0) return;
        JSObject share = new JSObject();
        share.put("id", id);
        share.put("text", text == null ? "" : text.toString());
        share.put("subject", subject == null ? "" : subject);
        share.put("files", files);
        share.put("skipped", skipped);
        synchronized (waiting) {
            waiting.put(id, share);
        }
        notifyListeners("shared", new JSObject(), true);
    }

    /** A private copy of a shared file, or null when it cannot be read, is too large or is one of our own. */
    private JSObject copy(Uri uri, String type, File folder, int index) {
        String authority = uri == null ? null : uri.getAuthority();
        // Only what the other app hands over: a path or our own provider could point at this app's private files.
        if (authority == null || !ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())) return null;
        if (authority.substring(authority.lastIndexOf('@') + 1).startsWith(getContext().getPackageName())) return null;
        ContentResolver resolver = getContext().getContentResolver();
        File target = new File(folder, String.valueOf(index));
        try {
            String mime = resolver.getType(uri);
            if (mime == null) mime = type == null ? "" : type;
            if (!mime.startsWith("image/") && !mime.startsWith("audio/") && !mime.startsWith("text/")) return null;
            if (!folder.isDirectory() && !folder.mkdirs()) return null;
            try (InputStream in = resolver.openInputStream(uri); OutputStream out = new FileOutputStream(target)) {
                if (in == null) return null;
                byte[] buffer = new byte[64 * 1024];
                long total = 0;
                for (int n; (n = in.read(buffer)) > 0; ) {
                    total += n;
                    if (total > MAX_BYTES) throw new IOException("too large");
                    out.write(buffer, 0, n);
                }
            }
            JSObject file = new JSObject();
            file.put("path", target.getAbsolutePath());
            file.put("name", nameOf(resolver, uri));
            file.put("mime", mime);
            return file;
        } catch (IOException | RuntimeException e) {
            // The other app can answer with anything, including an exception.
            delete(target);
            return null;
        }
    }

    private static String nameOf(ContentResolver resolver, Uri uri) {
        try (Cursor c = resolver.query(uri, new String[] { OpenableColumns.DISPLAY_NAME }, null, null, null)) {
            if (c != null && c.moveToFirst() && c.getString(0) != null) return c.getString(0);
        } catch (RuntimeException e) {
            // A name is only nice to have.
        }
        return "";
    }

    private File root() {
        return new File(getContext().getCacheDir(), "shared");
    }

    private static void delete(File file) {
        File[] inside = file.listFiles();
        if (inside != null) for (File f : inside) delete(f);
        file.delete();
    }

    /** The oldest share still waiting, or nothing. */
    @PluginMethod
    public void next(PluginCall call) {
        synchronized (waiting) {
            call.resolve(waiting.isEmpty() ? new JSObject() : waiting.values().iterator().next());
        }
    }

    /** Saved or dismissed: its copies go. */
    @PluginMethod
    public void done(PluginCall call) {
        String id = call.getString("id");
        JSObject share;
        synchronized (waiting) {
            share = waiting.remove(id);
        }
        if (share != null) worker.execute(() -> delete(new File(root(), id)));
        call.resolve();
    }
}
