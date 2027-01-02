package dev.reminote.trial;

import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.Build;
import android.os.SystemClock;
import java.util.HashMap;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Rings what the app said would be due (src/reminders.rs), also when it is closed or the phone was off in between. One
 * alarm at a time: each sets the next one.
 */
public class Reminders extends BroadcastReceiver {
    /** Missed while the phone was off, they still ring if they are this recent. */
    private static final long CATCH_UP = 12 * 3_600_000L;
    private static final HashMap<Integer, Long> shown = new HashMap<>();

    private static SharedPreferences kept(Context c) {
        return c.getSharedPreferences("reminders", Context.MODE_PRIVATE);
    }

    static synchronized void plan(Context c, String list) {
        // What is due by now and did not ring yet is not lost to a new list, which begins after now.
        ring(c);
        kept(c).edit().putString("list", list).commit();
        arm(c);
    }

    private static JSONArray list(Context c) {
        try {
            return new JSONArray(kept(c).getString("list", "[]"));
        } catch (JSONException e) {
            return new JSONArray();
        }
    }

    /** Shows what is due and leaves the rest. */
    private static void ring(Context c) {
        long now = System.currentTimeMillis();
        JSONArray all = list(c), rest = new JSONArray();
        for (int i = 0; i < all.length(); i++) {
            JSONObject r = all.optJSONObject(i);
            if (r == null) continue;
            long at = r.optLong("at");
            if (at > now) rest.put(r);
            else if (at > now - CATCH_UP) show(c, r.optString("title"), r.optString("body"));
        }
        if (rest.length() < all.length()) kept(c).edit().putString("list", rest.toString()).commit();
    }

    private static void arm(Context c) {
        AlarmManager alarms = c.getSystemService(AlarmManager.class);
        PendingIntent wake = PendingIntent.getBroadcast(c, 0, new Intent(c, Reminders.class), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        long next = Long.MAX_VALUE;
        JSONArray all = list(c);
        for (int i = 0; i < all.length(); i++) next = Math.min(next, all.optJSONObject(i).optLong("at"));
        if (next == Long.MAX_VALUE) alarms.cancel(wake);
        else if (Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms()) alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next, wake);
        else alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, next, wake);
    }

    /** Once, though both the open app and the alarm say it. */
    static synchronized void show(Context c, String title, String body) {
        int id = title.hashCode() * 31 + body.hashCode();
        long now = SystemClock.elapsedRealtime();
        Long before = shown.put(id, now);
        if (before != null && now - before < 60_000) return;
        NotificationManager all = c.getSystemService(NotificationManager.class);
        all.createNotificationChannel(new NotificationChannel("all", "Reminote", NotificationManager.IMPORTANCE_HIGH));
        PendingIntent open = PendingIntent.getActivity(c, 0, new Intent(c, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        all.notify(id, new Notification.Builder(c, "all").setSmallIcon(android.R.drawable.ic_popup_reminder).setContentTitle(title).setContentText(body)
            .setCategory(Notification.CATEGORY_REMINDER).setAutoCancel(true).setContentIntent(open).build());
    }

    @Override
    public void onReceive(Context c, Intent why) {
        synchronized (Reminders.class) {
            ring(c);
            arm(c);
        }
    }
}
