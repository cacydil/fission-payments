pub mod provider;
pub mod types;

#[cfg(all(
    target_os = "android",
    feature = "fission-ui",
    feature = "stripe-native"
))]
pub mod android_stripe;
#[cfg(feature = "apple-pay-ios")]
pub mod apple_pay;
#[cfg(feature = "fission-ui")]
pub mod capability;
#[cfg(feature = "fake")]
pub mod fake;
#[cfg(feature = "google-pay-android")]
pub mod google_pay;
#[cfg(feature = "stripe-native")]
pub mod stripe_native;
#[cfg(feature = "stripe-web")]
pub mod stripe_web;
#[cfg(feature = "fission-ui")]
pub mod widgets;

#[cfg(feature = "fission-ui")]
pub use capability::{
    PaymentHostErrorPayload, PresentPaymentCapability, PresentPaymentRequest, PRESENT_PAYMENT,
};
pub use provider::{PaymentHost, PaymentHostError};
pub use types::{
    CheckoutChannel, Money, PaymentAvailability, PaymentOutcome, PaymentProviderKind,
    PaymentRequest, PaymentSession, PaymentSessionKind, WalletKind,
};
#[cfg(feature = "fission-ui")]
pub use widgets::PaymentStatusText;
