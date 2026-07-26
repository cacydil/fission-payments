use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckoutChannel {
    Ios,
    Android,
    Web,
    DesktopTest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WalletKind {
    ApplePay,
    GooglePay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentProviderKind {
    ApplePay,
    GooglePay,
    StripeNative,
    StripeWeb,
    Fake,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    pub amount_minor: i64,
    pub currency: String,
}

impl Money {
    pub fn new(amount_minor: i64, currency: impl Into<String>) -> Self {
        Self {
            amount_minor,
            currency: currency.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentRequest {
    pub merchant_display_name: String,
    pub amount: Money,
    pub provider: PaymentProviderKind,
    pub metadata: BTreeMap<String, String>,
}

impl PaymentRequest {
    pub fn new(
        merchant_display_name: impl Into<String>,
        amount: Money,
        provider: PaymentProviderKind,
    ) -> Self {
        Self {
            merchant_display_name: merchant_display_name.into(),
            amount,
            provider,
            metadata: BTreeMap::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentSession {
    #[serde(default)]
    pub intent_kind: PaymentSessionKind,
    pub client_secret: Option<String>,
    pub publishable_key: Option<String>,
    pub request: PaymentRequest,
}

impl std::fmt::Debug for PaymentSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PaymentSession")
            .field("intent_kind", &self.intent_kind)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .field("publishable_key", &self.publishable_key)
            .field("request", &self.request)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentSessionKind {
    #[default]
    Payment,
    Setup,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentAvailability {
    Available,
    Unavailable { reason: String },
}

impl PaymentAvailability {
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaymentOutcome {
    Completed { provider_reference: String },
    Cancelled,
    Failed { code: String, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_debug_redacts_client_secret() {
        let session = PaymentSession {
            intent_kind: PaymentSessionKind::Payment,
            client_secret: Some("pi_fixture_secret_do_not_log".to_owned()),
            publishable_key: Some(["pk", "test", "fixture"].join("_")),
            request: PaymentRequest::new(
                "Example",
                Money::new(100, "USD"),
                PaymentProviderKind::Fake,
            ),
        };
        let debug = format!("{session:?}");
        assert!(!debug.contains("do_not_log"));
        assert!(debug.contains("<redacted>"));
    }
}
