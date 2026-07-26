# fission-payments

Provider-neutral payment primitives and optional native/web presentation adapters
for applications built with Fission.

The crate does not own prices, plans, entitlements, customer records, or provider
credentials. Applications retain those product and server-side responsibilities.

## Features

- `fake` (default): deterministic adapter for application tests
- `stripe-web`: hosted Stripe.js presentation for desktop applications
- `stripe-native`: shared native Stripe capability types
- `apple-pay-ios`: iOS Apple Pay integration surface
- `google-pay-android`: Android Google Pay integration surface
- `fission-ui`: Fission UI integration

Provider secrets must never be embedded in an application binary. Pass only
provider-issued client secrets and publishable keys to client presentation
adapters.

Licensed under the MIT License.
