//! Building HTTP clients that work without the system's CA certificates.

use std::sync::Once;

/// Builds a client that trusts the system's CA certificates. A minimal Linux install may have
/// none (no `ca-certificates` package), and reqwest then refuses to build a client at all, so
/// fall back to the Mozilla roots built into the binary.
pub(crate) fn build(builder: impl Fn() -> reqwest::ClientBuilder) -> reqwest::Result<reqwest::Client> {
    builder().build().or_else(|system| {
        let client = with_builtin_roots(builder()).map_err(|_| system)?;
        static WARNED: Once = Once::new();
        WARNED.call_once(|| tracing::warn!("no system CA certificates; using the built-in ones (install ca-certificates to use the system's)"));
        Ok(client)
    })
}

fn with_builtin_roots(builder: reqwest::ClientBuilder) -> reqwest::Result<reqwest::Client> {
    let roots = webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().map(|der| reqwest::Certificate::from_der(der)).collect::<Result<Vec<_>, _>>()?;
    builder.tls_certs_only(roots).build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_roots_make_a_client() {
        with_builtin_roots(reqwest::Client::builder()).unwrap();
    }
}
