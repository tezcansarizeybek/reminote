package dev.reminote.life_os.widget;

import android.content.Context;
import dev.reminote.life_os.R;
import org.json.JSONObject;

/** Overdue, today, tomorrow and the next two weeks: tasks with a due time and my cards. */
public class TodayWidget extends ListWidget {
    @Override String kind() { return ListService.AGENDA; }
    @Override String title(Context context, JSONObject data) { return WidgetData.label(context, data, "agenda", R.string.widget_today_title); }
    @Override String openHref() { return "#/agenda"; }
    @Override String createUri() { return "reminote://create/todo"; }
}
