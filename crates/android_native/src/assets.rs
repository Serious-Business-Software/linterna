//! Reads the APK's assets through the Activity's `AssetManager`.

use std::io::Write;
use std::path::Path;

use jni::objects::{JByteArray, JValue};
use jni::{jni_sig, jni_str};

const CHUNK: usize = 64 << 10;

/// Streams the APK asset `name` (for example `videos/intro.ogv`) into `dest`, 64 KiB at a time.
pub fn copy_asset(name: &str, dest: &Path) -> std::io::Result<()> {
    let mut file = std::fs::File::create(dest)?;
    let manager = crate::app::with_activity(|env, activity| {
        let manager = env
            .call_method(
                activity,
                jni_str!("getAssets"),
                jni_sig!("()Landroid/content/res/AssetManager;"),
                &[],
            )?
            .l()?;
        env.new_global_ref(&manager)
    });
    let missing = || std::io::Error::other(format!("cannot read the APK asset {name}"));
    let manager = manager.ok_or_else(missing)?;
    // Outside `with_activity`, so a long copy does not hold the Activity from the main thread.
    let copied = crate::app::with_env(|env| {
        let path = env.new_string(name)?;
        let stream = env
            .call_method(
                manager.as_obj(),
                jni_str!("open"),
                jni_sig!("(Ljava/lang/String;)Ljava/io/InputStream;"),
                &[JValue::Object(&path)],
            )?
            .l()?;
        let array: JByteArray = env.new_byte_array(CHUNK)?;
        let mut chunk = vec![0i8; CHUNK];
        let written = loop {
            let read = env
                .call_method(
                    &stream,
                    jni_str!("read"),
                    jni_sig!("([B)I"),
                    &[JValue::Object(&array)],
                )?
                .i()?;
            let Ok(read) = usize::try_from(read) else {
                break Ok(());
            };
            array.get_region(env, 0, &mut chunk[..read])?;
            let bytes: Vec<u8> = chunk[..read].iter().map(|b| *b as u8).collect();
            if let Err(error) = file.write_all(&bytes) {
                break Err(error);
            }
        };
        env.call_method(&stream, jni_str!("close"), jni_sig!("()V"), &[])?;
        Ok(written)
    });
    copied.ok_or_else(missing)?
}
