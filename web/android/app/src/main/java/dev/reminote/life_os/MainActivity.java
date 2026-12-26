package dev.reminote.life_os;

import android.content.Intent;
import android.os.Bundle;
import androidx.activity.EdgeToEdge;
import com.getcapacitor.BridgeActivity;
import dev.reminote.life_os.billing.PlayBilling;
import dev.reminote.life_os.lock.DeviceLock;
import dev.reminote.life_os.share.ShareReceiver;
import dev.reminote.life_os.update.AppUpdater;
import dev.reminote.life_os.widget.WidgetBridge;

public class MainActivity extends BridgeActivity {

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        registerPlugin(WidgetBridge.class);
        registerPlugin(AppUpdater.class);
        registerPlugin(ShareReceiver.class);
        registerPlugin(DeviceLock.class);
        registerPlugin(PlayBilling.class);
        // Android starts a closed app again with its last intent: what was shared then is not shared again.
        if (savedInstanceState != null && ShareReceiver.isShare(getIntent())) setIntent(new Intent(this, MainActivity.class));
        super.onCreate(savedInstanceState);
        EdgeToEdge.enable(this);
    }
}
