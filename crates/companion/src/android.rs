//! Android: the native methods of the app's `Core` (Kotlin,
//! `companion/app/src/main/kotlin/…/Core.kt`), which loads this library.
//! Two of them, strings in and a string out: nothing else of Java is
//! touched. Exporting them is the only `unsafe` here.

use std::path::Path;

use jni::EnvUnowned;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JString};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The app's log, in the system's (logcat), which says the time and the
/// level of each line itself. Nothing below `info`, whoever says it: at
/// `trace` a dependency dumps the bytes it exchanges with a server, the
/// proof of a password and a session's token among them
/// (`rustine_game::logfile::QUIET`).
fn log() {
    use tracing_logcat::{LogcatMakeWriter, LogcatTag};
    use tracing_subscriber::Layer;
    use tracing_subscriber::filter::{LevelFilter, Targets};

    let Ok(writer) = LogcatMakeWriter::new(LogcatTag::Fixed("rustine-companion".to_string()))
    else {
        return;
    };
    let format = tracing_subscriber::fmt::format()
        .with_level(false)
        .without_time();
    let quiet = Targets::new().with_default(LevelFilter::INFO);
    let _ = tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .event_format(format)
                .with_ansi(false)
                .with_writer(writer)
                .with_filter(quiet),
        )
        .try_init();
}

/// `Core.start(files, cache, language, device)`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_net_sw_1servers_rustine_companion_Core_start<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    files: JString<'caller>,
    cache: JString<'caller>,
    language: JString<'caller>,
    device: JString<'caller>,
) {
    unowned
        .with_env(|env| -> jni::errors::Result<()> {
            let files = files.try_to_string(env)?;
            let cache = cache.try_to_string(env)?;
            let language = language.try_to_string(env)?;
            let device = device.try_to_string(env)?;
            log();
            crate::start(Path::new(&files), Path::new(&cache), &language, &device);
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}

/// `Core.ask(request)`: a request in JSON, its answer in JSON
/// (`crate::ask`). Blocks until the server answered.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_net_sw_1servers_rustine_companion_Core_ask<'caller>(
    mut unowned: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    request: JString<'caller>,
) -> JString<'caller> {
    unowned
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            let request = request.try_to_string(env)?;
            JString::from_str(env, crate::ask::answer(&request))
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}
