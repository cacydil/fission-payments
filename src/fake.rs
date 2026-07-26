use crate::{
    PaymentAvailability, PaymentHost, PaymentHostError, PaymentOutcome, PaymentProviderKind,
    PaymentSession,
};
use async_trait::async_trait;

#[derive(Clone, Debug)]
pub struct FakePaymentHost {
    outcome: PaymentOutcome,
}

impl FakePaymentHost {
    pub fn succeeds(reference: impl Into<String>) -> Self {
        Self {
            outcome: PaymentOutcome::Completed {
                provider_reference: reference.into(),
            },
        }
    }

    pub fn cancels() -> Self {
        Self {
            outcome: PaymentOutcome::Cancelled,
        }
    }

    pub fn fails(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            outcome: PaymentOutcome::Failed {
                code: code.into(),
                message: message.into(),
            },
        }
    }
}

#[async_trait]
impl PaymentHost for FakePaymentHost {
    async fn availability(&self, _provider: PaymentProviderKind) -> PaymentAvailability {
        PaymentAvailability::Available
    }

    async fn present_payment(
        &self,
        _session: PaymentSession,
    ) -> Result<PaymentOutcome, PaymentHostError> {
        Ok(self.outcome.clone())
    }
}
