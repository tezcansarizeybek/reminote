package dev.reminote.life_os.widget;

import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.Context;
import android.widget.RemoteViews;
import dev.reminote.life_os.R;
import org.json.JSONObject;

/** Four buttons that open the app straight at a new note, task, shopping item or AI entry. */
public class QuickAddWidget extends AppWidgetProvider {
    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] ids) {
        JSONObject data = WidgetData.load(context);
        for (int id : ids) {
            RemoteViews views = new RemoteViews(context.getPackageName(), R.layout.widget_quick);
            views.setTextViewText(R.id.quick_note_label, WidgetData.label(context, data, "note", R.string.widget_note));
            views.setTextViewText(R.id.quick_todo_label, WidgetData.label(context, data, "todo", R.string.widget_todo));
            views.setTextViewText(R.id.quick_item_label, WidgetData.label(context, data, "item", R.string.widget_item));
            views.setTextViewText(R.id.quick_ai_label, WidgetData.label(context, data, "ai", R.string.widget_ai));
            views.setOnClickPendingIntent(R.id.quick_note, Widgets.link(context, "reminote://create/note", id * 10 + 5));
            views.setOnClickPendingIntent(R.id.quick_todo, Widgets.link(context, "reminote://create/todo", id * 10 + 6));
            views.setOnClickPendingIntent(R.id.quick_item, Widgets.link(context, "reminote://create/item", id * 10 + 7));
            views.setOnClickPendingIntent(R.id.quick_ai, Widgets.link(context, "reminote://create/ai", id * 10 + 8));
            manager.updateAppWidget(id, views);
        }
    }
}
