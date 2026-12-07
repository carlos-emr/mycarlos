//! The native half of `PortalTrustPlugin.nativeInit` (Android only). The exported symbol lives in
//! the app's own library, not in the plugin crate, so the linker cannot drop it as unused; the
//! work is in `tauri_plugin_android_trust::initialize`, which builds and is tested on a host.
//!
//! It also holds the two JNI entries of the periodic worker (`NoticeCheck.kt`, part of #643): thin
//! shells over `worker_check::prepare_json` and `worker_check::finish_json`, where everything with
//! meaning is (and is tested on a computer).
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::sys::{jboolean, jlong};
use jni::EnvUnowned;

/// `ca.carlos.mycarlos.trust.PortalTrustPlugin.nativeInit(context)`.
#[no_mangle]
pub extern "system" fn Java_ca_carlos_mycarlos_trust_PortalTrustPlugin_nativeInit<'caller>(
    env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    context: JObject<'caller>,
) {
    tauri_plugin_android_trust::initialize(env, context);
}

/// `ca.carlos.mycarlos.trust.NoticeCheck.prepare(dir, wrapKey, now, mayRun): String`: the signed
/// requests of the Portals that are due, as JSON. The caller wipes `wrapKey` afterwards.
#[no_mangle]
pub extern "system" fn Java_ca_carlos_mycarlos_trust_NoticeCheck_prepare<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    dir: JString<'caller>,
    wrap_key: JByteArray<'caller>,
    now: jlong,
    may_run: jboolean,
) -> JObject<'caller> {
    // The return type is a `JObject` (which has a null `Default`, what the exception policy returns
    // after throwing); the value is a `java.lang.String`.
    let outcome = env.with_env(|env| -> Result<_, jni::errors::Error> {
        let dir = dir.try_to_string(env)?;
        let mut key = env.convert_byte_array(&wrap_key)?;
        // `jboolean` is a plain `bool` in the jni-sys this jni uses (0.4).
        let json = crate::worker_check::prepare_json(&dir, &key, now, may_run);
        zeroize::Zeroize::zeroize(&mut key);
        Ok(JObject::from(JString::from_str(env, json)?))
    });
    outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `ca.carlos.mycarlos.trust.NoticeCheck.finish(dir, wrapKey, now, mayRun, results): String`: what to
/// do after the requests were sent (show the notice, when to run next, whether the Keystore item is to
/// go), as JSON. `now` is the one `prepare` returned.
#[no_mangle]
pub extern "system" fn Java_ca_carlos_mycarlos_trust_NoticeCheck_finish<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    dir: JString<'caller>,
    wrap_key: JByteArray<'caller>,
    now: jlong,
    may_run: jboolean,
    results: JString<'caller>,
) -> JObject<'caller> {
    let outcome = env.with_env(|env| -> Result<_, jni::errors::Error> {
        let dir = dir.try_to_string(env)?;
        let results = results.try_to_string(env)?;
        let mut key = env.convert_byte_array(&wrap_key)?;
        let json = crate::worker_check::finish_json(&dir, &key, now, may_run, &results);
        zeroize::Zeroize::zeroize(&mut key);
        Ok(JObject::from(JString::from_str(env, json)?))
    });
    outcome.resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}
