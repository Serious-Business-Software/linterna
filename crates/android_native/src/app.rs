//! Android application bootstrap, logcat output, panic hook, internal data directory, and JNI native method
//! registration on the active `GameActivity` subclass.

use std::ffi::{CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use jni::errors::LogErrorAndDefault;
use jni::objects::{Global, JClass, JObject, JString};
use jni::sys::{jfloat, jint, jlong};
use jni::{Env, EnvUnowned, JavaVM, NativeMethod, jni_str};
use winit::platform::android::activity::{AndroidApp, WindowManagerFlags};

const ANDROID_LOG_INFO: c_int = 4;
const ANDROID_LOG_ERROR: c_int = 6;

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

static APP: Mutex<Option<AndroidApp>> = Mutex::new(None);
/// The same app, for its window's flags.
static WINDOW_APP: Mutex<Option<AndroidApp>> = Mutex::new(None);
static INTERNAL_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static JAVA_VM: OnceLock<JavaVM> = OnceLock::new();
/// The hosting Activity, replaced each time `android_main` starts (an Activity can be recreated in one process).
static ACTIVITY: Mutex<Option<Global<JObject<'static>>>> = Mutex::new(None);

fn log_write(prio: c_int, msg: &str) {
    let clean = if msg.as_bytes().contains(&0) {
        msg.replace('\0', " ")
    } else {
        msg.to_string()
    };
    let Ok(text) = CString::new(clean) else {
        return;
    };
    // SAFETY: `tag` and `text` are valid NUL-terminated C strings alive for the duration of `__android_log_write`.
    unsafe {
        __android_log_write(prio, c"Linterna".as_ptr(), text.as_ptr());
    }
}

/// Writes an informational message to Android logcat under tag `Linterna`.
pub fn log_info(msg: &str) {
    log_write(ANDROID_LOG_INFO, msg);
}

/// Writes an error message to Android logcat under tag `Linterna`.
pub fn log_error(msg: &str) {
    log_write(ANDROID_LOG_ERROR, msg);
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        log_error(&format!("PANIC: {info}"));
    }));
}

fn init_jni(app: &AndroidApp) -> Result<(), jni::errors::Error> {
    let vm_ptr = app.vm_as_ptr().cast::<jni::sys::JavaVM>();
    let activity_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || activity_ptr.is_null() {
        return Err(jni::errors::Error::NullPtr("AndroidApp VM or Activity"));
    }
    // SAFETY: `AndroidApp::vm_as_ptr()` returns a non-null, process-lifetime `JavaVM*` provided by Android.
    let vm = unsafe { JavaVM::from_raw(vm_ptr) };
    let _ = JAVA_VM.set(vm.clone());

    vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
        // SAFETY: `AndroidApp::activity_as_ptr()` returns the live `jobject` for the hosting Activity.
        // We immediately promote it to a global reference before storing it across threads/frames.
        let local_activity = unsafe { JObject::from_raw(env, activity_ptr) };
        let activity = env.new_global_ref(&local_activity)?;
        {
            let class = env.get_object_class(&activity)?;
            // SAFETY: Each `NativeMethod` signature matches the `extern "system"` function pointer paired with it.
            let methods = unsafe {
                [
                    NativeMethod::from_raw_parts(
                        jni_str!("nativeSetInsets"),
                        jni_str!("(IIII)V"),
                        native_set_insets as *mut c_void,
                    ),
                    NativeMethod::from_raw_parts(
                        jni_str!("nativeOnAudioEvent"),
                        jni_str!("(I)V"),
                        native_on_audio_event as *mut c_void,
                    ),
                    NativeMethod::from_raw_parts(
                        jni_str!("nativeUpdatePad"),
                        jni_str!("(ILjava/lang/String;IFFFFFF)V"),
                        native_update_pad as *mut c_void,
                    ),
                    NativeMethod::from_raw_parts(
                        jni_str!("nativeRemovePad"),
                        jni_str!("(I)V"),
                        native_remove_pad as *mut c_void,
                    ),
                ]
            };
            // SAFETY: the signature matches the `extern "system"` function pointer paired with it.
            let motion = unsafe {
                [NativeMethod::from_raw_parts(
                    jni_str!("nativeMotion"),
                    jni_str!("(IIFFFJ)V"),
                    native_motion as *mut c_void,
                )]
            };
            // On its own, so an activity generated before motion was added keeps the other methods.
            // SAFETY: `nativeMotion` is an instance native method on `MainActivity` taking `JObject` as `this`.
            if unsafe { env.register_native_methods(&class, &motion) }.is_err() {
                log_info("no motion: generate the Android project again to add the sensors");
                env.exception_clear();
            }
            register_services(env, &class);
            // SAFETY: All 4 methods are instance native methods on `MainActivity` taking `JObject` as `this`.
            if let Err(err) = unsafe { env.register_native_methods(&class, &methods) } {
                log_error(&format!("JNI RegisterNatives skipped: {err}"));
                env.exception_clear();
            } else {
                // MainActivity calls no native method until this, so a callback that fires before registration
                // (insets on the first layout, a key, an audio change) cannot fail with UnsatisfiedLinkError.
                let ready = env.call_method(
                    &activity,
                    jni_str!("onNativeReady"),
                    jni::jni_sig!("()V"),
                    &[],
                );
                if let Err(err) = ready {
                    log_error(&format!("MainActivity.onNativeReady failed: {err}"));
                    env.exception_clear();
                }
            }
        }
        if let Ok(mut guard) = ACTIVITY.lock() {
            *guard = Some(activity);
        }
        Ok(())
    })
}

/// Lets the Kotlin half of a service answer. Most games have none, and their activity has no such method.
fn register_services(env: &mut Env<'_>, class: &JClass<'_>) {
    // SAFETY: the signature matches the `extern "system"` function pointer paired with it.
    let message = unsafe {
        [NativeMethod::from_raw_parts(
            jni_str!("nativeServiceMessage"),
            jni_str!("(Ljava/lang/String;Ljava/lang/String;)V"),
            native_service_message as *mut c_void,
        )]
    };
    // SAFETY: `nativeServiceMessage` is an instance native method on `MainActivity` taking `JObject` as `this`.
    if unsafe { env.register_native_methods(class, &message) }.is_err() {
        env.exception_clear();
    }
}

/// Bootstraps the Android runtime from `android_main`, wires JNI callbacks and logcat panic reporting, and runs
/// the game's entry point.
pub fn start<E: std::fmt::Display>(app: AndroidApp, run: impl FnOnce() -> Result<(), E>) {
    install_panic_hook();
    if let Some(dir) = app.internal_data_path() {
        let _ = INTERNAL_DATA_DIR.set(dir);
    }
    if let Err(err) = init_jni(&app) {
        log_error(&format!("JNI initialization failed: {err}"));
    }
    if let Ok(mut guard) = APP.lock() {
        *guard = Some(app);
    }
    if let Err(err) = run() {
        log_error(&format!("game exited with error: {err}"));
    }
}

/// Removes and returns the `AndroidApp` stored by [`start`] so `winit`'s `EventLoopBuilder` can take ownership.
pub fn take_android_app() -> Option<AndroidApp> {
    let app = APP.lock().ok()?.take()?;
    if let Ok(mut kept) = WINDOW_APP.lock() {
        *kept = Some(app.clone());
    }
    Some(app)
}

/// Keeps the screen on while the app's window shows, without a touch and without a permission.
pub fn keep_awake(on: bool) {
    let Ok(kept) = WINDOW_APP.lock() else { return };
    let (flag, none) = (
        WindowManagerFlags::KEEP_SCREEN_ON,
        WindowManagerFlags::empty(),
    );
    let (add, remove) = if on { (flag, none) } else { (none, flag) };
    if let Some(app) = kept.as_ref() {
        app.set_window_flags(add, remove);
    }
}

/// Returns Android's app-private internal files directory (`Context.getFilesDir()`), if available.
pub fn internal_data_dir() -> Option<PathBuf> {
    INTERNAL_DATA_DIR.get().cloned()
}

/// Attaches the current thread to the JVM and runs `f` with a `&mut Env` and a global reference to the Activity.
/// Any pending Java exception is logged and cleared before returning `None`.
pub fn with_activity<R>(
    f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> Result<R, jni::errors::Error>,
) -> Option<R> {
    let vm = JAVA_VM.get()?;
    let guard = ACTIVITY.lock().ok()?;
    let activity = guard.as_ref()?;
    match vm.attach_current_thread(|env| -> Result<R, jni::errors::Error> {
        let res = f(env, activity.as_ref());
        if res.is_err() && env.exception_occurred().is_some() {
            env.exception_describe();
            env.exception_clear();
        }
        res
    }) {
        Ok(value) => Some(value),
        Err(err) => {
            log_error(&format!("JNI call failed: {err}"));
            None
        }
    }
}

/// Attaches the current thread to the JVM and runs `f` with `&mut Env`.
pub fn with_env<R>(f: impl FnOnce(&mut Env<'_>) -> Result<R, jni::errors::Error>) -> Option<R> {
    let vm = JAVA_VM.get()?;
    match vm.attach_current_thread(|env| -> Result<R, jni::errors::Error> {
        let res = f(env);
        if res.is_err() && env.exception_occurred().is_some() {
            env.exception_describe();
            env.exception_clear();
        }
        res
    }) {
        Ok(value) => Some(value),
        Err(err) => {
            log_error(&format!("JNI call failed: {err}"));
            None
        }
    }
}

extern "system" fn native_set_insets<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _this: JObject<'local>,
    top: jint,
    bottom: jint,
    left: jint,
    right: jint,
) {
    unowned_env
        .with_env(|_| -> Result<(), jni::errors::Error> {
            crate::insets::set(
                u32::try_from(top.max(0)).unwrap_or(0),
                u32::try_from(bottom.max(0)).unwrap_or(0),
                u32::try_from(left.max(0)).unwrap_or(0),
                u32::try_from(right.max(0)).unwrap_or(0),
            );
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

extern "system" fn native_on_audio_event<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _this: JObject<'local>,
    code: jint,
) {
    unowned_env
        .with_env(|_| -> Result<(), jni::errors::Error> {
            crate::audio_session::push_code(code);
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

#[allow(clippy::too_many_arguments)]
extern "system" fn native_update_pad<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _this: JObject<'local>,
    id: jint,
    name: JString<'local>,
    buttons: jint,
    lx: jfloat,
    ly: jfloat,
    rx: jfloat,
    ry: jfloat,
    lt: jfloat,
    rt: jfloat,
) {
    unowned_env
        .with_env(|env| -> Result<(), jni::errors::Error> {
            let name = if name.is_null() {
                String::from("Gamepad")
            } else {
                name.try_to_string(env)?
            };
            crate::pads::update(id, name, buttons as u32, [lx, ly, rx, ry, lt, rt]);
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

#[allow(clippy::too_many_arguments)]
extern "system" fn native_motion<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _this: JObject<'local>,
    sensor: jint,
    rotation: jint,
    x: jfloat,
    y: jfloat,
    z: jfloat,
    nanos: jlong,
) {
    unowned_env
        .with_env(|_| -> Result<(), jni::errors::Error> {
            crate::motion::push(crate::motion::Event {
                sensor,
                values: [x, y, z],
                nanos,
                rotation,
            });
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

extern "system" fn native_service_message<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _this: JObject<'local>,
    service: JString<'local>,
    message: JString<'local>,
) {
    unowned_env
        .with_env(|env| -> Result<(), jni::errors::Error> {
            let service = service.try_to_string(env)?;
            crate::services::push(&service, message.try_to_string(env)?);
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}

extern "system" fn native_remove_pad<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _this: JObject<'local>,
    id: jint,
) {
    unowned_env
        .with_env(|_| -> Result<(), jni::errors::Error> {
            crate::pads::remove(id);
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
}
