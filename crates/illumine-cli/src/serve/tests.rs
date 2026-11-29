//! The proxy between a raw client and a scripted origin, over plain sockets, so each test sees
//! exactly what crosses each hop.

use std::io::Write as _;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use color_eyre::eyre;
use googletest::prelude::*;

use super::*;

/// The page the origin serves, which only the proxy highlights.
const PAGE: &str = r#"<pre><code class="language-rust">fn main() {}</code></pre>"#;

/// The fields every scripted response carries, so the proxy's server adds none of its own.
const DATE_AND_SERVER: [&str; 2] = ["Date: Sun, 29 Nov 2026 12:00:00 GMT", "Server: origin"];

/// An origin on a free loopback port and the heads of the requests it got, in lowercase.
struct Origin {
    address: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Origin {
    /// An origin that answers each request with the raw response `reply` makes of its head,
    /// then closes the connection.
    fn new(reply: impl Fn(&str) -> Vec<u8> + Send + 'static) -> eyre::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}", listener.local_addr()?);
        let seen = Arc::new(Mutex::new(Vec::new()));
        std::thread::spawn({
            let seen = Arc::clone(&seen);
            move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let head = read_head(&mut stream);
                    let response = reply(&head);
                    seen.lock().unwrap().push(head.to_ascii_lowercase());
                    if let Err(err) = stream.write_all(&response) {
                        eprintln!("the origin failed to answer: {err}");
                    }
                }
            }
        });
        Ok(Self { address, seen })
    }

    /// The head of the last request the origin got.
    fn last(&self) -> String {
        self.seen
            .lock()
            .unwrap()
            .last()
            .cloned()
            .unwrap_or_default()
    }
}

/// A request's head, read up to its blank line.
fn read_head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0; 1];
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|read| read == 1) {
        head.extend_from_slice(&byte);
    }
    String::from_utf8_lossy(&head).into_owned()
}

/// A raw response of `status`, the fields `fields` and `body`, with its length unless it gives
/// its own framing or is a `304`, which has none.
fn response(status: &str, fields: &[&str], body: &str) -> Vec<u8> {
    let mut lines = vec![format!("HTTP/1.1 {status}")];
    lines.extend(
        DATE_AND_SERVER
            .iter()
            .chain(fields)
            .map(ToString::to_string),
    );
    let framed = status.starts_with("304")
        || fields.iter().any(|field| {
            let field = field.to_ascii_lowercase();
            field.starts_with("content-length") || field.starts_with("transfer-encoding")
        });
    if !framed {
        lines.push(format!("Content-Length: {}", body.len()));
    }
    format!("{}\r\n\r\n{body}", lines.join("\r\n")).into_bytes()
}

/// A proxy in front of `origin`, and its address.
fn proxy(origin: &Origin) -> eyre::Result<(Arc<tiny_http::Server>, String)> {
    let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").map_err(|err| eyre::eyre!(err))?);
    let address = server
        .server_addr()
        .to_ip()
        .ok_or_else(|| eyre::eyre!("no address"))?
        .to_string();
    std::thread::spawn({
        let server = Arc::clone(&server);
        let upstream = origin.address.clone();
        move || serve(&server, &upstream)
    });
    Ok((server, address))
}

/// What came back for one request: its status line, its fields in lowercase, sorted, and its
/// body.
#[derive(Debug)]
struct Exchange {
    status: String,
    fields: Vec<String>,
    body: Vec<u8>,
}

impl Exchange {
    /// The value of the field `name`, which is lowercase.
    fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find_map(|field| field.strip_prefix(name)?.strip_prefix(": "))
    }
}

/// Splits the raw response `raw` into an [`Exchange`].
fn parse(raw: &[u8]) -> Exchange {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap_or_default().to_owned();
    let mut fields: Vec<String> = lines.map(str::to_ascii_lowercase).collect();
    fields.sort();
    Exchange {
        status,
        fields,
        body: raw.get(split + 4..).unwrap_or_default().to_vec(),
    }
}

/// Sends the raw `request` to the proxy at `address` and reads the response until the proxy
/// closes the connection, as the request's `Connection: close` asks.
fn exchange(address: &str, request: &str) -> eyre::Result<Exchange> {
    let mut stream = TcpStream::connect(address)?;
    stream.write_all(request.as_bytes())?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    Ok(parse(&raw))
}

/// A full page comes back highlighted as the build highlights it, with its new length, its own
/// type and `no-store`, and none of the fields of the upstream's bytes, while the request went
/// upstream with its path, query and host.
#[gtest]
fn full_pages_are_highlighted_with_their_own_metadata() -> eyre::Result<()> {
    let origin = Origin::new(|_| {
        response(
            "200 OK",
            &[
                "Content-Type: text/html; charset=UTF-8",
                "ETag: \"page\"",
                "Last-Modified: Sun, 29 Nov 2026 11:00:00 GMT",
                "Accept-Ranges: bytes",
                "Cache-Control: max-age=60",
                "Age: 5",
                "Expires: Sun, 29 Nov 2026 13:00:00 GMT",
                "Digest: sha-256=abc",
                "X-Kept: yes",
            ],
            PAGE,
        )
    })?;
    let (server, address) = proxy(&origin)?;
    let got = exchange(
        &address,
        "GET /sub/page/?q=1 HTTP/1.1\r\nHost: preview.test\r\nConnection: close\r\n\r\n",
    )?;

    let highlighted = page::highlight_page(PAGE)?.html;
    expect_that!(got.status, eq("HTTP/1.1 200 OK"));
    expect_that!(String::from_utf8_lossy(&got.body), eq(highlighted.as_str()));
    expect_that!(
        got.field("content-length"),
        some(eq(highlighted.len().to_string().as_str()))
    );
    expect_that!(
        got.field("content-type"),
        some(eq("text/html; charset=utf-8"))
    );
    expect_that!(got.field("cache-control"), some(eq("no-store")));
    expect_that!(got.field("x-kept"), some(eq("yes")));
    for dropped in [
        "etag",
        "last-modified",
        "accept-ranges",
        "age",
        "expires",
        "digest",
    ] {
        expect_that!(got.field(dropped), none(), "{dropped}");
    }
    let seen = origin.last();
    expect_that!(seen, starts_with("get /sub/page/?q=1 http/1.1\r\n"));
    expect_that!(seen, contains_substring("\r\nhost: preview.test\r\n"));
    server.unblock();
    Ok(())
}

/// A page the proxy may not rewrite goes out as the origin sent it: its status, every field
/// and its body.
#[gtest]
fn ineligible_responses_are_relayed_verbatim() -> eyre::Result<()> {
    let cases: [(&str, Vec<u8>); 5] = [
        (
            "an encoded page",
            response(
                "200 OK",
                &["Content-Type: text/html", "Content-Encoding: gzip"],
                "not really gzip",
            ),
        ),
        (
            "a page that forbids transforms",
            response(
                "200 OK",
                &["Content-Type: text/html", "Cache-Control: no-transform"],
                PAGE,
            ),
        ),
        (
            "another media type",
            response("200 OK", &["Content-Type: text/html-extra"], PAGE),
        ),
        (
            "a part of a page",
            response(
                "206 Partial Content",
                &["Content-Type: text/html", "Content-Range: bytes 0-9/100"],
                "<pre><code",
            ),
        ),
        (
            "a redirect to a page",
            response(
                "302 Found",
                &["Content-Type: text/html", "Location: /sub/"],
                "<a href=\"/sub/\">moved</a>",
            ),
        ),
    ];
    for (case, raw) in cases {
        let expected = parse(&raw);
        let origin = Origin::new(move |_| raw.clone())?;
        let (server, address) = proxy(&origin)?;
        let got = exchange(&address, "GET / HTTP/1.1\r\nConnection: close\r\n\r\n")?;
        expect_that!(got.status, eq(&expected.status), "{case}");
        // The proxy's server closes the connection, as the client asked.
        let fields: Vec<&String> = got
            .fields
            .iter()
            .filter(|field| !field.starts_with("connection"))
            .collect();
        expect_that!(
            fields,
            eq(&expected.fields.iter().collect::<Vec<_>>()),
            "{case}"
        );
        expect_that!(got.body, eq(&expected.body), "{case}");
        server.unblock();
    }
    Ok(())
}

/// A range and conditions reach the origin unchanged, compression is not asked for, and the
/// origin's part of an asset comes back as it sent it; a `HEAD` goes upstream as a `HEAD`.
#[gtest]
fn requests_reach_the_origin_as_they_came() -> eyre::Result<()> {
    let origin = Origin::new(|head| {
        let fields = ["Content-Type: text/css", "Content-Range: bytes 0-4/17"];
        if head.starts_with("HEAD") {
            response(
                "206 Partial Content",
                &[&fields[..], &["Content-Length: 5"]].concat(),
                "",
            )
        } else {
            response("206 Partial Content", &fields, "a { c")
        }
    })?;
    let (server, address) = proxy(&origin)?;
    let request = |method: &str| {
        format!(
            "{method} /style.css HTTP/1.1\r\nRange: bytes=0-4\r\nIf-Range: \"css\"\r\n\
             If-None-Match: \"old\"\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n"
        )
    };
    let got = exchange(&address, &request("GET"))?;
    expect_that!(got.status, eq("HTTP/1.1 206 Partial Content"));
    expect_that!(got.field("content-range"), some(eq("bytes 0-4/17")));
    expect_that!(got.body, eq(b"a { c"));
    let seen = origin.last();
    expect_that!(seen, starts_with("get /style.css "));
    for kept in [
        "\r\nrange: bytes=0-4\r\n",
        "\r\nif-range: \"css\"\r\n",
        "\r\nif-none-match: \"old\"\r\n",
    ] {
        expect_that!(seen, contains_substring(kept));
    }
    expect_that!(seen, not(contains_substring("accept-encoding")));

    exchange(&address, &request("HEAD"))?;
    expect_that!(origin.last(), starts_with("head /style.css "));
    server.unblock();
    Ok(())
}

/// A `304` and an asset's `HEAD` keep the origin's fields, its length where it gave one, and
/// send no body.
#[gtest]
fn bodyless_responses_keep_the_origins_metadata() -> eyre::Result<()> {
    let origin = Origin::new(|head| {
        if head.starts_with("HEAD") {
            response(
                "200 OK",
                &["Content-Type: text/css", "Content-Length: 17"],
                "",
            )
        } else {
            response("304 Not Modified", &["ETag: \"css\""], "")
        }
    })?;
    let (server, address) = proxy(&origin)?;

    let not_modified = exchange(
        &address,
        "GET /style.css HTTP/1.1\r\nIf-None-Match: \"css\"\r\nConnection: close\r\n\r\n",
    )?;
    expect_that!(not_modified.status, eq("HTTP/1.1 304 Not Modified"));
    expect_that!(not_modified.field("etag"), some(eq("\"css\"")));
    expect_that!(not_modified.field("content-length"), none());
    expect_that!(not_modified.body, is_empty());

    let head = exchange(
        &address,
        "HEAD /style.css HTTP/1.1\r\nConnection: close\r\n\r\n",
    )?;
    expect_that!(head.status, eq("HTTP/1.1 200 OK"));
    expect_that!(head.field("content-length"), some(eq("17")));
    expect_that!(head.body, is_empty());
    server.unblock();
    Ok(())
}

/// A `HEAD` of a page the proxy would rewrite gets the rewritten page's fields: no length,
/// since the rewrite decides it, no validators, and no body.
#[gtest]
fn a_pages_head_has_no_length_or_validators() -> eyre::Result<()> {
    let origin = Origin::new(|_| {
        response(
            "200 OK",
            &[
                "Content-Type: text/html",
                "Content-Length: 59",
                "ETag: \"page\"",
                "Last-Modified: Sun, 29 Nov 2026 11:00:00 GMT",
            ],
            "",
        )
    })?;
    let (server, address) = proxy(&origin)?;
    let got = exchange(&address, "HEAD / HTTP/1.1\r\nConnection: close\r\n\r\n")?;

    expect_that!(origin.last(), starts_with("head / "));
    expect_that!(got.status, eq("HTTP/1.1 200 OK"));
    expect_that!(got.field("content-length"), none());
    expect_that!(got.field("etag"), none());
    expect_that!(got.field("last-modified"), none());
    expect_that!(got.field("cache-control"), some(eq("no-store")));
    expect_that!(got.body, is_empty());
    server.unblock();
    Ok(())
}

/// A body of unknown length that breaks off is a `502` before anything of it goes out, for an
/// asset and for a page alike.
#[gtest]
fn an_upstream_that_breaks_off_is_a_bad_gateway() -> eyre::Result<()> {
    for media in ["text/css", "text/html"] {
        let origin = Origin::new(move |_| {
            response(
                "200 OK",
                &[
                    &format!("Content-Type: {media}"),
                    "Transfer-Encoding: chunked",
                ],
                "5\r\nab",
            )
        })?;
        let (server, address) = proxy(&origin)?;
        let got = exchange(&address, "GET / HTTP/1.1\r\nConnection: close\r\n\r\n")?;
        expect_that!(got.status, eq("HTTP/1.1 502 Bad Gateway"), "{media}");
        expect_that!(got.body, is_empty(), "{media}");
        server.unblock();
    }
    Ok(())
}

/// A field a `Connection` field names stays on its hop, the client's and the origin's, while
/// the other fields cross.
#[gtest]
fn connection_named_fields_stay_on_their_hop() -> eyre::Result<()> {
    let origin = Origin::new(|_| {
        response(
            "200 OK",
            &[
                "Content-Type: text/css",
                "Connection: x-back",
                "X-Back: 1",
                "X-Kept: 1",
            ],
            "a {}",
        )
    })?;
    let (server, address) = proxy(&origin)?;
    let got = exchange(
        &address,
        "GET /style.css HTTP/1.1\r\nConnection: close, x-hop\r\nX-Hop: 1\r\nX-End: 1\r\n\r\n",
    )?;

    let seen = origin.last();
    expect_that!(seen, contains_substring("\r\nx-end: 1\r\n"));
    expect_that!(seen, not(contains_substring("x-hop")));
    expect_that!(got.field("x-kept"), some(eq("1")));
    expect_that!(got.field("x-back"), none());
    expect_that!(got.body, eq(b"a {}"));
    server.unblock();
    Ok(())
}

/// A method other than `GET` and `HEAD` is refused before it reaches the origin.
#[gtest]
fn other_methods_are_not_allowed() -> eyre::Result<()> {
    let origin = Origin::new(|_| response("200 OK", &["Content-Type: text/css"], "a {}"))?;
    let (server, address) = proxy(&origin)?;
    let got = exchange(
        &address,
        "POST / HTTP/1.1\r\nContent-Length: 1\r\nConnection: close\r\n\r\nx",
    )?;
    expect_that!(got.status, eq("HTTP/1.1 405 Method Not Allowed"));
    expect_that!(got.field("allow"), some(eq("get, head")));
    expect_that!(*origin.seen.lock().unwrap(), is_empty());
    server.unblock();
    Ok(())
}
