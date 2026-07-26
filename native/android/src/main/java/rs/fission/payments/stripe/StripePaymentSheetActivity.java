package rs.fission.payments.stripe;

import android.os.Bundle;
import androidx.activity.ComponentActivity;
import com.stripe.android.PaymentConfiguration;
import com.stripe.android.paymentsheet.PaymentSheet;
import com.stripe.android.paymentsheet.PaymentSheetResult;
import java.util.Locale;
import org.json.JSONObject;

public final class StripePaymentSheetActivity extends ComponentActivity {
    private PaymentSheet paymentSheet;
    private long requestId;
    private String stripeIntentId = "stripe_intent";

    private static native void nativeComplete(long requestId, boolean ok, String payload);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        paymentSheet = new PaymentSheet(this, this::onPaymentSheetResult);
        requestId = getIntent().getLongExtra(FissionStripePayments.EXTRA_REQUEST_ID, 0L);
        byte[] payload = getIntent().getByteArrayExtra(FissionStripePayments.EXTRA_PAYLOAD);
        if (payload == null || payload.length == 0) {
            completeError("invalid_payload", "PaymentSheet request payload was empty.");
            finish();
            return;
        }
        present(payload);
    }

    private void present(byte[] payload) {
        try {
            JSONObject request = new JSONObject(new String(payload, java.nio.charset.StandardCharsets.UTF_8));
            JSONObject session = request.getJSONObject("session");
            String clientSecret = session.getString("client_secret");
            String publishableKey = session.getString("publishable_key");
            String intentKind = session.optString("intent_kind", "payment");
            JSONObject paymentRequest = session.getJSONObject("request");
            JSONObject amount = paymentRequest.getJSONObject("amount");
            JSONObject metadata = paymentRequest.optJSONObject("metadata");
            String merchantName = paymentRequest.optString("merchant_display_name", "Merchant");
            String countryCode = metadata == null ? "" : metadata.optString("country_code", "");
            String currencyCode = amount.getString("currency").toUpperCase(Locale.ROOT);
            if (countryCode.trim().isEmpty()) {
                throw new IllegalArgumentException(
                    "Payment metadata must include country_code when Google Pay is enabled."
                );
            }
            String googlePayEnvironment = metadata == null ? "test" : metadata.optString("google_pay_environment", "test");
            stripeIntentId = stripeIntentIdFromClientSecret(clientSecret);

            PaymentConfiguration.init(getApplicationContext(), publishableKey);
            PaymentSheet.GooglePayConfiguration googlePay = new PaymentSheet.GooglePayConfiguration(
                googlePayEnvironment(googlePayEnvironment),
                countryCode,
                currencyCode
            );
            PaymentSheet.Configuration configuration = new PaymentSheet.Configuration.Builder(merchantName)
                .googlePay(googlePay)
                .build();
            if ("setup".equalsIgnoreCase(intentKind.trim())) {
                paymentSheet.presentWithSetupIntent(clientSecret, configuration);
            } else {
                paymentSheet.presentWithPaymentIntent(clientSecret, configuration);
            }
        } catch (Exception error) {
            completeError("invalid_payload", error.getMessage() == null ? "PaymentSheet request payload was invalid." : error.getMessage());
            finish();
        }
    }

    private void onPaymentSheetResult(PaymentSheetResult result) {
        if (result instanceof PaymentSheetResult.Completed) {
            completeOk("{\"Completed\":{\"provider_reference\":\"" + jsonEscape(stripeIntentId) + "\"}}");
        } else if (result instanceof PaymentSheetResult.Canceled) {
            completeOk("\"Cancelled\"");
        } else if (result instanceof PaymentSheetResult.Failed) {
            Throwable error = ((PaymentSheetResult.Failed) result).getError();
            String message = error.getMessage() == null ? "Stripe PaymentSheet failed." : error.getMessage();
            completeOk("{\"Failed\":{\"code\":\"stripe_payment_sheet_failed\",\"message\":\"" + jsonEscape(message) + "\"}}");
        } else {
            completeError("unknown_payment_result", "Stripe PaymentSheet returned an unknown result.");
        }
        finish();
    }

    private void completeOk(String payload) {
        if (requestId != 0L) {
            nativeComplete(requestId, true, payload);
        }
    }

    private void completeError(String code, String message) {
        if (requestId != 0L) {
            nativeComplete(requestId, false, "{\"code\":\"" + jsonEscape(code) + "\",\"message\":\"" + jsonEscape(message) + "\"}");
        }
    }

    private static String stripeIntentIdFromClientSecret(String clientSecret) {
        int index = clientSecret.indexOf("_secret_");
        if (index > 0) {
            return clientSecret.substring(0, index);
        }
        return "stripe_intent";
    }

    private static PaymentSheet.GooglePayConfiguration.Environment googlePayEnvironment(String value) {
        if ("production".equalsIgnoreCase(value)) {
            return PaymentSheet.GooglePayConfiguration.Environment.Production;
        }
        return PaymentSheet.GooglePayConfiguration.Environment.Test;
    }

    private static String jsonEscape(String value) {
        return value
            .replace("\\", "\\\\")
            .replace("\"", "\\\"")
            .replace("\n", "\\n")
            .replace("\r", "\\r")
            .replace("\t", "\\t");
    }
}
