use fission::prelude::*;

#[derive(Clone)]
pub struct PaymentStatusText {
    pub text: String,
}

impl From<PaymentStatusText> for Widget {
    fn from(component: PaymentStatusText) -> Self {
        Text::new(component.text).into()
    }
}
