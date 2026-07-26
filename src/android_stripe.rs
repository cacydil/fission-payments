use crate::{PaymentHostErrorPayload, PaymentOutcome, PaymentSession, PresentPaymentRequest};
use fission::shell::AndroidApp;
use jni::objects::{JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jlong, jobject, JNI_TRUE};
use jni::{errors::Result as JniResult, JNIEnv, JavaVM};
use std::collections::HashMap;
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

type PaymentResult = Result<PaymentOutcome, PaymentHostErrorPayload>;

static PENDING_PAYMENTS: OnceLock<Mutex<HashMap<u64, mpsc::Sender<PaymentResult>>>> =
    OnceLock::new();

pub fn present_payment_sheet(
    app: &AndroidApp,
    request_id: u64,
    session: PaymentSession,
) -> PaymentResult {
    let payload = serde_json::to_vec(&PresentPaymentRequest::new(session)).map_err(|error| {
        PaymentHostErrorPayload {
            code: "serialization_failed".to_string(),
            message: error.to_string(),
        }
    })?;
    let (tx, rx) = mpsc::channel();
    pending_payments()
        .lock()
        .map_err(|_| PaymentHostErrorPayload {
            code: "payment_registry_poisoned".to_string(),
            message: "Android payment registry lock was poisoned".to_string(),
        })?
        .insert(request_id, tx);

    if let Err(error) = launch_payment_sheet(app, request_id, &payload) {
        remove_pending(request_id);
        return Err(PaymentHostErrorPayload {
            code: "android_payment_launch_failed".to_string(),
            message: error,
        });
    }

    rx.recv_timeout(Duration::from_secs(600)).map_err(|_| {
        remove_pending(request_id);
        PaymentHostErrorPayload {
            code: "android_payment_timeout".to_string(),
            message: "Timed out waiting for Android Stripe PaymentSheet".to_string(),
        }
    })?
}

fn launch_payment_sheet(app: &AndroidApp, request_id: u64, payload: &[u8]) -> Result<(), String> {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }
        .map_err(|error| format!("failed to access Android JavaVM: {error}"))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|error| format!("failed to attach Android JNI thread: {error}"))?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jobject) };
    launch_payment_sheet_with_env(&mut env, &activity, request_id, payload)
        .map_err(|error| format!("Android JNI call failed: {error}"))
}

fn launch_payment_sheet_with_env(
    env: &mut JNIEnv<'_>,
    activity: &JObject<'_>,
    request_id: u64,
    payload: &[u8],
) -> JniResult<()> {
    let helper = app_class(
        env,
        activity,
        "rs.fission.payments.stripe.FissionStripePayments",
    )?;
    let payload = env.byte_array_from_slice(payload)?;
    let payload = JObject::from(payload);
    env.call_static_method(
        helper,
        "present",
        "(Landroid/app/Activity;J[B)V",
        &[
            JValue::Object(activity),
            JValue::Long(request_id as jlong),
            JValue::Object(&payload),
        ],
    )?;
    Ok(())
}

fn app_class<'local>(
    env: &mut JNIEnv<'local>,
    activity: &JObject<'_>,
    name: &str,
) -> JniResult<JClass<'local>> {
    let class_loader = env
        .call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
        .l()?;
    let name = env.new_string(name)?;
    let name = JObject::from(name);
    let class = env
        .call_method(
            &class_loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&name)],
        )?
        .l()?;
    Ok(JClass::from(class))
}

fn pending_payments() -> &'static Mutex<HashMap<u64, mpsc::Sender<PaymentResult>>> {
    PENDING_PAYMENTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn remove_pending(request_id: u64) {
    if let Ok(mut pending) = pending_payments().lock() {
        pending.remove(&request_id);
    }
}

fn complete_pending(request_id: u64, result: PaymentResult) {
    let sender = pending_payments()
        .lock()
        .ok()
        .and_then(|mut pending| pending.remove(&request_id));
    if let Some(sender) = sender {
        let _ = sender.send(result);
    }
}

fn jstring_to_string(env: &mut JNIEnv<'_>, value: JString<'_>) -> String {
    env.get_string(&value)
        .map(Into::into)
        .unwrap_or_else(|error| format!("failed to read Java string: {error}"))
}

#[no_mangle]
pub extern "system" fn Java_rs_fission_payments_stripe_StripePaymentSheetActivity_nativeComplete(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    request_id: jlong,
    ok: jboolean,
    payload: JString<'_>,
) {
    let payload = jstring_to_string(&mut env, payload);
    let result = if ok == JNI_TRUE {
        serde_json::from_str::<PaymentOutcome>(&payload).map_err(|error| PaymentHostErrorPayload {
            code: "android_payment_result_decode_failed".to_string(),
            message: error.to_string(),
        })
    } else {
        Err(
            serde_json::from_str::<PaymentHostErrorPayload>(&payload).unwrap_or_else(|error| {
                PaymentHostErrorPayload {
                    code: "android_payment_error_decode_failed".to_string(),
                    message: error.to_string(),
                }
            }),
        )
    };
    complete_pending(request_id as u64, result);
}
