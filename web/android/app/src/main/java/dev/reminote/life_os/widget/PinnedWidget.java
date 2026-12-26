package dev.reminote.life_os.widget;

import android.content.Context;
import dev.reminote.life_os.R;
import org.json.JSONObject;

/** Pinned notes, each with its colour. */
public class PinnedWidget extends ListWidget {
    @Override String kind() { return ListService.PINNED; }
    @Override String title(Context context, JSONObject data) { return WidgetData.label(context, data, "pinned", R.string.widget_pinned_title); }
    @Override String openHref() { return "#/notes"; }
    @Override String createUri() { return "reminote://create/note"; }
}
