package dev.reminote.life_os;

import android.os.Bundle;
import androidx.activity.EdgeToEdge;
import com.getcapacitor.BridgeActivity;
import dev.reminote.life_os.update.AppUpdater;
import dev.reminote.life_os.widget.WidgetBridge;

public class MainActivity extends BridgeActivity {

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        registerPlugin(WidgetBridge.class);
        registerPlugin(AppUpdater.class);
        super.onCreate(savedInstanceState);
        EdgeToEdge.enable(this);
    }
}
