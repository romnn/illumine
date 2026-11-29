//! The live preview: a loopback reverse proxy in front of `hugo server` that highlights every
//! full page on its way through, as `illumine build` highlights a built site, and relays
//! everything else as the upstream sent it.
//!
//! Hugo's LiveReload script connects to Hugo's own port, so reloads keep working, provided Hugo
//! generates its links for the proxy and names its LiveReload port:
//! `hugo server --baseURL http://127.0.0.1:1314/ --appendPort=false --liveReloadPort 1313`.
//!
//! The policy:
//!
//! - **Requests.** `GET` and `HEAD` go upstream as they came, path, query and end-to-end headers
//!   (`Host`, `Range` and `If-*` among them) unchanged; any other method gets a `405`.
//!   `Accept-Encoding` is dropped, so Hugo answers without compression and a page stays
//!   readable.
//! - **Rewrite.** The upstream's answer to a `GET` is highlighted only when it is a full page:
//!   a `200` of exactly `text/html`, in UTF-8 or without a charset, without a content coding, a
//!   `Content-Range` or `Cache-Control: no-transform` on either hop.
//!   The page goes out as a `200` of `text/html; charset=utf-8` with its new length and
//!   `Cache-Control: no-store`, without the upstream's validators, range, coding, age, expiry or
//!   digest fields, which describe the bytes before the rewrite; its other headers stay.
//!   A `HEAD` of such a page gets the same headers and no length.
//! - **Relay.** Everything else, a `206`, `304` or redirect, an error, an asset or a page that
//!   is not eligible, goes out with the upstream's status, end-to-end headers and body.
//!   A body of known length streams through with it; one of unknown length is read whole first,
//!   so an upstream that fails gets a `502` before anything is sent.
//! - **Hops.** `Connection`, the fields it names and the other hop-by-hop fields stay on their
//!   hop, in both directions ([`is_hop`]).
//!
//! An upstream that fails in the middle of a body of known length leaves the client's response
//! short, and one that resets a body delimited by closing the connection, or ends a chunked body
//! after its `0\r\n` without the final line break, is taken as complete, as ureq reads such an
//! end, none of which a local Hugo does in practice.

use std::io::{Cursor, Read};
use std::time::Duration;

use ureq::http::{HeaderMap, header};

use crate::page;

/// How long connecting to the upstream may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// How long the upstream may take to send a response's headers, such as while Hugo rebuilds.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);

/// How long reading one response's body from the upstream may take.
const BODY_TIMEOUT: Duration = Duration::from_secs(60);

/// The hop-by-hop fields, which describe one connection and never cross the proxy, beside those
/// a `Connection` field names; `Content-Length` too, as each hop's transport writes its own.
const HOP: &[&str] = &[
    "connection",
    "content-length",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// The fields a highlighted page drops: they describe the upstream's bytes, not the page the
/// client gets, and the page sets its own type and caching.
const REWRITTEN: &[&str] = &[
    "accept-ranges",
    "age",
    "cache-control",
    "content-digest",
    "content-encoding",
    "content-range",
    "content-type",
    "digest",
    "etag",
    "expires",
    "last-modified",
    "repr-digest",
];

/// A response's body: a page or a body read whole, in memory, or the upstream's own, streamed.
type Body = Box<dyn Read + Send>;

/// Why one request could not be proxied.
#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("the request cannot be forwarded")]
    Request(#[from] ureq::http::Error),
    #[error("the upstream failed")]
    Upstream(#[from] ureq::Error),
    #[error("the upstream's page is not UTF-8")]
    Encoding(#[source] std::string::FromUtf8Error),
    #[error("the upstream sent header {0}, which cannot be passed on")]
    Header(String),
    #[error("failed to highlight the page")]
    Rewrite(#[from] lol_html::errors::RewritingError),
}

impl Error {
    /// The status the client gets: the highlighter's own failure is the proxy's, every other one
    /// the upstream's.
    fn status(&self) -> u16 {
        match self {
            Self::Rewrite(_) => 500,
            Self::Request(_) | Self::Upstream(_) | Self::Encoding(_) | Self::Header(_) => 502,
        }
    }
}

/// Serves `server`'s requests from `upstream`, such as `http://127.0.0.1:1313`, each on a thread
/// of its own, until the server is unblocked.
///
/// A request that cannot be proxied gets a `502 Bad Gateway`, or a `500` when the highlighter
/// fails, and its error goes to standard error.
pub fn serve(server: &tiny_http::Server, upstream: &str) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        // The client sees the upstream's own errors and redirects.
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_recv_response(Some(RESPONSE_TIMEOUT))
        .timeout_recv_body(Some(BODY_TIMEOUT))
        // The upstream is on loopback, never behind the environment's proxy.
        .proxy(None)
        .build()
        .into();
    let upstream = upstream.trim_end_matches('/');
    for request in server.incoming_requests() {
        let agent = agent.clone();
        let upstream = upstream.to_owned();
        std::thread::spawn(move || {
            let response = match request.method() {
                tiny_http::Method::Get | tiny_http::Method::Head => {
                    forward(&agent, &upstream, &request).unwrap_or_else(|err| {
                        eprintln!("{} {}: {}", request.method(), request.url(), chain(&err));
                        empty(err.status())
                    })
                }
                _ => empty(405).with_header(header_of("allow", "GET, HEAD")),
            };
            if let Err(err) = request.respond(response) {
                eprintln!("failed to answer a request: {err}");
            }
        });
    }
}

/// The upstream's answer to `request`, highlighted when it is a full page.
fn forward(
    agent: &ureq::Agent,
    upstream: &str,
    request: &tiny_http::Request,
) -> Result<tiny_http::Response<Body>, Error> {
    let head = request.method() == &tiny_http::Method::Head;
    let mut forwarded = ureq::http::Request::builder()
        .method(if head { "HEAD" } else { "GET" })
        .uri(format!("{upstream}{}", request.url()));
    let named = connection_named(
        request
            .headers()
            .iter()
            .filter(|field| field.field.equiv("connection"))
            .map(|field| field.value.as_str()),
    );
    let mut no_transform = false;
    for field in request.headers() {
        let name = field.field.as_str().as_str();
        no_transform |= name.eq_ignore_ascii_case("cache-control") && forbids(field.value.as_str());
        if !is_hop(name, &named) && !name.eq_ignore_ascii_case("accept-encoding") {
            forwarded = forwarded.header(name, field.value.as_str());
        }
    }
    let mut response = agent.run(forwarded.body(())?)?;

    let status = response.status().as_u16();
    let fields = response.headers();
    let named = connection_named(
        fields
            .get_all(header::CONNECTION)
            .iter()
            .filter_map(|value| value.to_str().ok()),
    );
    let length = fields
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok()?.trim().parse::<usize>().ok());
    let page = !no_transform && is_full_page(status, fields);
    let mut headers = Vec::new();
    for (name, value) in fields {
        let name = name.as_str();
        if is_hop(name, &named) || (page && REWRITTEN.contains(&name)) {
            continue;
        }
        let field = tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes())
            .map_err(|()| Error::Header(name.to_owned()))?;
        headers.push(field);
    }
    if page {
        headers.push(header_of("content-type", "text/html; charset=utf-8"));
        headers.push(header_of("cache-control", "no-store"));
    }
    let status = tiny_http::StatusCode(status);
    let bodyless = head || matches!(status.0, 204 | 304);
    if bodyless {
        // A page's `HEAD` has no length, since the rewrite decides it.
        let length = if page { None } else { length };
        return Ok(reply(status, headers, Box::new(std::io::empty()), length));
    }
    if !page && let Some(length) = length {
        let body = Box::new(response.into_body().into_reader());
        return Ok(reply(status, headers, body, Some(length)));
    }
    // A page, or a body of unknown length, arrives whole, or not at all, before anything of it
    // goes out.
    let mut bytes = response
        .body_mut()
        .with_config()
        .limit(u64::MAX)
        .read_to_vec()?;
    if page {
        let html = String::from_utf8(bytes).map_err(Error::Encoding)?;
        bytes = page::highlight_page(&html)?.html.into_bytes();
    }
    let length = bytes.len();
    Ok(reply(
        status,
        headers,
        Box::new(Cursor::new(bytes)),
        Some(length),
    ))
}

/// The response of `status`, `headers` and `body`, which goes out with `Content-Length` when its
/// `length` is known, whatever its size, a `HEAD`'s included.
fn reply(
    status: tiny_http::StatusCode,
    headers: Vec<tiny_http::Header>,
    body: Body,
    length: Option<usize>,
) -> tiny_http::Response<Body> {
    tiny_http::Response::new(status, headers, body, length, None).with_chunked_threshold(usize::MAX)
}

/// Whether the upstream's response of `status` with `fields` is a full page the proxy may
/// highlight: a `200` of exactly `text/html`, in UTF-8 or without a charset, without a content
/// coding, a range or `Cache-Control: no-transform`.
fn is_full_page(status: u16, fields: &HeaderMap) -> bool {
    let mut types = fields.get_all(header::CONTENT_TYPE).iter();
    let html = match (types.next(), types.next()) {
        (Some(value), None) => value.to_str().is_ok_and(is_utf8_html),
        _ => false,
    };
    let identity = fields
        .get_all(header::CONTENT_ENCODING)
        .iter()
        .all(|value| {
            value.to_str().is_ok_and(|codings| {
                codings
                    .split(',')
                    .all(|coding| coding.trim().eq_ignore_ascii_case("identity"))
            })
        });
    let transformable = !fields
        .get_all(header::CACHE_CONTROL)
        .iter()
        .any(|value| value.to_str().map_or(true, forbids));
    status == 200
        && html
        && identity
        && transformable
        && !fields.contains_key(header::CONTENT_RANGE)
}

/// Whether a `Content-Type` value is exactly `text/html`, with a UTF-8 charset or none.
fn is_utf8_html(value: &str) -> bool {
    let mut parts = value.split(';');
    let media = parts.next().unwrap_or_default().trim();
    media.eq_ignore_ascii_case("text/html")
        && parts.all(|parameter| match parameter.split_once('=') {
            Some((name, charset)) if name.trim().eq_ignore_ascii_case("charset") => charset
                .trim()
                .trim_matches('"')
                .eq_ignore_ascii_case("utf-8"),
            _ => true,
        })
}

/// Whether a `Cache-Control` value has the `no-transform` directive.
fn forbids(value: &str) -> bool {
    value
        .split(',')
        .any(|directive| directive.trim().eq_ignore_ascii_case("no-transform"))
}

/// The fields `connections`, the values of a message's `Connection` fields, name, in lowercase.
fn connection_named<'a>(connections: impl Iterator<Item = &'a str>) -> Vec<String> {
    connections
        .flat_map(|value| value.split(','))
        .map(|name| name.trim().to_ascii_lowercase())
        .filter(|name| !name.is_empty())
        .collect()
}

/// Whether the field `name` stays on its hop: a hop-by-hop field ([`HOP`]) or one the message's
/// `Connection` fields name, `named`.
fn is_hop(name: &str, named: &[String]) -> bool {
    HOP.iter().any(|hop| name.eq_ignore_ascii_case(hop))
        || named.iter().any(|hop| name.eq_ignore_ascii_case(hop))
}

/// A response without a body, of `status`.
fn empty(status: u16) -> tiny_http::Response<Body> {
    tiny_http::Response::new(
        tiny_http::StatusCode(status),
        Vec::new(),
        Box::new(std::io::empty()),
        Some(0),
        None,
    )
}

/// The header `name: value`.
#[expect(
    clippy::expect_used,
    reason = "every caller passes literals, an ASCII name without spaces and an ASCII value"
)]
fn header_of(name: &'static str, value: &'static str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes())
        .expect("a literal header is valid")
}

/// `err` and its causes, one after another.
fn chain(err: &dyn std::error::Error) -> String {
    let mut message = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    message
}

#[cfg(test)]
mod tests;
