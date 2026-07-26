use crate::{PaymentAvailability, PaymentProviderKind};

pub fn provider_kind() -> PaymentProviderKind {
    PaymentProviderKind::StripeWeb
}

pub fn availability_placeholder() -> PaymentAvailability {
    #[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
    {
        return PaymentAvailability::Available;
    }

    #[cfg(any(target_arch = "wasm32", target_os = "android", target_os = "ios"))]
    {
        PaymentAvailability::Unavailable {
            reason: "Stripe.js desktop bridge is not available on this target".to_string(),
        }
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
mod desktop {
    use crate::{
        PaymentHostError, PaymentOutcome, PaymentProviderKind, PaymentSession, PaymentSessionKind,
    };
    use std::collections::{BTreeMap, HashMap};
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};

    const PAYMENT_TIMEOUT: Duration = Duration::from_secs(15 * 60);

    static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);
    static OUTCOMES: OnceLock<Mutex<HashMap<u64, PaymentOutcome>>> = OnceLock::new();

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct StripeWebPaymentSession {
        pub request_id: u64,
        pub url: String,
    }

    #[derive(Clone, Debug)]
    struct StripeWebPageData {
        request_id: u64,
        state_token: String,
        intent_kind: PaymentSessionKind,
        merchant_display_name: String,
        amount_label: String,
        publishable_key: String,
        client_secret: String,
    }

    pub fn start_desktop_payment_session(
        session: PaymentSession,
    ) -> Result<StripeWebPaymentSession, PaymentHostError> {
        let publishable_key =
            required_session_value(session.publishable_key.as_deref(), "publishable key")?;
        let client_secret =
            required_session_value(session.client_secret.as_deref(), "client secret")?;
        let request_id = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|error| PaymentHostError::Provider(error.to_string()))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| PaymentHostError::Provider(error.to_string()))?;
        let port = listener
            .local_addr()
            .map_err(|error| PaymentHostError::Provider(error.to_string()))?
            .port();
        let url = format!("http://127.0.0.1:{port}/payment");
        let amount_label = if matches!(session.intent_kind, PaymentSessionKind::Setup) {
            "No charge now".to_string()
        } else {
            format_money(
                session.request.amount.amount_minor,
                &session.request.amount.currency,
            )
        };
        let page = StripeWebPageData {
            request_id,
            state_token: secure_state_token()?,
            intent_kind: session.intent_kind,
            merchant_display_name: session.request.merchant_display_name,
            amount_label,
            publishable_key,
            client_secret,
        };

        thread::Builder::new()
            .name(format!("stripe-web-payment-{request_id}"))
            .spawn(move || run_payment_server(listener, page))
            .map_err(|error| PaymentHostError::Provider(error.to_string()))?;

        Ok(StripeWebPaymentSession { request_id, url })
    }

    pub fn take_desktop_payment_outcome(request_id: u64) -> Option<PaymentOutcome> {
        outcomes()
            .lock()
            .ok()
            .and_then(|mut outcomes| outcomes.remove(&request_id))
    }

    pub fn cancel_desktop_payment_session(request_id: u64) {
        store_outcome(request_id, PaymentOutcome::Cancelled);
    }

    fn required_session_value(
        value: Option<&str>,
        label: &str,
    ) -> Result<String, PaymentHostError> {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(ToString::to_string)
            .ok_or_else(|| PaymentHostError::Unavailable {
                provider: PaymentProviderKind::StripeWeb,
                reason: format!("Stripe {label} is required"),
            })
    }

    fn run_payment_server(listener: TcpListener, page: StripeWebPageData) {
        let deadline = Instant::now() + PAYMENT_TIMEOUT;
        loop {
            if has_outcome(page.request_id) {
                return;
            }
            if Instant::now() >= deadline {
                store_outcome(
                    page.request_id,
                    PaymentOutcome::Failed {
                        code: "stripe_web_timeout".to_string(),
                        message: "Payment was not completed before the desktop session expired"
                            .to_string(),
                    },
                );
                return;
            }

            match listener.accept() {
                Ok((stream, _addr)) => match handle_client(stream, &page) {
                    Ok(done) if done => return,
                    Ok(_) => {}
                    Err(error) => {
                        store_outcome(
                            page.request_id,
                            PaymentOutcome::Failed {
                                code: "stripe_web_server_error".to_string(),
                                message: error.to_string(),
                            },
                        );
                        return;
                    }
                },
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => {
                    store_outcome(
                        page.request_id,
                        PaymentOutcome::Failed {
                            code: "stripe_web_server_error".to_string(),
                            message: error.to_string(),
                        },
                    );
                    return;
                }
            }
        }
    }

    fn handle_client(mut stream: TcpStream, page: &StripeWebPageData) -> std::io::Result<bool> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut buffer = [0_u8; 8192];
        let bytes_read = stream.read(&mut buffer)?;
        if bytes_read == 0 {
            return Ok(false);
        }

        let request = String::from_utf8_lossy(&buffer[..bytes_read]);
        let request_line = request.lines().next().unwrap_or_default();
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or_default();
        let target = parts.next().unwrap_or_default();
        if method != "GET" {
            stream.write_all(
                http_response(
                    "405 Method Not Allowed",
                    "text/plain; charset=utf-8",
                    "Only GET is supported.",
                )
                .as_bytes(),
            )?;
            return Ok(false);
        }

        let (path, query) = split_target(target);
        match path {
            "/" | "/payment" => {
                stream.write_all(
                    http_response("200 OK", "text/html; charset=utf-8", &payment_html(page))
                        .as_bytes(),
                )?;
                Ok(false)
            }
            "/complete" => {
                let params = parse_query(query.unwrap_or_default());
                if !valid_state(&params, page) {
                    stream.write_all(
                        http_response(
                            "403 Forbidden",
                            "text/plain; charset=utf-8",
                            "Invalid payment session state.",
                        )
                        .as_bytes(),
                    )?;
                    return Ok(false);
                }
                let outcome = outcome_from_params(&params);
                store_outcome(page.request_id, outcome.clone());
                stream.write_all(
                    http_response(
                        "200 OK",
                        "text/html; charset=utf-8",
                        &completion_html(&outcome, &page.merchant_display_name),
                    )
                    .as_bytes(),
                )?;
                Ok(true)
            }
            "/return" => {
                let params = parse_query(query.unwrap_or_default());
                if !valid_state(&params, page) {
                    stream.write_all(
                        http_response(
                            "403 Forbidden",
                            "text/plain; charset=utf-8",
                            "Invalid payment session state.",
                        )
                        .as_bytes(),
                    )?;
                    return Ok(false);
                }
                let outcome = outcome_from_params(&params);
                store_outcome(page.request_id, outcome.clone());
                stream.write_all(
                    http_response(
                        "200 OK",
                        "text/html; charset=utf-8",
                        &completion_html(&outcome, &page.merchant_display_name),
                    )
                    .as_bytes(),
                )?;
                Ok(true)
            }
            "/cancel" => {
                let params = parse_query(query.unwrap_or_default());
                if !valid_state(&params, page) {
                    stream.write_all(
                        http_response(
                            "403 Forbidden",
                            "text/plain; charset=utf-8",
                            "Invalid payment session state.",
                        )
                        .as_bytes(),
                    )?;
                    return Ok(false);
                }
                store_outcome(page.request_id, PaymentOutcome::Cancelled);
                stream.write_all(
                    http_response(
                        "200 OK",
                        "text/html; charset=utf-8",
                        &completion_html(&PaymentOutcome::Cancelled, &page.merchant_display_name),
                    )
                    .as_bytes(),
                )?;
                Ok(true)
            }
            _ => {
                stream.write_all(
                    http_response("404 Not Found", "text/plain; charset=utf-8", "Not found.")
                        .as_bytes(),
                )?;
                Ok(false)
            }
        }
    }

    fn payment_html(page: &StripeWebPageData) -> String {
        let publishable_key = js_string(&page.publishable_key);
        let client_secret = js_string(&page.client_secret);
        let state_token = js_string(&page.state_token);
        let intent_kind = match page.intent_kind {
            PaymentSessionKind::Payment => "payment",
            PaymentSessionKind::Setup => "setup",
        };
        let merchant = html_escape(&page.merchant_display_name);
        let amount = html_escape(&page.amount_label);
        let title = if matches!(page.intent_kind, PaymentSessionKind::Setup) {
            "Save payment method"
        } else {
            "Stripe secure payment"
        };
        let amount_caption = if matches!(page.intent_kind, PaymentSessionKind::Setup) {
            "Auction readiness"
        } else {
            "Total due"
        };
        let submit_label = if matches!(page.intent_kind, PaymentSessionKind::Setup) {
            "Save method".to_string()
        } else {
            format!("Pay {amount}")
        };
        let success_message = if matches!(page.intent_kind, PaymentSessionKind::Setup) {
            "Payment method saved. You can return to the app."
        } else {
            "Payment completed. You can return to the app."
        };
        let fine_print = if matches!(page.intent_kind, PaymentSessionKind::Setup) {
            "Card and wallet details stay with Stripe. The app receives only a reusable payment reference."
        } else {
            "Stripe securely handles card and wallet details."
        };
        format!(
            r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{merchant} payment setup</title>
<script src="https://js.stripe.com/v3/"></script>
<style>
:root {{ color-scheme: light; font-family: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif; background: #f8fafc; color: #0f172a; }}
* {{ box-sizing: border-box; }}
body {{ margin: 0; min-height: 100vh; display: flex; align-items: flex-start; justify-content: center; background: #f8fafc; }}
.shell {{ width: min(100%, 560px); padding: 24px; }}
.panel {{ background: #ffffff; border: 1px solid #dbe4f0; border-radius: 18px; box-shadow: 0 18px 45px rgba(15, 23, 42, 0.08); padding: 22px; }}
.eyebrow {{ margin: 0 0 6px; color: #0b63f6; font-size: 12px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.06em; }}
h1 {{ margin: 0 0 8px; font-size: 22px; line-height: 1.2; font-weight: 750; }}
.amount {{ margin: 0 0 20px; color: #475569; font-size: 14px; }}
#payment-element {{ margin: 20px 0; }}
button {{ width: 100%; min-height: 48px; border: 0; border-radius: 12px; background: #0b63f6; color: #ffffff; font-size: 15px; font-weight: 700; cursor: pointer; }}
button:disabled {{ opacity: 0.55; cursor: wait; }}
#message {{ min-height: 20px; margin-top: 14px; color: #b42318; font-size: 14px; line-height: 1.4; }}
.success {{ color: #047857 !important; }}
.fine-print {{ margin: 18px 0 0; color: #64748b; font-size: 12px; line-height: 1.45; }}
</style>
</head>
<body>
<main class="shell">
<section class="panel">
<p class="eyebrow">{title}</p>
<h1>{merchant}</h1>
<p class="amount">{amount_caption}: {amount}</p>
<form id="payment-form">
<div id="payment-element"></div>
<button id="submit" type="submit">{submit_label}</button>
<div id="message" role="status"></div>
</form>
<p class="fine-print">{fine_print}</p>
</section>
</main>
<script>
const intentKind = "{intent_kind}";
const publishableKey = "{publishable_key}";
const clientSecret = "{client_secret}";
const stateToken = "{state_token}";
const message = document.getElementById("message");
const submit = document.getElementById("submit");
function setMessage(text, success) {{
  message.textContent = text || "";
  message.className = success ? "success" : "";
}}
function setLoading(loading) {{
  submit.disabled = loading;
  submit.textContent = loading ? "Processing..." : "{submit_label}";
}}
async function complete(status, reference, text) {{
  const params = new URLSearchParams({{ state: stateToken, status, reference: reference || "", message: text || "" }});
  try {{ await fetch("/complete?" + params.toString(), {{ cache: "no-store" }}); }} catch (_error) {{}}
}}
if (!window.Stripe) {{
  setMessage("Stripe.js could not be loaded. Check the network connection and try again.", false);
  setLoading(false);
}} else {{
  const stripe = Stripe(publishableKey);
  const elements = stripe.elements({{
    clientSecret,
    appearance: {{
      theme: "stripe",
      variables: {{ colorPrimary: "#0b63f6", borderRadius: "12px" }}
    }}
  }});
  const paymentElement = elements.create("payment", {{ layout: "tabs" }});
  paymentElement.mount("#payment-element");
  document.getElementById("payment-form").addEventListener("submit", async (event) => {{
    event.preventDefault();
    setLoading(true);
    setMessage("", false);
    const result = intentKind === "setup" ? await stripe.confirmSetup({{
      elements,
      confirmParams: {{ return_url: window.location.origin + "/return?state=" + encodeURIComponent(stateToken) }},
      redirect: "if_required"
    }}) : await stripe.confirmPayment({{
      elements,
      confirmParams: {{ return_url: window.location.origin + "/return?state=" + encodeURIComponent(stateToken) }},
      redirect: "if_required"
    }});
    if (result.error) {{
      const text = result.error.message || "Stripe confirmation failed.";
      await complete("failed", "", text);
      setMessage(text, false);
      setLoading(false);
      return;
    }}
    const intent = intentKind === "setup" ? result.setupIntent : result.paymentIntent;
    if (!intent) {{
      const text = intentKind === "setup" ? "Stripe did not return a setup intent." : "Stripe did not return a payment intent.";
      await complete("failed", "", text);
      setMessage(text, false);
      setLoading(false);
      return;
    }}
    if (intent.status === "succeeded") {{
      await complete("succeeded", intent.id, "{success_message}");
      setMessage("{success_message}", true);
      setLoading(false);
      return;
    }}
    const text = "Payment status: " + intent.status;
    await complete("failed", intent.id, text);
    setMessage(text, false);
    setLoading(false);
  }});
}}
</script>
</body>
</html>"##,
        )
    }

    fn completion_html(outcome: &PaymentOutcome, merchant_display_name: &str) -> String {
        let merchant = html_escape(merchant_display_name);
        let (title, body, color) = match outcome {
            PaymentOutcome::Completed { .. } => (
                "Payment completed",
                "The app is confirming the result with the payment provider.",
                "#047857",
            ),
            PaymentOutcome::Cancelled => (
                "Payment cancelled",
                "You can return to the app and try again.",
                "#475569",
            ),
            PaymentOutcome::Failed { message, .. } => {
                ("Payment failed", message.as_str(), "#b42318")
            }
        };
        format!(
            r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{}</title>
<style>
body {{ margin: 0; min-height: 100vh; display: grid; place-items: center; background: #f8fafc; font-family: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif; color: #0f172a; }}
.panel {{ width: min(100% - 32px, 520px); padding: 28px; border-radius: 18px; border: 1px solid #dbe4f0; background: #fff; box-shadow: 0 18px 45px rgba(15, 23, 42, 0.08); }}
h1 {{ margin: 0 0 8px; font-size: 22px; color: {}; }}
p {{ margin: 0; color: #475569; line-height: 1.5; }}
</style>
</head>
<body><main class="panel"><h1>{}</h1><p>{}</p><p>Return to {merchant}.</p></main></body>
</html>"#,
            html_escape(title),
            color,
            html_escape(title),
            html_escape(body)
        )
    }

    fn outcome_from_params(params: &BTreeMap<String, String>) -> PaymentOutcome {
        let status = params
            .get("status")
            .or_else(|| params.get("redirect_status"))
            .map(|value| value.as_str())
            .unwrap_or_default();
        let reference = params
            .get("reference")
            .or_else(|| params.get("payment_intent"))
            .or_else(|| params.get("setup_intent"))
            .cloned()
            .unwrap_or_default();
        let message = params
            .get("message")
            .cloned()
            .unwrap_or_else(|| "Stripe payment did not complete".to_string());

        match status {
            "succeeded" | "completed" => PaymentOutcome::Completed {
                provider_reference: if reference.is_empty() {
                    "stripe_web".to_string()
                } else {
                    reference
                },
            },
            "cancelled" | "canceled" => PaymentOutcome::Cancelled,
            _ => PaymentOutcome::Failed {
                code: "stripe_web_failed".to_string(),
                message,
            },
        }
    }

    fn valid_state(params: &BTreeMap<String, String>, page: &StripeWebPageData) -> bool {
        params
            .get("state")
            .is_some_and(|state| state.as_bytes() == page.state_token.as_bytes())
    }

    fn secure_state_token() -> Result<String, PaymentHostError> {
        let mut bytes = [0_u8; 32];
        getrandom::fill(&mut bytes)
            .map_err(|error| PaymentHostError::Provider(error.to_string()))?;
        Ok(bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>())
    }

    fn http_response(status: &str, content_type: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
            body.len()
        )
    }

    fn split_target(target: &str) -> (&str, Option<&str>) {
        if let Some((path, query)) = target.split_once('?') {
            (path, Some(query))
        } else {
            (target, None)
        }
    }

    fn parse_query(query: &str) -> BTreeMap<String, String> {
        let mut params = BTreeMap::new();
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            params.insert(percent_decode(key), percent_decode(value));
        }
        params
    }

    fn percent_decode(value: &str) -> String {
        let mut output = Vec::with_capacity(value.len());
        let mut bytes = value.as_bytes().iter().copied();
        while let Some(byte) = bytes.next() {
            match byte {
                b'+' => output.push(b' '),
                b'%' => {
                    let hi = bytes.next();
                    let lo = bytes.next();
                    if let (Some(hi), Some(lo)) = (hi, lo) {
                        if let Some(decoded) = hex_pair(hi, lo) {
                            output.push(decoded);
                            continue;
                        }
                        output.push(b'%');
                        output.push(hi);
                        output.push(lo);
                    } else {
                        output.push(b'%');
                        if let Some(hi) = hi {
                            output.push(hi);
                        }
                    }
                }
                _ => output.push(byte),
            }
        }
        String::from_utf8_lossy(&output).into_owned()
    }

    fn hex_pair(hi: u8, lo: u8) -> Option<u8> {
        Some(hex_value(hi)? * 16 + hex_value(lo)?)
    }

    fn hex_value(value: u8) -> Option<u8> {
        match value {
            b'0'..=b'9' => Some(value - b'0'),
            b'a'..=b'f' => Some(value - b'a' + 10),
            b'A'..=b'F' => Some(value - b'A' + 10),
            _ => None,
        }
    }

    fn html_escape(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    }

    fn js_string(value: &str) -> String {
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
    }

    fn format_money(amount_minor: i64, currency: &str) -> String {
        let sign = if amount_minor < 0 { "-" } else { "" };
        let amount = amount_minor.abs();
        let whole = amount / 100;
        let cents = amount % 100;
        format!("{sign}{whole}.{cents:02} {}", currency.trim())
    }

    fn outcomes() -> &'static Mutex<HashMap<u64, PaymentOutcome>> {
        OUTCOMES.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn has_outcome(request_id: u64) -> bool {
        outcomes()
            .lock()
            .map(|outcomes| outcomes.contains_key(&request_id))
            .unwrap_or(true)
    }

    fn store_outcome(request_id: u64, outcome: PaymentOutcome) {
        if let Ok(mut outcomes) = outcomes().lock() {
            outcomes.entry(request_id).or_insert(outcome);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_query_values() {
            let params = parse_query("status=succeeded&reference=pi_123&message=ok+then");
            assert_eq!(params.get("status").map(String::as_str), Some("succeeded"));
            assert_eq!(params.get("reference").map(String::as_str), Some("pi_123"));
            assert_eq!(params.get("message").map(String::as_str), Some("ok then"));
        }

        #[test]
        fn maps_successful_outcome() {
            let params = parse_query("redirect_status=succeeded&payment_intent=pi_123");
            assert_eq!(
                outcome_from_params(&params),
                PaymentOutcome::Completed {
                    provider_reference: "pi_123".to_string()
                }
            );
        }

        #[test]
        fn callback_requires_the_exact_session_state() {
            let page = StripeWebPageData {
                request_id: 1,
                state_token: "expected-state".to_owned(),
                intent_kind: PaymentSessionKind::Payment,
                merchant_display_name: "Example".to_owned(),
                amount_label: "1.00 USD".to_owned(),
                publishable_key: ["pk", "test", "fixture"].join("_"),
                client_secret: "pi_fixture_secret_fixture".to_owned(),
            };
            assert!(valid_state(&parse_query("state=expected-state"), &page));
            assert!(!valid_state(&parse_query("state=wrong-state"), &page));
            assert!(!valid_state(&BTreeMap::new(), &page));
        }
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub use desktop::{
    cancel_desktop_payment_session, start_desktop_payment_session, take_desktop_payment_outcome,
    StripeWebPaymentSession,
};
