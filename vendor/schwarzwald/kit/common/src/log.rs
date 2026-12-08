//! Log setup and redaction.
//!
//! [`init_stderr`] and [`init_test`] install a `tracing` subscriber that honours `RUST_LOG` and
//! falls back to a default level. They sit behind the `tracing` feature. [`redact_email`] is std
//! only and always present: a log line goes through it before it can carry an address.

/// Install the process subscriber: logs on stderr, `RUST_LOG` when set, else `default_level`.
/// stdout stays free for a protocol or for program output. A second call does nothing.
#[cfg(feature = "tracing")]
pub fn init_stderr(default_level: &str) {
    drop(
        tracing_subscriber::fmt()
            .with_writer(std::io::stderr)
            .with_env_filter(filter(default_level))
            .try_init(),
    );
}

/// Install the test subscriber once per process. The harness captures its output and shows it for
/// a failing test. A second call does nothing.
#[cfg(feature = "tracing")]
pub fn init_test(default_level: &str) {
    drop(
        tracing_subscriber::fmt()
            .with_env_filter(filter(default_level))
            .with_test_writer()
            .try_init(),
    );
}

#[cfg(feature = "tracing")]
fn filter(default_level: &str) -> tracing_subscriber::EnvFilter {
    tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(default_level))
}

/// An email address for a log line: the first character of the local part and the whole domain,
/// `a***@example.com`. Anything without an `@` is `***`.
#[must_use]
pub fn redact_email(email: &str) -> String {
    match email.split_once('@') {
        Some((local, domain)) => format!("{}***@{domain}", local.chars().next().unwrap_or('?')),
        None => "***".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use crate::log::redact_email;

    #[test]
    fn an_email_keeps_its_first_letter_and_domain() {
        assert_eq!(redact_email("alice@example.com"), "a***@example.com");
        assert_eq!(redact_email("@example.com"), "?***@example.com");
        assert_eq!(redact_email("émile@x.test"), "é***@x.test");
        assert_eq!(redact_email("not-an-address"), "***");
    }

    #[cfg(feature = "tracing")]
    #[test]
    fn a_second_init_does_not_panic() {
        crate::log::init_test("warn");
        crate::log::init_test("debug");
        crate::log::init_stderr("warn");
    }
}
