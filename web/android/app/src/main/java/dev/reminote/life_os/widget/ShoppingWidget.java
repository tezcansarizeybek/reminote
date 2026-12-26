package dev.reminote.life_os.widget;

import android.content.Context;
import dev.reminote.life_os.R;
import org.json.JSONObject;

/** What is still to buy. */
public class ShoppingWidget extends ListWidget {
    @Override String kind() { return ListService.SHOPPING; }
    @Override String title(Context context, JSONObject data) { return WidgetData.label(context, data, "shopping", R.string.widget_shopping_title); }
    @Override String openHref() { return "#/shopping"; }
    @Override String createUri() { return "reminote://create/item"; }
}
