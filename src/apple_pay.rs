#[cfg(target_os = "ios")]
pub mod ios {
    use crate::{PaymentAvailability, PaymentProviderKind};

    pub fn provider_kind() -> PaymentProviderKind {
        PaymentProviderKind::ApplePay
    }

    pub fn availability_placeholder() -> PaymentAvailability {
        PaymentAvailability::Unavailable {
            reason: "native PassKit bridge is not implemented yet".to_string(),
        }
    }
}

#[cfg(not(target_os = "ios"))]
pub mod ios {
    use crate::PaymentAvailability;

    pub fn availability_placeholder() -> PaymentAvailability {
        PaymentAvailability::Unavailable {
            reason: "Apple Pay is available only on iOS".to_string(),
        }
    }
}
