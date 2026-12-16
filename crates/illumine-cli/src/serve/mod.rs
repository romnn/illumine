//! The live preview: a loopback reverse proxy in front of a dev server, such as `hugo server`,
//! that highlights every full page on its way through, as `illumine build` highlights a built
//! site, and passes everything else through as it arrives.
//!
//! The policy:
//!
//! - **Requests.** Every request goes upstream with its method, path, query, end-to-end headers
//!   (`Host`, `Range` and `If-*` among them) and body, streamed.
//!   `Accept-Encoding` is dropped, so the upstream answers without compression and a page stays
//!   readable.
//! - **Rewrite.** A response is highlighted only when it is a full page: a `200` of exactly
//!   `text/html`, in UTF-8 or without a charset, without a content coding, a `Content-Range` or
//!   `Cache-Control: no-transform` on either hop.
//!   The page goes out as a `200` of `text/html; charset=utf-8` with its new length and
//!   `Cache-Control: no-store`, without the upstream's validators, range, coding, age, expiry or
//!   digest fields, which describe the bytes before the rewrite; its other headers stay.
//!   A `HEAD` of such a page gets the same headers and no length.
//! - **Relay.** Everything else, a `206`, `304` or redirect, an error, an asset, an event stream
//!   or a page that is not eligible, goes out with the upstream's status, end-to-end headers and
//!   body, each part of the body as soon as it arrives.
//! - **Upgrades.** A request to switch protocols, such as a live-reload WebSocket, goes upstream
//!   with its `Upgrade` and `Connection` fields; once the upstream answers `101`, the proxy
//!   copies bytes both ways until either side closes.
//! - **Hops.** `Connection`, the fields it names and the other hop-by-hop fields stay on their
//!   hop, in both directions ([`is_hop`]).
//!
//! A page arrives whole, or not at all, before any of it goes out, so an upstream that fails
//! while sending one gets a `502`.
//! A relayed body that fails midway leaves the client's response short.

use std::convert::Infallible;
use std::time::Duration;

use http_body_util::{BodyExt as _, Either, Full};
use hyper::body::{Body as _, Bytes, Incoming};
use hyper::header::{self, HeaderMap, HeaderValue};
use hyper::http::uri::{Authority, PathAndQuery};
use hyper::{Method, Request, Response, StatusCode, Uri};
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};

use crate::page;

/// How long connecting to the upstream may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// How long the upstream may take to send a response's headers, such as while Hugo rebuilds.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);

/// How long reading a whole page from the upstream may take, before it is highlighted.
const PAGE_TIMEOUT: Duration = Duration::from_secs(60);

/// The hop-by-hop fields, which describe one connection and never cross the proxy, beside those
/// a `Connection` field names.
///
/// `Expect` is answered by the proxy's own server, which sends the `100 Continue` itself.
const HOP: &[&str] = &[
    "connection",
    "expect",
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
    "content-length",
    "content-range",
    "content-type",
    "digest",
    "etag",
    "expires",
    "last-modified",
    "repr-digest",
];

/// A response's body: a page or an empty body, in memory, or the upstream's own, streamed.
type Body = Either<Full<Bytes>, Incoming>;

/// The dev server the proxy forwards to.
#[derive(Debug, Clone)]
pub struct Upstream {
    /// Where it listens, such as `127.0.0.1:1313`.
    authority: Authority,
    /// The path every request's path is appended to, without a trailing `/`, often empty.
    base: String,
}

impl Upstream {
    /// The upstream at `url`, an `http://` URL such as `http://127.0.0.1:1313`, or `None` when
    /// it is not one.
    pub fn parse(url: &str) -> Option<Self> {
        let uri: Uri = url.parse().ok()?;
        if uri.scheme_str() != Some("http") || uri.query().is_some() {
            return None;
        }
        Some(Self {
            authority: uri.authority()?.clone(),
            base: uri.path().trim_end_matches('/').to_owned(),
        })
    }
}

/// Why one request could not be proxied.
#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("failed to connect to the upstream")]
    Connect(#[source] std::io::Error),
    #[error("the upstream took too long")]
    Timeout,
    #[error("the upstream switched protocols unasked")]
    Switch,
    #[error("the request cannot be forwarded")]
    Request(#[from] hyper::http::Error),
    #[error("the upstream failed")]
    Upstream(#[from] hyper::Error),
    #[error("the upstream's page is not UTF-8")]
    Encoding(#[source] std::string::FromUtf8Error),
    #[error("failed to highlight the page")]
    Rewrite(#[from] lol_html::errors::RewritingError),
    #[error("the highlighter stopped")]
    Highlighter(#[from] tokio::task::JoinError),
}

impl Error {
    /// The status the client gets: the highlighter's own failure is the proxy's, every other one
    /// the upstream's.
    fn status(&self) -> StatusCode {
        match self {
            Self::Rewrite(_) | Self::Highlighter(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Connect(_)
            | Self::Timeout
            | Self::Switch
            | Self::Request(_)
            | Self::Upstream(_)
            | Self::Encoding(_) => StatusCode::BAD_GATEWAY,
        }
    }
}

/// Serves the connections `listener` accepts from `upstream`, each on a task of its own.
///
/// A request that cannot be proxied gets a `502 Bad Gateway`, or a `500` when the highlighter
/// fails, and its error goes to standard error.
///
/// # Errors
///
/// Returns an error when the listener stops accepting connections.
pub async fn serve(listener: TcpListener, upstream: Upstream) -> std::io::Result<()> {
    loop {
        let (stream, _) = listener.accept().await?;
        let upstream = upstream.clone();
        tokio::spawn(async move {
            let service = hyper::service::service_fn(move |request| {
                let upstream = upstream.clone();
                async move { Ok::<_, Infallible>(answer(&upstream, request).await) }
            });
            let connection = hyper::server::conn::http1::Builder::new()
                .serve_connection(TokioIo::new(stream), service)
                .with_upgrades();
            if let Err(err) = connection.await {
                eprintln!("failed to answer a client: {}", chain(&err));
            }
        });
    }
}

/// The response to `request`, or the status of the error that kept it from being proxied.
async fn answer(upstream: &Upstream, request: Request<Incoming>) -> Response<Body> {
    let method = request.method().clone();
    let uri = request.uri().clone();
    forward(upstream, request).await.unwrap_or_else(|err| {
        eprintln!("{method} {uri}: {}", chain(&err));
        let mut response = Response::new(Either::Left(Full::default()));
        *response.status_mut() = err.status();
        response
    })
}

/// The upstream's answer to `request`, highlighted when it is a full page.
async fn forward(
    upstream: &Upstream,
    mut request: Request<Incoming>,
) -> Result<Response<Body>, Error> {
    // A request asks to switch protocols with an `Upgrade` field that its `Connection` names.
    let named = connection_named(request.headers());
    let upgrade = request.headers().contains_key(header::UPGRADE)
        && named.iter().any(|name| name == "upgrade");
    let client_side = upgrade.then(|| hyper::upgrade::on(&mut request));
    let (parts, body) = request.into_parts();
    let head = parts.method == Method::HEAD;

    // The request upstream
    let no_transform = parts
        .headers
        .get_all(header::CACHE_CONTROL)
        .iter()
        .any(forbids);
    let mut headers = end_to_end(&parts.headers, &named, &[header::ACCEPT_ENCODING.as_str()]);
    if upgrade && let Some(protocols) = parts.headers.get(header::UPGRADE) {
        headers.insert(header::UPGRADE, protocols.clone());
        headers.insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
    }
    // The upstream hop is HTTP/1.1, where a body of unknown length has to be chunked, or hyper
    // sends a `GET` or `HEAD` without it.
    if body.size_hint().exact().is_none() {
        headers.insert(
            header::TRANSFER_ENCODING,
            HeaderValue::from_static("chunked"),
        );
    }
    if !headers.contains_key(header::HOST) {
        headers.insert(
            header::HOST,
            HeaderValue::from_str(upstream.authority.as_str()).map_err(hyper::http::Error::from)?,
        );
    }
    let path = parts.uri.path_and_query().map_or("/", PathAndQuery::as_str);
    let mut forwarded = Request::builder()
        .method(parts.method)
        .uri(format!("{}{path}", upstream.base))
        .body(body)?;
    *forwarded.headers_mut() = headers;

    let stream = tokio::time::timeout(CONNECT_TIMEOUT, connect(&upstream.authority))
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(Error::Connect)?;
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
    tokio::spawn(async move {
        if let Err(err) = connection.with_upgrades().await {
            eprintln!("the connection to the upstream failed: {}", chain(&err));
        }
    });
    let mut response = tokio::time::timeout(RESPONSE_TIMEOUT, sender.send_request(forwarded))
        .await
        .map_err(|_| Error::Timeout)??;

    // Switching protocols
    if response.status() == StatusCode::SWITCHING_PROTOCOLS {
        let protocol = response.headers().get(header::UPGRADE).cloned();
        let (Some(client_side), Some(protocol)) = (client_side, protocol) else {
            return Err(Error::Switch);
        };
        let upstream_side = hyper::upgrade::on(&mut response);
        tokio::spawn(async move {
            if let Err(err) = tunnel(client_side, upstream_side).await {
                eprintln!("the upgraded connection failed: {}", chain(&err));
            }
        });
        let (mut parts, _) = response.into_parts();
        parts.headers = end_to_end(&parts.headers, &connection_named(&parts.headers), &[]);
        parts.headers.insert(header::UPGRADE, protocol);
        parts
            .headers
            .insert(header::CONNECTION, HeaderValue::from_static("upgrade"));
        return Ok(Response::from_parts(parts, Either::Left(Full::default())));
    }

    let (mut parts, body) = response.into_parts();
    let named = connection_named(&parts.headers);
    let page = !no_transform && is_full_page(parts.status, &parts.headers);
    let dropped: &[&str] = if page { REWRITTEN } else { &[] };
    parts.headers = end_to_end(&parts.headers, &named, dropped);
    if !page {
        // Relay
        return Ok(Response::from_parts(parts, Either::Right(body)));
    }

    // Rewrite
    parts.headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    parts
        .headers
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if head {
        return Ok(Response::from_parts(parts, Either::Left(Full::default())));
    }
    let bytes = tokio::time::timeout(PAGE_TIMEOUT, body.collect())
        .await
        .map_err(|_| Error::Timeout)??
        .to_bytes();
    let page = tokio::task::spawn_blocking(move || {
        let html = String::from_utf8(bytes.into()).map_err(Error::Encoding)?;
        Ok::<_, Error>(page::highlight_page(&html)?)
    })
    .await??;
    Ok(Response::from_parts(
        parts,
        Either::Left(Full::new(Bytes::from(page.html))),
    ))
}

/// A connection to the upstream at `authority`.
async fn connect(authority: &Authority) -> std::io::Result<TcpStream> {
    let host = authority
        .host()
        .trim_start_matches('[')
        .trim_end_matches(']');
    TcpStream::connect((host, authority.port_u16().unwrap_or(80))).await
}

/// Copies bytes both ways between the client's and the upstream's upgraded connections until
/// either side closes.
async fn tunnel(
    client: hyper::upgrade::OnUpgrade,
    upstream: hyper::upgrade::OnUpgrade,
) -> Result<(), TunnelError> {
    let (client, upstream) = tokio::try_join!(client, upstream)?;
    tokio::io::copy_bidirectional(&mut TokioIo::new(client), &mut TokioIo::new(upstream)).await?;
    Ok(())
}

/// Why an upgraded connection ended early.
#[derive(Debug, thiserror::Error)]
enum TunnelError {
    #[error("a side did not switch protocols")]
    Upgrade(#[from] hyper::Error),
    #[error("copying between the sides failed")]
    Copy(#[from] std::io::Error),
}

/// The fields of `headers` that cross the proxy: neither hop-by-hop ([`is_hop`]) nor named in
/// `named`, a message's `Connection` fields, nor in `dropped`.
fn end_to_end(headers: &HeaderMap, named: &[String], dropped: &[&str]) -> HeaderMap {
    let mut kept = HeaderMap::with_capacity(headers.len());
    for (name, value) in headers {
        if !is_hop(name.as_str(), named) && !dropped.contains(&name.as_str()) {
            kept.append(name, value.clone());
        }
    }
    kept
}

/// Whether the upstream's response of `status` with `fields` is a full page the proxy may
/// highlight: a `200` of exactly `text/html`, in UTF-8 or without a charset, without a content
/// coding, a range or `Cache-Control: no-transform`.
fn is_full_page(status: StatusCode, fields: &HeaderMap) -> bool {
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
    let transformable = !fields.get_all(header::CACHE_CONTROL).iter().any(forbids);
    status == StatusCode::OK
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

/// Whether a `Cache-Control` value has the `no-transform` directive, or cannot be read.
fn forbids(value: &HeaderValue) -> bool {
    value.to_str().map_or(true, |value| {
        value
            .split(',')
            .any(|directive| directive.trim().eq_ignore_ascii_case("no-transform"))
    })
}

/// The fields a message's `Connection` fields name, in lowercase.
fn connection_named(headers: &HeaderMap) -> Vec<String> {
    headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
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
