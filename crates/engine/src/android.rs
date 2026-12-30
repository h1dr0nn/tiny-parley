//! Calls into the app's `Phone` class: recording, encoding and storage that Android offers only to Java.
//!
//! Everything goes through `Phone.call(name, arguments)`, which takes and returns text and throws when it fails.

use anyhow::{Context, Result, anyhow};
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JClass, JFloatArray, JObject, JString, JThrowable, JValue},
};
use std::sync::OnceLock;

static JAVA: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

/// `class` is kept because threads started here cannot look up the app's classes by name.
pub fn init(env: &JNIEnv, class: &JClass) -> Result<()> {
    let _ = JAVA.set((env.get_java_vm()?, env.new_global_ref(class)?));
    Ok(())
}

fn with<T>(f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<T>) -> Result<T> {
    let (vm, class) = JAVA.get().context("the app is not ready")?;
    let mut env = vm.attach_current_thread()?;
    let class: &JClass = class.as_obj().into();
    // threads of the app's own runtime stay attached, so nothing would free these for a long time
    let r = env.with_local_frame(32, |env| f(env, class));
    r.map_err(|e| message(&mut env).map_or_else(|| e.into(), |m| anyhow!(m)))
}

/// What the exception that is being thrown says.
fn message(env: &mut JNIEnv) -> Option<String> {
    let e: JThrowable = env.exception_occurred().ok().filter(|e| !e.is_null())?;
    env.exception_clear().ok()?;
    let read = |env: &mut JNIEnv, name: &str| -> Option<String> {
        let s = env.call_method(&e, name, "()Ljava/lang/String;", &[]).ok()?.l().ok()?;
        if s.is_null() {
            return None;
        }
        Some(env.get_string(&JString::from(s)).ok()?.into())
    };
    let s = read(env, "getMessage").or_else(|| read(env, "toString"));
    let _ = env.exception_clear();
    s
}

pub fn call(name: &str, args: &[&str]) -> Result<Option<String>> {
    with(|env, class| {
        let list = env.new_object_array(args.len() as i32, "java/lang/String", JObject::null())?;
        for (i, a) in args.iter().enumerate() {
            let a = env.new_string(a)?;
            env.set_object_array_element(&list, i as i32, a)?;
        }
        let name = env.new_string(name)?;
        let r = env
            .call_static_method(
                class,
                "call",
                "(Ljava/lang/String;[Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&name), JValue::Object(&list)],
            )?
            .l()?;
        if r.is_null() {
            return Ok(None);
        }
        Ok(Some(env.get_string(&JString::from(r))?.into()))
    })
}

/// For calls whose failure changes nothing for the caller.
pub fn tell(name: &str, args: &[&str]) {
    if let Err(e) = call(name, args) {
        log::warn!("{name}: {e:#}");
    }
}

/// Reads what a recorder opened with `call("open", …)` has collected, without waiting. Returns how much of `out`
/// was filled.
pub fn read(recorder: i32, out: &mut [f32]) -> Result<usize> {
    with(|env, class| {
        let r = env.call_static_method(class, "read", "(II)[F", &[recorder.into(), (out.len() as i32).into()])?.l()?;
        let a = JFloatArray::from(r);
        let n = (env.get_array_length(&a)? as usize).min(out.len());
        env.get_float_array_region(&a, 0, &mut out[..n])?;
        Ok(n)
    })
}
