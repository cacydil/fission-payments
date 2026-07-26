use crate::{PaymentHostError, PaymentOutcome, PaymentSession};
use fission::core::{CapabilityType, OperationCapability};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentPaymentRequest {
    pub session: PaymentSession,
}

impl PresentPaymentRequest {
    pub fn new(session: PaymentSession) -> Self {
        Self { session }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentHostErrorPayload {
    pub code: String,
    pub message: String,
}

impl From<PaymentHostError> for PaymentHostErrorPayload {
    fn from(error: PaymentHostError) -> Self {
        match error {
            PaymentHostError::Unavailable { provider, reason } => Self {
                code: format!("{provider:?}_unavailable").to_lowercase(),
                message: reason,
            },
            PaymentHostError::Provider(message) => Self {
                code: "provider_error".to_string(),
                message,
            },
        }
    }
}

pub struct PresentPaymentCapability;

impl OperationCapability for PresentPaymentCapability {
    type Request = PresentPaymentRequest;
    type Ok = PaymentOutcome;
    type Err = PaymentHostErrorPayload;
}

pub const PRESENT_PAYMENT: CapabilityType<PresentPaymentCapability> =
    CapabilityType::new("fission.payments.present_payment");
