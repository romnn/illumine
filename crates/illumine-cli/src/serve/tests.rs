//! The proxy between a raw client and a scripted origin, over plain sockets, so each test sees
//! exactly what crosses each hop.

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

use color_eyre::eyre;
use googletest::prelude::*;
use indoc::indoc;

use super::*;

/// The page the origin serves, which only the proxy highlights.
const PAGE: &str = r#"<pre><code class="language-rust">fn main() {}</code></pre>"#;

/// The fields every scripted response carries, so the proxy's server adds none of its own.
const DATE_AND_SERVER: [&str; 2] = ["Date: Sun, 29 Nov 2026 12:00:00 GMT", "Server: origin"];

/// An origin on a free loopback port and the requests it got, their heads in lowercase.
struct Origin {
    address: String,
    seen: mpsc::Receiver<String>,
}

impl Origin {
    /// An origin that answers each request with the raw response `reply` makes of its head,
    /// then closes the connection.
    ///
    /// A request's body, as long as its `Content-Length` says or up to the end of its chunks, is
    /// read too, and kept after its head as it arrived.
    fn new(reply: impl Fn(&str) -> Vec<u8> + Send + 'static) -> eyre::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}", listener.local_addr()?);
        let (captured, seen) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let head = read_head(&mut stream);
                let response = reply(&head);
                let head = head.to_ascii_lowercase();
                let length = head
                    .split("\r\n")
                    .find_map(|field| field.strip_prefix("content-length: "))
                    .and_then(|length| length.trim().parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0; length];
                if let Err(err) = stream.read_exact(&mut body) {
                    eprintln!("the origin failed to read a body: {err}");
                }
                if head.contains("\r\ntransfer-encoding: chunked\r\n") {
                    let mut byte = [0; 1];
                    while !body.ends_with(b"0\r\n\r\n")
                        && stream.read(&mut byte).is_ok_and(|read| read == 1)
                    {
                        body.extend_from_slice(&byte);
                    }
                }
                // Queued before the answer, so a client that has its response finds it.
                if captured
                    .send(head + &String::from_utf8_lossy(&body))
                    .is_err()
                {
                    // The test that reads the captures is over.
                    return;
                }
                if let Err(err) = stream.write_all(&response) {
                    eprintln!("the origin failed to answer: {err}");
                }
            }
        });
        Ok(Self { address, seen })
    }

    /// The last request the origin got since the previous call.
    fn last(&self) -> String {
        self.seen.try_iter().last().unwrap_or_default()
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

/// A raw request of the request line `line`, the fields `fields` and `body`, which brings its
/// own framing.
fn request(line: &str, fields: &[&str], body: &str) -> String {
    let mut lines = vec![line];
    lines.extend(fields);
    format!("{}\r\n\r\n{body}", lines.join("\r\n"))
}

/// The address of a proxy in front of the upstream at `upstream`, such as `http://127.0.0.1:80`,
/// which serves until the test ends.
fn proxy_to(upstream: &str) -> eyre::Result<String> {
    let upstream = Upstream::parse(upstream).ok_or_else(|| eyre::eyre!("not an upstream"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let listener = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))?;
    let address = listener.local_addr()?.to_string();
    std::thread::spawn(move || runtime.block_on(serve(listener, upstream)));
    Ok(address)
}

/// The address of a proxy in front of `origin`.
fn proxy(origin: &Origin) -> eyre::Result<String> {
    proxy_to(&origin.address)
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

/// A full page comes back highlighted as the build highlights it, with its new length and
/// `no-store`, and none of the fields of the upstream's bytes, while the request went upstream
/// with its path, query and host.
#[gtest]
fn full_pages_are_highlighted_with_their_own_metadata() -> eyre::Result<()> {
    let origin = Origin::new(|_| {
        response(
            "200 OK",
            &[
                "Content-Type: text/html; charset=UTF-8",
                r#"ETag: "page""#,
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
    let address = proxy(&origin)?;
    let got = exchange(
        &address,
        &request(
            "GET /sub/page/?q=1 HTTP/1.1",
            &["Host: preview.test", "Connection: close"],
            "",
        ),
    )?;

    let highlighted = String::from_utf8(page::highlight_page(PAGE.as_bytes())?.html)?;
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
    Ok(())
}

/// A page that is not UTF-8 goes out with its own bytes, and with the type the upstream gave it,
/// which leaves its encoding to the page's `<meta>`.
#[gtest]
fn a_page_in_another_encoding_stays_in_it() -> eyre::Result<()> {
    let page = b"<meta charset=\"iso-8859-1\"><p>\xe9</p>";
    let length = format!("Content-Length: {}", page.len());
    let mut raw = response("200 OK", &["Content-Type: text/html", &length], "");
    raw.extend_from_slice(page);
    let origin = Origin::new(move |_| raw.clone())?;
    let address = proxy(&origin)?;
    let got = exchange(
        &address,
        &request("GET / HTTP/1.1", &["Connection: close"], ""),
    )?;

    expect_that!(got.status, eq("HTTP/1.1 200 OK"));
    expect_that!(got.field("content-type"), some(eq("text/html")));
    expect_that!(got.body, eq(page));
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
                r#"<a href="/sub/">moved</a>"#,
            ),
        ),
    ];
    for (case, raw) in cases {
        let expected = parse(&raw);
        let origin = Origin::new(move |_| raw.clone())?;
        let address = proxy(&origin)?;
        let got = exchange(
            &address,
            &request("GET / HTTP/1.1", &["Connection: close"], ""),
        )?;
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
    let address = proxy(&origin)?;
    let conditional = |method: &str| {
        request(
            &format!("{method} /style.css HTTP/1.1"),
            &[
                "Range: bytes=0-4",
                r#"If-Range: "css""#,
                r#"If-None-Match: "old""#,
                "Accept-Encoding: gzip",
                "Connection: close",
            ],
            "",
        )
    };
    let got = exchange(&address, &conditional("GET"))?;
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

    exchange(&address, &conditional("HEAD"))?;
    expect_that!(origin.last(), starts_with("head /style.css "));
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
            response("304 Not Modified", &[r#"ETag: "css""#], "")
        }
    })?;
    let address = proxy(&origin)?;

    let not_modified = exchange(
        &address,
        &request(
            "GET /style.css HTTP/1.1",
            &[r#"If-None-Match: "css""#, "Connection: close"],
            "",
        ),
    )?;
    expect_that!(not_modified.status, eq("HTTP/1.1 304 Not Modified"));
    expect_that!(not_modified.field("etag"), some(eq(r#""css""#)));
    expect_that!(not_modified.field("content-length"), none());
    expect_that!(not_modified.body, is_empty());

    let head = exchange(
        &address,
        &request("HEAD /style.css HTTP/1.1", &["Connection: close"], ""),
    )?;
    expect_that!(head.status, eq("HTTP/1.1 200 OK"));
    expect_that!(head.field("content-length"), some(eq("17")));
    expect_that!(head.body, is_empty());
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
                r#"ETag: "page""#,
                "Last-Modified: Sun, 29 Nov 2026 11:00:00 GMT",
            ],
            "",
        )
    })?;
    let address = proxy(&origin)?;
    let got = exchange(
        &address,
        &request("HEAD / HTTP/1.1", &["Connection: close"], ""),
    )?;

    expect_that!(origin.last(), starts_with("head / "));
    expect_that!(got.status, eq("HTTP/1.1 200 OK"));
    expect_that!(got.field("content-length"), none());
    expect_that!(got.field("etag"), none());
    expect_that!(got.field("last-modified"), none());
    expect_that!(got.field("cache-control"), some(eq("no-store")));
    expect_that!(got.body, is_empty());
    Ok(())
}

/// A page whose body breaks off is a `502` before anything of it goes out, while an asset's
/// status and the part that arrived have already gone out, so the client's body is short.
#[gtest]
fn a_page_that_breaks_off_is_a_bad_gateway() -> eyre::Result<()> {
    for media in ["text/css", "text/html"] {
        let origin = Origin::new(move |_| {
            response(
                "200 OK",
                &[
                    &format!("Content-Type: {media}"),
                    "Transfer-Encoding: chunked",
                ],
                // A chunk of five bytes that breaks off after one.
                indoc! {"
                    5\r
                    a"},
            )
        })?;
        let address = proxy(&origin)?;
        let got = exchange(
            &address,
            &request("GET / HTTP/1.1", &["Connection: close"], ""),
        )?;
        if media == "text/html" {
            expect_that!(got.status, eq("HTTP/1.1 502 Bad Gateway"), "{media}");
            expect_that!(got.body, is_empty(), "{media}");
        } else {
            expect_that!(got.status, eq("HTTP/1.1 200 OK"), "{media}");
            // The one byte that arrived, as a chunk of the proxy's own, and no final chunk, so
            // the client sees the body end early.
            expect_that!(got.body, eq(b"1\r\na\r\n"), "{media}");
        }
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
    let address = proxy(&origin)?;
    let got = exchange(
        &address,
        &request(
            "GET /style.css HTTP/1.1",
            &["Connection: close, x-hop", "X-Hop: 1", "X-End: 1"],
            "",
        ),
    )?;

    let seen = origin.last();
    expect_that!(seen, contains_substring("\r\nx-end: 1\r\n"));
    expect_that!(seen, not(contains_substring("x-hop")));
    expect_that!(got.field("x-kept"), some(eq("1")));
    expect_that!(got.field("x-back"), none());
    expect_that!(got.body, eq(b"a {}"));
    Ok(())
}

/// A `POST` goes upstream with its body, and its answer comes back.
#[gtest]
fn other_methods_reach_the_origin_with_their_body() -> eyre::Result<()> {
    let origin = Origin::new(|_| response("201 Created", &["Content-Type: text/plain"], "made"))?;
    let address = proxy(&origin)?;
    let got = exchange(
        &address,
        &request(
            "POST /items HTTP/1.1",
            &["Content-Length: 5", "Connection: close"],
            "hello",
        ),
    )?;
    expect_that!(got.status, eq("HTTP/1.1 201 Created"));
    expect_that!(got.body, eq(b"made"));
    let seen = origin.last();
    expect_that!(seen, starts_with("post /items "));
    expect_that!(seen, ends_with("\r\n\r\nhello"));

    // A body of unknown length stays chunked, even on a `GET`, which hyper otherwise sends
    // without one.
    // One byte, so it stays one chunk however the proxy reads it.
    let chunks = indoc! {"
        1\r
        x\r
        0\r
        \r
    "};
    exchange(
        &address,
        &request(
            "GET /items HTTP/1.1",
            &["Transfer-Encoding: chunked", "Connection: close"],
            chunks,
        ),
    )?;
    let seen = origin.last();
    expect_that!(seen, starts_with("get /items "));
    expect_that!(
        seen,
        contains_substring("\r\ntransfer-encoding: chunked\r\n")
    );
    expect_that!(seen, ends_with(chunks));
    Ok(())
}

/// Each event of an endless event stream reaches the client as soon as the origin sends it,
/// before the origin sends the next.
#[gtest]
fn an_event_stream_reaches_the_client_as_it_arrives() -> eyre::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let upstream = format!("http://{}", listener.local_addr()?);
    // The origin sends its second event only once the client has the first.
    let (first_seen, wait_for_client) = mpsc::channel::<()>();
    std::thread::spawn(move || -> eyre::Result<()> {
        let (mut stream, _) = listener.accept()?;
        read_head(&mut stream);
        stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
              Transfer-Encoding: chunked\r\n\r\n",
        )?;
        stream.write_all(b"d\r\ndata: first\n\n\r\n")?;
        wait_for_client.recv()?;
        stream.write_all(b"e\r\ndata: second\n\n\r\n")?;
        // The stream stays open, as an event stream does.
        std::thread::sleep(Duration::from_secs(60));
        Ok(())
    });
    let address = proxy_to(&upstream)?;

    let mut client = TcpStream::connect(&address)?;
    client.set_read_timeout(Some(Duration::from_secs(10)))?;
    client.write_all(b"GET /events HTTP/1.1\r\nHost: preview.test\r\n\r\n")?;
    let first = read_until(&mut client, "data: first")?;
    expect_that!(first, starts_with("HTTP/1.1 200 OK\r\n"));
    first_seen.send(())?;
    expect_that!(
        read_until(&mut client, "data: second")?,
        ends_with("data: second")
    );
    Ok(())
}

/// A request to switch protocols reaches the origin with its `Upgrade` and `Connection`
/// fields, and once the origin switches, bytes flow both ways, as a live-reload WebSocket's do.
#[gtest]
fn an_upgrade_is_tunneled_both_ways() -> eyre::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let upstream = format!("http://{}", listener.local_addr()?);
    let (head_seen, head) = mpsc::channel::<String>();
    std::thread::spawn(move || -> eyre::Result<()> {
        let (mut stream, _) = listener.accept()?;
        head_seen.send(read_head(&mut stream).to_ascii_lowercase())?;
        // The first bytes of the new protocol arrive with the switch, in one write.
        stream.write_all(
            b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
              Connection: Upgrade\r\nSec-WebSocket-Accept: accepted\r\n\r\nhi",
        )?;
        // Echoes what the client sends, upper-cased, so the reply can only come from here.
        let mut message = [0; 4];
        stream.read_exact(&mut message)?;
        stream.write_all(&message.to_ascii_uppercase())?;
        Ok(())
    });
    let address = proxy_to(&upstream)?;

    let mut client = TcpStream::connect(&address)?;
    client.set_read_timeout(Some(Duration::from_secs(10)))?;
    client.write_all(
        b"GET /livereload HTTP/1.1\r\nHost: preview.test\r\nUpgrade: websocket\r\n\
          Connection: Upgrade\r\nSec-WebSocket-Key: key\r\nSec-WebSocket-Version: 13\r\n\r\n",
    )?;
    let switched = read_until(&mut client, "\r\n\r\n")?;
    expect_that!(
        switched,
        starts_with("HTTP/1.1 101 Switching Protocols\r\n")
    );
    expect_that!(
        switched.to_ascii_lowercase(),
        contains_substring("sec-websocket-accept: accepted")
    );
    let seen = head.recv_timeout(Duration::from_secs(10))?;
    expect_that!(seen, contains_substring("\r\nupgrade: websocket\r\n"));
    expect_that!(seen, contains_substring("\r\nconnection: upgrade\r\n"));
    expect_that!(seen, contains_substring("\r\nsec-websocket-key: key\r\n"));

    let mut early = [0; 2];
    client.read_exact(&mut early)?;
    expect_that!(&early, eq(b"hi"));

    client.write_all(b"ping")?;
    let mut reply = [0; 4];
    client.read_exact(&mut reply)?;
    expect_that!(&reply, eq(b"PING"));
    Ok(())
}

/// What `stream` sends up to and including the first `end`, read a byte at a time so nothing
/// after it is consumed.
fn read_until(stream: &mut TcpStream, end: &str) -> eyre::Result<String> {
    let mut read = Vec::new();
    let mut byte = [0; 1];
    while !read.ends_with(end.as_bytes()) {
        stream.read_exact(&mut byte)?;
        read.extend_from_slice(&byte);
    }
    Ok(String::from_utf8_lossy(&read).into_owned())
}
