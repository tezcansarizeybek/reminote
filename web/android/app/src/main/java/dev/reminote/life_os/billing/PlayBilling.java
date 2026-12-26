package dev.reminote.life_os.billing;

import androidx.annotation.NonNull;
import com.android.billingclient.api.BillingClient;
import com.android.billingclient.api.BillingClient.BillingResponseCode;
import com.android.billingclient.api.BillingClient.ProductType;
import com.android.billingclient.api.BillingClientStateListener;
import com.android.billingclient.api.BillingFlowParams;
import com.android.billingclient.api.BillingResult;
import com.android.billingclient.api.PendingPurchasesParams;
import com.android.billingclient.api.ProductDetails;
import com.android.billingclient.api.Purchase;
import com.android.billingclient.api.QueryProductDetailsParams;
import com.android.billingclient.api.QueryPurchasesParams;
import com.getcapacitor.JSArray;
import com.getcapacitor.JSObject;
import com.getcapacitor.Plugin;
import com.getcapacitor.PluginCall;
import com.getcapacitor.PluginMethod;
import com.getcapacitor.annotation.CapacitorPlugin;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.Consumer;

/**
 * Google Play's purchase sheet for the one-time ad removal (src/play.ts). It only carries tokens to the page:
 * the server asks Google what they are worth and acknowledges them.
 */
@CapacitorPlugin(name = "PlayBilling")
public class PlayBilling extends Plugin {

    private BillingClient client;
    /** The purchase whose sheet is open. */
    private PluginCall buying;

    @Override
    public void load() {
        client = BillingClient.newBuilder(getContext())
            .setListener((result, purchases) -> getBridge().executeOnMainThread(() -> updated(result, purchases)))
            .enablePendingPurchases(PendingPurchasesParams.newBuilder().enableOneTimeProducts().build())
            .enableAutoServiceReconnection()
            .build();
    }

    @Override
    protected void handleOnDestroy() {
        client.endConnection();
    }

    /** The price as Google Play words it for this phone's Google account. */
    @PluginMethod
    public void price(PluginCall call) {
        details(call, (product) -> call.resolve(new JSObject().put("price", product.getOneTimePurchaseOfferDetails().getFormattedPrice())));
    }

    /** Opens the sheet. `reference` stands for the Reminote account; Google keeps it with the purchase. */
    @PluginMethod
    public void buy(PluginCall call) {
        String reference = call.getString("reference", "");
        if (reference.isEmpty()) {
            call.reject("No reference");
            return;
        }
        details(call, (product) -> getBridge().executeOnMainThread(() -> {
            if (buying != null) {
                call.reject("Already open");
                return;
            }
            BillingFlowParams.ProductDetailsParams item = BillingFlowParams.ProductDetailsParams.newBuilder()
                .setProductDetails(product)
                .setOfferToken(product.getOneTimePurchaseOfferDetails().getOfferToken())
                .build();
            buying = call;
            BillingResult shown = client.launchBillingFlow(
                getActivity(),
                BillingFlowParams.newBuilder().setProductDetailsParamsList(List.of(item)).setObfuscatedAccountId(reference).build()
            );
            // A sheet that opened answers through the listener.
            if (shown.getResponseCode() != BillingResponseCode.OK) updated(shown, null);
        }));
    }

    /** What this phone's Google account owns: for what was paid while the app was closed or offline. */
    @PluginMethod
    public void owned(PluginCall call) {
        connected(call, () -> owned(call, "owned"));
    }

    private void owned(PluginCall call, String state) {
        client.queryPurchasesAsync(QueryPurchasesParams.newBuilder().setProductType(ProductType.INAPP).build(), (result, purchases) -> {
            if (result.getResponseCode() == BillingResponseCode.OK) call.resolve(answer(state, purchases));
            else fail(call, result);
        });
    }

    private void updated(BillingResult result, List<Purchase> purchases) {
        PluginCall call = buying;
        buying = null;
        int code = result.getResponseCode();
        if (call == null) {
            // Paid elsewhere, or a pending payment went through.
            if (code == BillingResponseCode.OK) notifyListeners("changed", new JSObject());
        } else if (code == BillingResponseCode.OK) call.resolve(answer("bought", purchases));
        else if (code == BillingResponseCode.USER_CANCELED) call.resolve(answer("cancelled", null));
        else if (code == BillingResponseCode.ITEM_ALREADY_OWNED) owned(call, "owned");
        else fail(call, result);
    }

    private static JSObject answer(String state, List<Purchase> purchases) {
        JSArray list = new JSArray();
        if (purchases != null) for (Purchase p : purchases) {
            list.put(
                new JSObject()
                    .put("token", p.getPurchaseToken())
                    .put("paid", p.getPurchaseState() == Purchase.PurchaseState.PURCHASED)
                    .put("acknowledged", p.isAcknowledged())
            );
        }
        return new JSObject().put("state", state).put("purchases", list);
    }

    private void details(PluginCall call, Consumer<ProductDetails> then) {
        QueryProductDetailsParams.Product product = QueryProductDetailsParams.Product.newBuilder()
            .setProductId(call.getString("product", ""))
            .setProductType(ProductType.INAPP)
            .build();
        connected(call, () ->
            client.queryProductDetailsAsync(QueryProductDetailsParams.newBuilder().setProductList(List.of(product)).build(), (result, found) -> {
                List<ProductDetails> list = found.getProductDetailsList();
                if (result.getResponseCode() != BillingResponseCode.OK) fail(call, result);
                else if (list.isEmpty() || list.get(0).getOneTimePurchaseOfferDetails() == null) call.reject("No such product", "NO_PRODUCT");
                else then.accept(list.get(0));
            })
        );
    }

    private void connected(PluginCall call, Runnable then) {
        if (client.isReady()) {
            then.run();
            return;
        }
        client.startConnection(new BillingClientStateListener() {
            private final AtomicBoolean answered = new AtomicBoolean();

            @Override
            public void onBillingSetupFinished(@NonNull BillingResult result) {
                if (answered.getAndSet(true)) return;
                if (result.getResponseCode() == BillingResponseCode.OK) then.run();
                else fail(call, result);
            }

            /** Lost before it was there: the page must not wait for ever. */
            @Override
            public void onBillingServiceDisconnected() {
                if (!answered.getAndSet(true)) call.reject("Google Play: Disconnected", String.valueOf(BillingResponseCode.SERVICE_DISCONNECTED));
            }
        });
    }

    private static void fail(PluginCall call, BillingResult result) {
        call.reject("Google Play: " + result.getDebugMessage(), String.valueOf(result.getResponseCode()));
    }
}
