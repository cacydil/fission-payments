use crate::{PaymentAvailability, PaymentProviderKind};

pub fn provider_kind() -> PaymentProviderKind {
    PaymentProviderKind::StripeNative
}

pub fn availability_placeholder() -> PaymentAvailability {
    PaymentAvailability::Unavailable {
        reason: "native Stripe SDK bridge is not implemented yet".to_string(),
    }
}
