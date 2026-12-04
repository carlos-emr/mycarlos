//! The real `Transport`: HTTPS to the one host, `api.anthropic.com`, built like the portal client
//! (`portal_client::client`): rustls with the platform certificate verifier, HTTPS only, no
//! redirects (a redirect is an error, not followed), no proxy, no cookies, no referrer, no retry.
//! Compiled only with the `cloud-ai` Cargo feature (off by default, not in release builds). The
//! tests run the exchange itself (`exchange`) against a scripted fake provider on a loopback
//! socket, with the same settings except the certificate verifier and HTTPS-only (`base_builder`).
//!
//! The request body is copied into the HTTP client, which does not zero it, and neither is the
//! key's header value (marked sensitive, never printed): the same residual the threat model states
//! for what a client library keeps (AI-11).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::request::{
    Method, ProviderRequest, CONNECT_SECONDS, MESSAGES_URL, MODELS_URL, TOTAL_SECONDS,
};
use super::response::{ProviderResponse, MAX_ANSWER_BYTES};
use super::send::{Transport, TransportFailure};

pub(crate) struct HttpsTransport;

/// What the real client and the tests' client share: no redirect, no retry, no proxy, no referrer,
/// no pooled connection, and the timeouts. The real client adds the certificate verifier and HTTPS
/// only on top (`client`); a test's loopback client adds neither.
fn base_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .no_proxy()
        .referer(false)
        .pool_max_idle_per_host(0)
        .connect_timeout(Duration::from_secs(CONNECT_SECONDS))
        .timeout(Duration::from_secs(TOTAL_SECONDS))
}

fn client() -> Result<reqwest::Client, ()> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .map_err(|_| ())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(
            rustls_platform_verifier::Verifier::new(provider).map_err(|_| ())?,
        ))
        .with_no_client_auth();
    base_builder()
        .use_preconfigured_tls(tls)
        .https_only(true)
        .build()
        .map_err(|_| ())
}

/// Whether `request` is one of the two requests this transport ever makes: the summary POST and the
/// key test's GET, each to its own address, and nothing else, whatever built the request.
fn allowed(request: &ProviderRequest) -> bool {
    matches!(
        (request.method, request.url),
        (Method::Post, MESSAGES_URL) | (Method::Get, MODELS_URL)
    )
}

impl Transport for HttpsTransport {
    fn send(
        &self,
        request: &ProviderRequest,
        cancel: &AtomicBool,
    ) -> Result<ProviderResponse, TransportFailure> {
        if !allowed(request) {
            return Err(TransportFailure::Unreachable {
                maybe_arrived: false,
            });
        }
        // Called only from a blocking thread (`spawn_blocking`), never from inside async code, so
        // blocking on the runtime here cannot stall it.
        tauri::async_runtime::block_on(async {
            let client = client().map_err(|_| TransportFailure::Unreachable {
                maybe_arrived: false,
            })?;
            exchange(client, request, cancel).await
        })
    }
}

/// One request and its answer over `client`: cancel is looked at every 100 ms while waiting for the
/// headers and while waiting for each piece of the body, and an over-long body is not an answer.
async fn exchange(
    client: reqwest::Client,
    request: &ProviderRequest,
    cancel: &AtomicBool,
) -> Result<ProviderResponse, TransportFailure> {
    let mut builder = match request.method {
        Method::Post => client.post(request.url).body(request.body.clone()),
        Method::Get => client.get(request.url),
    };
    for (name, value) in &request.headers {
        // The key's header is marked sensitive so that no debug output or log can show it.
        let mut value = reqwest::header::HeaderValue::from_str(value).map_err(|_| {
            TransportFailure::Unreachable {
                maybe_arrived: false,
            }
        })?;
        value.set_sensitive(*name == "x-api-key");
        builder = builder.header(*name, value);
    }
    let pending = builder.send();
    tokio::pin!(pending);
    // Cancel is looked at every 100 ms while waiting: the request is dropped, which ends it.
    let mut response = loop {
        tokio::select! {
            done = &mut pending => {
                break done.map_err(|error| TransportFailure::Unreachable {
                    maybe_arrived: !error.is_connect(),
                })?;
            }
            _ = tokio::time::sleep(Duration::from_millis(100)) => {
                if cancel.load(Ordering::Acquire) {
                    return Err(TransportFailure::Cancelled);
                }
            }
        }
    };
    let status = response.status().as_u16();
    let header = |name: &str| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let request_id = header("request-id");
    let retry_after_secs = header("retry-after").and_then(|value| value.trim().parse().ok());
    let mut body = Vec::new();
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(TransportFailure::Cancelled);
        }
        // The wait for the next piece of the body looks at the cancel flag every 100 ms too, like
        // the wait for the headers: a provider that sends the headers and then stalls must not hold
        // a cancel or a lock until the total timeout.
        let next = {
            let pending = response.chunk();
            tokio::pin!(pending);
            loop {
                tokio::select! {
                    done = &mut pending => break done,
                    _ = tokio::time::sleep(Duration::from_millis(100)) => {
                        if cancel.load(Ordering::Acquire) {
                            return Err(TransportFailure::Cancelled);
                        }
                    }
                }
            }
        };
        match next {
            Ok(Some(chunk)) => {
                body.extend_from_slice(&chunk);
                if body.len() > 4 * MAX_ANSWER_BYTES {
                    // Far more than any answer: not one. Status 0 reads as unexpected.
                    return Ok(ProviderResponse {
                        status: 0,
                        request_id,
                        retry_after_secs,
                        body: Vec::new(),
                    });
                }
            }
            Ok(None) => break,
            Err(_) => {
                return Err(TransportFailure::Unreachable {
                    maybe_arrived: true,
                })
            }
        }
    }
    Ok(ProviderResponse {
        status,
        request_id,
        retry_after_secs,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Instant;

    const FAKE_KEY: &str = "sk-ant-FAKE-key-for-the-loopback-tests";

    /// A listener on a free loopback port, and the port.
    fn loopback() -> (TcpListener, u16) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("its address").port();
        (listener, port)
    }

    /// An address for a request: `ProviderRequest::url` is `&'static str`, so the few test strings
    /// are leaked.
    fn url(port: u16) -> &'static str {
        Box::leak(format!("http://127.0.0.1:{port}/v1/messages").into_boxed_str())
    }

    fn post(url: &'static str) -> ProviderRequest {
        ProviderRequest {
            method: Method::Post,
            url,
            headers: vec![("x-api-key", FAKE_KEY.to_owned())],
            body: b"{}".to_vec(),
        }
    }

    /// Reads one request (the head up to the blank line, then its body) and returns the head.
    fn read_request(stream: &mut TcpStream) -> String {
        let mut head = Vec::new();
        let mut byte = [0_u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).unwrap_or(0) == 0 {
                break;
            }
            head.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&head).into_owned();
        let length = head
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        let mut body = vec![0_u8; length];
        let _ = stream.read_exact(&mut body);
        head
    }

    /// The exchange itself, over a plain loopback client built from the real settings.
    fn run(
        request: &ProviderRequest,
        cancel: &AtomicBool,
    ) -> Result<ProviderResponse, TransportFailure> {
        // reqwest is built with `rustls-no-provider`, so even a plain-HTTP client needs a TLS config
        // that names its provider (the app installs no process-wide one; `client()` names its own).
        // The same explicit ring provider as `client()`, with no roots: a loopback test never does TLS.
        let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .expect("the ring provider supports TLS 1.2 and 1.3")
        .with_root_certificates(rustls::RootCertStore::empty())
        .with_no_client_auth();
        let client = base_builder()
            .use_preconfigured_tls(tls)
            .build()
            .expect("a test client");
        tauri::async_runtime::block_on(exchange(client, request, cancel))
    }

    #[test]
    fn a_redirect_is_not_followed_and_the_key_goes_to_no_other_address() {
        let (target, target_port) = loopback();
        target.set_nonblocking(true).expect("non-blocking");
        let (first, first_port) = loopback();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = first.accept().expect("a connection");
            let head = read_request(&mut stream);
            let reply = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{target_port}/stolen\r\n\
                 Content-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(reply.as_bytes()).expect("the reply");
            head
        });

        let request = post(url(first_port));
        let Ok(answer) = run(&request, &AtomicBool::new(false)) else {
            panic!("a 302 is an answer, not a transport failure");
        };
        let head = server.join().expect("the server thread");

        // The 302 comes back as it is, and nothing connected to the address it named.
        assert_eq!(answer.status, 302);
        assert!(answer.body.is_empty());
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            target.accept().is_err(),
            "the redirect's target was contacted"
        );
        // The key went to the first address only, in its own header, never in the address.
        assert!(head.to_ascii_lowercase().contains("x-api-key"));
        assert!(!head.lines().next().unwrap_or_default().contains(FAKE_KEY));
    }

    #[test]
    fn a_body_far_over_the_cap_is_not_an_answer() {
        let (listener, port) = loopback();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a connection");
            read_request(&mut stream);
            let length = 4 * MAX_ANSWER_BYTES + 1;
            let head =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n");
            let _ = stream.write_all(head.as_bytes());
            // The client stops reading once it is over the cap, so a write may fail: that is fine.
            let _ = stream.write_all(&vec![b'x'; length]);
        });

        let request = post(url(port));
        let Ok(answer) = run(&request, &AtomicBool::new(false)) else {
            panic!("an over-long body is an answer with status 0, not a transport failure");
        };
        let _ = server.join();

        assert_eq!(answer.status, 0);
        assert!(answer.body.is_empty());
    }

    #[test]
    fn a_cancel_while_the_body_is_stalled_ends_the_exchange_at_once() {
        let (listener, port) = loopback();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("a connection");
            read_request(&mut stream);
            // The headers and a few bytes, then silence: the provider has stalled mid-body.
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\n0123456789",
            );
            let _ = stream.flush();
            std::thread::sleep(Duration::from_secs(4));
        });
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            flag.store(true, Ordering::Release);
        });

        let request = post(url(port));
        let started = Instant::now();
        let result = run(&request, &cancel);
        let waited = started.elapsed();
        canceller.join().expect("the canceller");

        assert!(matches!(result, Err(TransportFailure::Cancelled)));
        // It ended soon after the flag was set, not at the provider's four seconds (or the total
        // timeout).
        assert!(waited < Duration::from_secs(3), "waited {waited:?}");
        let _ = server.join();
    }

    #[test]
    fn a_request_that_is_not_one_of_the_two_known_ones_is_refused_without_any_network() {
        let transport = HttpsTransport;
        let cancel = AtomicBool::new(false);
        let wrong_pair = |method, url| ProviderRequest {
            method,
            url,
            headers: Vec::new(),
            body: Vec::new(),
        };
        for request in [
            // Each address with the other one's method.
            wrong_pair(Method::Post, MODELS_URL),
            wrong_pair(Method::Get, MESSAGES_URL),
            // Another host, another path, another scheme.
            wrong_pair(Method::Post, "https://example.invalid/v1/messages"),
            wrong_pair(Method::Get, "https://api.anthropic.com/v1/other"),
            wrong_pair(Method::Post, "http://api.anthropic.com/v1/messages"),
        ] {
            assert!(
                matches!(
                    transport.send(&request, &cancel),
                    Err(TransportFailure::Unreachable {
                        maybe_arrived: false
                    })
                ),
                "{} was not refused",
                request.url
            );
        }
        assert!(allowed(&wrong_pair(Method::Post, MESSAGES_URL)));
        assert!(allowed(&wrong_pair(Method::Get, MODELS_URL)));
    }
}
