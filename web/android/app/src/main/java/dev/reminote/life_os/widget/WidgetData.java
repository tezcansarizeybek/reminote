package dev.reminote.life_os.widget;

import android.content.Context;
import android.content.SharedPreferences;
import org.json.JSONArray;
import org.json.JSONObject;

/** The summary the app last wrote, kept in the app's private storage. */
public final class WidgetData {
    private static final String PREFS = "reminote_widgets";
    private static final String KEY = "data";

    private WidgetData() {}

    static void save(Context context, String data) {
        SharedPreferences.Editor edit = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit();
        if (data == null) edit.remove(KEY);
        else edit.putString(KEY, data);
        edit.apply();
    }

    static JSONObject load(Context context) {
        String raw = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(KEY, null);
        if (raw == null) return new JSONObject();
        try {
            return new JSONObject(raw);
        } catch (Exception e) {
            return new JSONObject();
        }
    }

    static JSONArray list(JSONObject data, String name) {
        JSONArray list = data.optJSONArray(name);
        return list == null ? new JSONArray() : list;
    }

    /** A label the app sent in the user's language, else the phone's own string. */
    static String label(Context context, JSONObject data, String key, int fallback) {
        JSONObject labels = data.optJSONObject("labels");
        String text = labels == null ? "" : labels.optString(key, "");
        return text.isEmpty() ? context.getString(fallback) : text;
    }
}
