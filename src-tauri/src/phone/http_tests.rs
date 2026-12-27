//! Intent: the page's lock reads a request one way only, so nothing in front
//! of it can smuggle a second `Host`, login or body past the checks.

use super::{Rejection, Request, read_request};

async fn read(text: &str) -> Result<Request, Rejection> {
    read_request(&mut text.as_bytes()).await
}

#[tokio::test]
async fn an_ordinary_request_is_read_whole() {
    let request = read(
        "POST /api/pair?x=1 HTTP/1.1\r\nHost: quota.example.ts.net\r\n\
         Cookie: a=1; b=2\r\nContent-Length: 4\r\n\r\n1234extra",
    )
    .await
    .unwrap();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/api/pair");
    assert_eq!(request.body, b"1234");
    assert_eq!(request.sole_header("host"), Some("quota.example.ts.net"));
    assert_eq!(request.sole_cookie("b"), Some("2"));
}

#[tokio::test]
async fn a_repeated_header_or_cookie_is_believed_neither_way() {
    let request = read("GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\nCookie: k=1; k=2\r\n\r\n")
        .await
        .unwrap();
    assert_eq!(request.sole_header("host"), None);
    assert_eq!(request.sole_cookie("k"), None);
}

#[tokio::test]
async fn ambiguous_requests_are_refused() {
    for (request, status) in [
        (
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
            400,
        ),
        (
            "POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab",
            400,
        ),
        ("POST / HTTP/1.1\r\nContent-Length: +1\r\n\r\na", 400),
        ("POST / HTTP/1.1\r\nContent-Length: 1025\r\n\r\n", 413),
        ("GET / HTTP/1.1\r\nHost: a\r\n b\r\n\r\n", 400),
        ("GET / HTTP/1.1\r\nHost : a\r\n\r\n", 400),
        ("GET / HTTP/1.1\r\nHost: a\nX: b\r\n\r\n", 400),
        ("GET http://a/ HTTP/1.1\r\nHost: a\r\n\r\n", 400),
        ("GET / HTTP/2.0\r\nHost: a\r\n\r\n", 505),
    ] {
        assert_eq!(
            read(request).await.unwrap_err(),
            Rejection::Status(status),
            "{request:?}"
        );
    }
}

#[tokio::test]
async fn an_endless_head_is_cut_off() {
    let request = format!("GET / HTTP/1.1\r\nX: {}", "a".repeat(20_000));
    assert_eq!(read(&request).await.unwrap_err(), Rejection::Status(431));
}
