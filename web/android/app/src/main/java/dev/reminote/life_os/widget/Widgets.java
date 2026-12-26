package dev.reminote.life_os.widget;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import dev.reminote.life_os.MainActivity;
import dev.reminote.life_os.R;

/** Shared helpers: links into the app and refreshing every widget. */
public final class Widgets {
    private Widgets() {}

    /** Opens the app at a reminote:// link (see runLink in src/main.ts). */
    static PendingIntent link(Context context, String uri, int requestCode) {
        Intent intent = new Intent(Intent.ACTION_VIEW, Uri.parse(uri), context, MainActivity.class);
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(context, requestCode, intent, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    static String open(String href) {
        return "reminote://open?to=" + Uri.encode(href);
    }

    /** List rows fill in their own link into this template. */
    static PendingIntent rowTemplate(Context context, int requestCode) {
        Intent intent = new Intent(Intent.ACTION_VIEW, null, context, MainActivity.class);
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        return PendingIntent.getActivity(context, requestCode, intent, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE);
    }

    static void refreshAll(Context context) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        for (Class<?> provider : new Class<?>[] { TodayWidget.class, ShoppingWidget.class, PinnedWidget.class, QuickAddWidget.class }) {
            int[] ids = manager.getAppWidgetIds(new ComponentName(context, provider));
            if (ids.length == 0) continue;
            Intent update = new Intent(AppWidgetManager.ACTION_APPWIDGET_UPDATE, null, context, provider);
            update.putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids);
            context.sendBroadcast(update);
            if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.S) manager.notifyAppWidgetViewDataChanged(ids, R.id.widget_list);
        }
    }
}
