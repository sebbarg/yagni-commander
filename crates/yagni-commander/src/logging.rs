//! The app's log on stderr (`RUST_LOG`; warnings and up without it), less
//! what gpui and gpui-component warn about on a healthy system.

use log::{Log, Metadata, Record};

/// gpui's macOS text system warns about every duplicate face in the system
/// font family (harmless: it skips them), once per font key loaded.
const DEFAULT_FILTER: &str = "warn,gpui_platform_apple::text_system=error";

/// The family gpui-component asks for to see what a missing font resolves
/// to (`theme/mono_font.rs`, since 1.0); gpui warns that it is missing.
const PROBE_FONT: &str = "gpui-kit-font-that-is-not-installed";

pub fn init() {
    let logger =
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(DEFAULT_FILTER))
            .build();
    log::set_max_level(logger.filter());
    log::set_boxed_logger(Box::new(WithoutProbe(logger))).expect("no logger set before");
}

/// Drops the warning about [`PROBE_FONT`] alone: one about any other font
/// is worth seeing.
struct WithoutProbe<L>(L);

impl<L: Log> Log for WithoutProbe<L> {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.0.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        let probe = record.target() == "gpui::text_system"
            && record.args().to_string().contains(PROBE_FONT);
        if !probe {
            self.0.log(record);
        }
    }

    fn flush(&self) {
        self.0.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Kept(Mutex<Vec<String>>);

    impl Log for Kept {
        fn enabled(&self, _: &Metadata) -> bool {
            true
        }
        fn log(&self, record: &Record) {
            self.0.lock().unwrap().push(record.args().to_string());
        }
        fn flush(&self) {}
    }

    #[test]
    fn only_the_probe_font_is_dropped() {
        let logger = WithoutProbe(Kept::default());
        let log = |target: &str, text: &str| {
            logger.log(
                &Record::builder()
                    .target(target)
                    .args(format_args!("{text}"))
                    .build(),
            );
        };
        let probe = format!("failed to load font Font {{ family: \"{PROBE_FONT}\" }}");
        log("gpui::text_system", &probe);
        log("gpui::text_system", "failed to load font JetBrains Mono NL");
        log("elsewhere", &probe);
        assert_eq!(
            *logger.0.0.lock().unwrap(),
            ["failed to load font JetBrains Mono NL", probe.as_str()]
        );
    }
}
