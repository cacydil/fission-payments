#[cfg(target_os = "android")]
pub mod android {
    use crate::{PaymentAvailability, PaymentProviderKind};

    pub fn provider_kind() -> PaymentProviderKind {
        PaymentProviderKind::GooglePay
    }

    pub fn availability_placeholder() -> PaymentAvailability {
        PaymentAvailability::Unavailable {
            reason: "native Google Pay bridge is not implemented yet".to_string(),
        }
    }
}

#[cfg(not(target_os = "android"))]
pub mod android {
    use crate::PaymentAvailability;

    pub fn availability_placeholder() -> PaymentAvailability {
        PaymentAvailability::Unavailable {
            reason: "Google Pay is available only on Android".to_string(),
        }
    }
}
