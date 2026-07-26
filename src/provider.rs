use crate::{PaymentAvailability, PaymentOutcome, PaymentProviderKind, PaymentSession};
use async_trait::async_trait;
use thiserror::Error;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum PaymentHostError {
    #[error("payment provider {provider:?} is unavailable: {reason}")]
    Unavailable {
        provider: PaymentProviderKind,
        reason: String,
    },
    #[error("payment provider failed: {0}")]
    Provider(String),
}

#[async_trait]
pub trait PaymentHost: Send + Sync {
    async fn availability(&self, provider: PaymentProviderKind) -> PaymentAvailability;

    async fn present_payment(
        &self,
        session: PaymentSession,
    ) -> Result<PaymentOutcome, PaymentHostError>;
}
