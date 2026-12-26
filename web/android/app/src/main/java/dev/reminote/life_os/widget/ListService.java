package dev.reminote.life_os.widget;

import android.content.Context;
import android.content.Intent;
import android.graphics.Color;
import android.net.Uri;
import android.view.View;
import android.widget.RemoteViews;
import android.widget.RemoteViewsService;
import dev.reminote.life_os.R;
import java.time.Instant;
import java.time.LocalDate;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.time.format.FormatStyle;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/** Rows for the list widgets. The agenda is grouped here, by the phone's clock, so it stays right as days pass. */
public class ListService extends RemoteViewsService {
    static final String KIND = "kind";
    static final String AGENDA = "agenda";
    static final String SHOPPING = "shopping";
    static final String PINNED = "pinned";

    static String emptyText(Context context, JSONObject data, String kind) {
        switch (kind) {
            case SHOPPING: return WidgetData.label(context, data, "emptyShopping", R.string.widget_empty_shopping);
            case PINNED: return WidgetData.label(context, data, "emptyPinned", R.string.widget_empty_pinned);
            default: return WidgetData.label(context, data, "emptyAgenda", R.string.widget_empty_agenda);
        }
    }

    @Override
    public RemoteViewsFactory onGetViewFactory(Intent intent) {
        String kind = intent.getStringExtra(KIND);
        return new Factory(getApplicationContext(), kind == null ? AGENDA : kind);
    }

    /** One line of a list: a group heading, or an entry with an optional subtitle and colour. */
    static final class Row {
        final boolean heading;
        final String title;
        final String subtitle;
        final int color;
        final boolean late;
        final String href;

        Row(boolean heading, String title, String subtitle, int color, boolean late, String href) {
            this.heading = heading;
            this.title = title;
            this.subtitle = subtitle;
            this.color = color;
            this.late = late;
            this.href = href;
        }
    }

    private static final class Factory implements RemoteViewsFactory {
        private final Context context;
        private final String kind;
        private final List<Row> rows = new ArrayList<>();

        Factory(Context context, String kind) {
            this.context = context;
            this.kind = kind;
        }

        @Override public void onCreate() {}
        @Override public void onDestroy() { rows.clear(); }
        @Override public int getCount() { return rows.size(); }
        @Override public RemoteViews getLoadingView() { return null; }
        @Override public int getViewTypeCount() { return 2; }
        @Override public long getItemId(int position) { return position; }
        @Override public boolean hasStableIds() { return false; }

        @Override
        public void onDataSetChanged() {
            rows.clear();
            rows.addAll(rows(context, kind));
        }

        @Override
        public RemoteViews getViewAt(int position) {
            if (position < 0 || position >= rows.size()) return null;
            return view(context, kind, rows.get(position));
        }
    }

    /** The rows of a list widget, from what the app last wrote. */
    static List<Row> rows(Context context, String kind) {
        List<Row> rows = new ArrayList<>();
        JSONObject data = WidgetData.load(context);
        if (AGENDA.equals(kind)) agenda(context, data, rows);
        else if (SHOPPING.equals(kind)) shopping(data, rows);
        else pinned(data, rows);
        return rows;
    }

        private static void agenda(Context context, JSONObject data, List<Row> rows) {
            ZoneId zone = ZoneId.systemDefault();
            ZonedDateTime now = ZonedDateTime.now(zone);
            LocalDate today = now.toLocalDate();
            DateTimeFormatter time = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(Locale.getDefault());
            DateTimeFormatter day = DateTimeFormatter.ofPattern("EEE d MMM", Locale.getDefault());
            String group = null;
            JSONArray list = WidgetData.list(data, "agenda");
            for (int i = 0; i < list.length(); i++) {
                JSONObject item = list.optJSONObject(i);
                if (item == null) continue;
                ZonedDateTime due;
                try {
                    due = Instant.parse(item.optString("due")).atZone(zone);
                } catch (Exception e) {
                    continue;
                }
                boolean late = due.isBefore(now);
                LocalDate date = due.toLocalDate();
                String heading = late ? WidgetData.label(context, data, "late", R.string.widget_late)
                    : date.equals(today) ? WidgetData.label(context, data, "today", R.string.widget_today)
                    : date.equals(today.plusDays(1)) ? WidgetData.label(context, data, "tomorrow", R.string.widget_tomorrow)
                    : day.format(date);
                if (!heading.equals(group)) {
                    group = heading;
                    rows.add(new Row(true, heading, "", 0, late, null));
                }
                String when = late && !date.equals(today) ? day.format(date) + " " + time.format(due) : time.format(due);
                String where = item.optString("where");
                rows.add(new Row(false, item.optString("title"), where.isEmpty() ? when : when + " · " + where, 0, late, item.optString("href", "#/agenda")));
            }
        }

        private static void shopping(JSONObject data, List<Row> rows) {
            JSONArray list = WidgetData.list(data, "shopping");
            for (int i = 0; i < list.length(); i++) {
                JSONObject item = list.optJSONObject(i);
                if (item != null) rows.add(new Row(false, item.optString("name"), item.optString("qty"), 0, false, "#/shopping"));
            }
        }

        private static void pinned(JSONObject data, List<Row> rows) {
            JSONArray list = WidgetData.list(data, "pinned");
            for (int i = 0; i < list.length(); i++) {
                JSONObject item = list.optJSONObject(i);
                if (item == null) continue;
                int color = 0;
                try {
                    String c = item.optString("color");
                    if (!c.isEmpty()) color = Color.parseColor(c);
                } catch (IllegalArgumentException ignored) {
                }
                rows.add(new Row(false, item.optString("title"), "", color, false, item.optString("href", "#/")));
            }
        }

    static RemoteViews view(Context context, String kind, Row row) {
            if (row.heading) {
                RemoteViews views = new RemoteViews(context.getPackageName(), R.layout.widget_heading);
                views.setTextViewText(R.id.heading_text, row.title);
                views.setTextColor(R.id.heading_text, context.getColor(row.late ? R.color.widget_late : R.color.widget_accent));
                return views;
            }
            RemoteViews views = new RemoteViews(context.getPackageName(), R.layout.widget_row);
            views.setTextViewText(R.id.row_title, row.title);
            views.setViewVisibility(R.id.row_subtitle, row.subtitle.isEmpty() ? View.GONE : View.VISIBLE);
            views.setTextViewText(R.id.row_subtitle, row.subtitle);
            views.setTextColor(R.id.row_subtitle, context.getColor(row.late ? R.color.widget_late : R.color.widget_muted));
            views.setViewVisibility(R.id.row_color, row.color == 0 ? View.GONE : View.VISIBLE);
            if (row.color != 0) views.setInt(R.id.row_color, "setColorFilter", row.color);
            views.setViewVisibility(R.id.row_dot, SHOPPING.equals(kind) ? View.VISIBLE : View.GONE);
            Intent fill = new Intent();
            fill.setData(Uri.parse(Widgets.open(row.href)));
            views.setOnClickFillInIntent(R.id.row_root, fill);
            return views;
    }
}
