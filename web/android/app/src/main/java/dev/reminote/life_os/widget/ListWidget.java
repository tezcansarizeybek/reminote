package dev.reminote.life_os.widget;

import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.widget.RemoteViews;
import dev.reminote.life_os.R;
import org.json.JSONObject;

/** A widget with a title bar, an add button and a scrolling list (ListService fills it). */
abstract class ListWidget extends AppWidgetProvider {
    abstract String kind();
    abstract String title(Context context, JSONObject data);
    abstract String openHref();
    abstract String createUri();

    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        JSONObject data = WidgetData.load(context);
        for (int id : ids) {
            RemoteViews views = new RemoteViews(context.getPackageName(), R.layout.widget_list);
            views.setTextViewText(R.id.widget_title, title(context, data));
            views.setOnClickPendingIntent(R.id.widget_title, Widgets.link(context, Widgets.open(openHref()), id * 10 + 1));
            views.setOnClickPendingIntent(R.id.widget_add, Widgets.link(context, createUri(), id * 10 + 2));

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                // Android 12+: the rows go in directly, no list service needed.
                RemoteViews.RemoteCollectionItems.Builder items = new RemoteViews.RemoteCollectionItems.Builder().setViewTypeCount(2);
                long n = 0;
                for (ListService.Row row : ListService.rows(context, kind())) items.addItem(n++, ListService.view(context, kind(), row));
                views.setRemoteAdapter(R.id.widget_list, items.build());
            } else {
                Intent service = new Intent(context, ListService.class);
                service.putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id);
                service.putExtra(ListService.KIND, kind());
                service.setData(Uri.parse(service.toUri(Intent.URI_INTENT_SCHEME)));
                views.setRemoteAdapter(R.id.widget_list, service);
            }
            views.setEmptyView(R.id.widget_list, R.id.widget_empty);
            views.setTextViewText(R.id.widget_empty, ListService.emptyText(context, data, kind()));
            views.setOnClickPendingIntent(R.id.widget_empty, Widgets.link(context, Widgets.open(openHref()), id * 10 + 3));
            views.setPendingIntentTemplate(R.id.widget_list, Widgets.rowTemplate(context, id * 10 + 4));
            manager.updateAppWidget(id, views);
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) manager.notifyAppWidgetViewDataChanged(ids, R.id.widget_list);
    }
}
