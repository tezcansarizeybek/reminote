package dev.reminote.life_os.widget;

import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;

/** Receives the summary the web app builds (src/widgets.ts) and refreshes the widgets. */
@CapacitorPlugin(name = "WidgetBridge")
public class WidgetBridge extends Plugin {

    @PluginMethod
    public void update(PluginCall call) {
        String data = call.getString("data");
        if (data == null || data.length() > 512_000) {
            call.reject("invalid data");
            return;
        }
        WidgetData.save(getContext(), data);
        Widgets.refreshAll(getContext());
        call.resolve(new JSObject());
    }

    @PluginMethod
    public void clear(PluginCall call) {
        WidgetData.save(getContext(), null);
        Widgets.refreshAll(getContext());
        call.resolve(new JSObject());
    }
}
