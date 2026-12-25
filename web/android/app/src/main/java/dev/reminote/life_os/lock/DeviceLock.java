package dev.reminote.life_os.lock;

import android.os.Build;
import androidx.annotation.NonNull;
import androidx.biometric.BiometricManager;
import androidx.biometric.BiometricManager.Authenticators;
import androidx.biometric.BiometricPrompt;
import androidx.core.content.ContextCompat;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;

/** The phone's fingerprint or face check for the app lock (src/lock.ts), next to its PIN. */
@CapacitorPlugin(name = "DeviceLock")
public class DeviceLock extends Plugin {

    private static final int KINDS = Authenticators.BIOMETRIC_STRONG | Authenticators.BIOMETRIC_WEAK;

    private BiometricPrompt open;

    @PluginMethod
    public void available(PluginCall call) {
        boolean ok = BiometricManager.from(getContext()).canAuthenticate(KINDS) == BiometricManager.BIOMETRIC_SUCCESS;
        call.resolve(new JSObject().put("ok", ok));
    }

    /** Resolves with ok: false when it is turned away or cancelled; the PIN is still there. */
    @PluginMethod
    public void check(PluginCall call) {
        String title = call.getString("title", "Reminote"), cancel = call.getString("cancel", "PIN");
        getActivity().runOnUiThread(() -> {
            if (open != null) open.cancelAuthentication();
            BiometricPrompt prompt = new BiometricPrompt(
                getActivity(),
                ContextCompat.getMainExecutor(getContext()),
                new BiometricPrompt.AuthenticationCallback() {
                    @Override
                    public void onAuthenticationSucceeded(@NonNull BiometricPrompt.AuthenticationResult result) {
                        call.resolve(new JSObject().put("ok", true));
                    }

                    @Override
                    public void onAuthenticationError(int code, @NonNull CharSequence message) {
                        call.resolve(new JSObject().put("ok", false));
                    }
                }
            );
            open = prompt;
            prompt.authenticate(
                new BiometricPrompt.PromptInfo.Builder().setTitle(title).setNegativeButtonText(cancel).setAllowedAuthenticators(KINDS).setConfirmationRequired(false).build()
            );
        });
    }

    /** With a lock, the list of recent apps does not show what was on screen (Android 13 and later). */
    @PluginMethod
    public void hideInRecents(PluginCall call) {
        boolean hide = Boolean.TRUE.equals(call.getBoolean("hide", false));
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) getActivity().runOnUiThread(() -> getActivity().setRecentsScreenshotEnabled(!hide));
        call.resolve();
    }
}
