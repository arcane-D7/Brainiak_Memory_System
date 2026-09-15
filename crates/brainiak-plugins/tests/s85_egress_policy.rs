//! S85-002 acceptance: policy-filtered egress.
//!
//! host_http_fetch allows only hosts on the request envelope's `net_hosts`
//! list (filled by the host from the workspace policy). Everything else is
//! a structured denial. Redirects are never followed (each hop re-gated).

/// Unit-check the URL shapes the host fn must handle (the real gate is
/// host-side; this pins the fixture contract).
#[test]
fn url_shapes_for_egress_gate() {
    for url in [
        "https://api.example.com/v1/x",
        "https://api.example.com:8443/v1",
        "http://localhost:7007/health",
    ] {
        assert!(url.contains("://"), "fixture shape: {url}");
        let rest = url.split("://").nth(1).unwrap();
        let authority = rest.split('/').next().unwrap();
        let host = authority.split(':').next().unwrap();
        assert!(!host.is_empty(), "host extractable: {url}");
    }
}
