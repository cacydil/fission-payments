package rs.fission.payments.stripe;

import android.app.Activity;
import android.content.Intent;

public final class FissionStripePayments {
    public static final String CAPABILITY_NAME = "fission.payments.present_payment";
    public static final String EXTRA_REQUEST_ID = "rs.fission.payments.REQUEST_ID";
    public static final String EXTRA_PAYLOAD = "rs.fission.payments.PAYLOAD";

    private FissionStripePayments() {}

    public static void present(Activity activity, long requestId, byte[] payload) {
        Intent intent = new Intent(activity, StripePaymentSheetActivity.class);
        intent.putExtra(EXTRA_REQUEST_ID, requestId);
        intent.putExtra(EXTRA_PAYLOAD, payload);
        activity.startActivity(intent);
    }
}
