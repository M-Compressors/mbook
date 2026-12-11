//! Sending text through the share sheet of the platform.

use rust_i18n::t;

/// Text that could not be offered to the share sheet.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ShareTextError {
    /// The share sheet of the platform could not be shown.
    #[cfg(not(target_os = "android"))]
    #[error("{}", t!("ui.share_sheet"))]
    Sheet(#[from] robius_share::Error),
    /// The activity of Android could not show the share sheet.
    #[cfg(target_os = "android")]
    #[error("{}", t!("ui.share_sheet"))]
    Sheet(#[source] android::JavaError),
}

/// Shows the share sheet of the platform with `text`: its targets (Notes,
/// Messages, Mail, messengers) receive it as plain text. It returns once the
/// sheet is shown; it must be called on the main thread.
#[cfg(not(target_os = "android"))]
pub(crate) fn share_text(text: &str) -> Result<(), ShareTextError> {
    robius_share::ShareSheet::new()
        .add_text(text)
        .share()
        .map_err(ShareTextError::from)
}

/// Asks the activity of Android to show the share sheet with `text`. The
/// activity starts the sheet on its own thread: the call returns before it
/// is shown.
#[cfg(target_os = "android")]
pub(crate) fn share_text(text: &str) -> Result<(), ShareTextError> {
    android::share(text).map_err(ShareTextError::Sheet)
}

#[cfg(target_os = "android")]
mod android {
    use gpui_mobile::android::jni::{activity, find_app_class, with_env};
    use jni::objects::{JObject, JValue};

    /// The activity of `mbook-android`, which shows the sheet.
    const ACTIVITY: &str = "io.github.m_compressors.mbook.MbookActivity";

    /// A call into Java that failed, as JNI describes it.
    #[derive(Debug, thiserror::Error)]
    #[error("{0}")]
    pub(crate) struct JavaError(String);

    pub(super) fn share(text: &str) -> Result<(), JavaError> {
        with_env(|env| {
            let class = find_app_class(env, ACTIVITY)?;
            let activity = activity(env)?;
            let text = env.new_string(text).map_err(|error| error.to_string())?;
            env.call_static_method(
                &class,
                jni::jni_str!("shareText"),
                jni::jni_sig!("(Landroid/app/Activity;Ljava/lang/String;)V"),
                &[
                    JValue::Object(&activity),
                    JValue::Object(&JObject::from(text)),
                ],
            )
            .map(drop)
            .map_err(|error| {
                env.exception_clear();
                error.to_string()
            })
        })
        .map_err(JavaError)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

    #[test]
    fn the_cause_of_a_failed_sheet_is_kept_as_the_source() {
        let error = ShareTextError::from(robius_share::Error::AlreadyOpen);
        assert_eq!(error.to_string(), "the share sheet could not be shown");
        assert_eq!(
            error.source().map(ToString::to_string).as_deref(),
            Some("another share sheet is already open")
        );
    }

    #[test]
    fn blank_text_is_refused_before_a_sheet_is_shown() {
        let error = share_text("  \n").unwrap_err();
        assert_eq!(
            error.source().map(ToString::to_string).as_deref(),
            Some("invalid share item")
        );
    }
}
