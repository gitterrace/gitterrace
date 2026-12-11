//! The owner proof over a real loopback listener: what a tokenless local client can learn from
//! the challenge never opens a write, and the launch flow of the owner still does.

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// What the client of the test got back.
struct Answer {
    status: u16,
    head: String,
    body: String,
}

/// One request on a fresh connection. `extra` are the headers after `Host`.
async fn request(
    addr: std::net::SocketAddr,
    method: &str,
    uri: &str,
    extra: &[(&str, &str)],
    body: &str,
) -> Answer {
    let mut s = TcpStream::connect(addr).await.expect("connect");
    let lines: Vec<String> = extra.iter().map(|(k, v)| format!("{k}: {v}")).collect();
    let headers = lines.iter().fold(String::new(), |acc, l| acc + l + "\r\n");
    let text = format!(
        "{method} {uri} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n{headers}\
Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(text.as_bytes()).await.expect("write");
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).await.expect("read");
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.get(9..12).and_then(|c| c.parse().ok()).unwrap_or(0);
    Answer { status, head: head.to_owned(), body: body.to_owned() }
}

/// The value of a JSON string field, `""` when absent.
fn field(json: &str, key: &str) -> String {
    json.split(&format!("\"{key}\":\""))
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap_or("")
        .into()
}

fn config_with_everything() -> gitterrace_config::Config {
    let on = gitterrace_config::Feature::ALL.map(|f| [f.key(), " = true\n"].concat()).concat();
    gitterrace_config::parse(&format!("[features]\n{on}")).expect("parse").config
}

/// The headers a forging local client sets: every one a non-browser may choose freely.
fn forged(addr: std::net::SocketAddr, cookie: &str) -> Vec<(&'static str, String)> {
    vec![
        ("Sec-Fetch-Site", "same-origin".into()),
        ("Origin", format!("http://{addr}")),
        ("Content-Type", "application/json".into()),
        ("Cookie", cookie.into()),
    ]
}

/// Class: nothing a client without the secret file can fetch opens a write. The challenge
/// answers any nonce, so the answers to "session" and "cookie-name" (the values the old
/// derivation made of them) and to every other nonce are tried as cookie name and value, on
/// every write route, over a real listener. A second defect it catches: a write route that
/// forgets the owner check, since each of them is driven here without the cookie.
#[tokio::test(flavor = "multi_thread")]
async fn challenge_answers_open_no_write_and_the_launch_flow_still_does() {
    let tmp = tempfile::tempdir().expect("tmp");
    let root = tmp.path().canonicalize().expect("canon");
    let repo = gitterrace_testkit::Fixture::init(&root.join("r"))
        .write("a.txt", "a\n")
        .commit("feat: one")
        .path()
        .to_owned();
    let settings = root.join("settings");
    std::fs::create_dir_all(&settings).expect("dir");
    std::fs::write(settings.join("config.toml"), "").expect("w");
    let actions = tempfile::tempdir().expect("tmp");
    let body = "version = 1\n[[action]]\nid = \"echo\"\nlabel = \"Echo\"\n\
        kinds = [\"line\", \"commit\", \"page\", \"file\"]\nshell = true\n\
        command = \"echo hi\"\ntimeout = \"5s\"\n";
    std::fs::write(actions.path().join("actions.toml"), body).expect("write");
    let state = root.join("state");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let watched = crate::Watched {
        file: settings.join("config.toml"),
        load: Box::new(|| Ok(config_with_everything())),
    };
    let serving = crate::serve_on(
        listener,
        vec![repo],
        Some(actions.path().join("actions.toml")),
        config_with_everything(),
        Some(watched),
        Some(state.clone()),
        &[],
    );
    tokio::spawn(async move { drop(serving.await) });
    let port = addr.port();
    gitterrace_testkit::wait::until("the owner secret is published", || async {
        crate::add_token(&state, port).is_ok()
    })
    .await;

    // The attacker holds no file: only what the challenge route says.
    let mut answers = Vec::new();
    for nonce in ["session", "cookie-name", "challenge", "gt-owner-", "x", "0123456789abcdef"] {
        let got = request(addr, "GET", &format!("/_repos?nonce={nonce}"), &[], "").await;
        assert_eq!(got.status, 200, "the challenge answers {nonce:?}: {}", got.head);
        answers.push(field(&got.body, "proof"));
    }
    assert!(answers.iter().all(|a| a.len() == 64), "{answers:?}");
    let writes: [(&str, &str, &str); 6] = [
        ("PUT", "/_settings/file", r#"{"f":"actions","text":"","stamp":"none"}"#),
        ("POST", crate::actions::RUN_PATH, r#"{"action":"echo","kind":"page"}"#),
        ("POST", "/r/r/_checkpoint", r#"{"scope":"all"}"#),
        ("POST", "/r/r/_viewed", r#"{"path":"a.txt","patch":"p","viewed":true}"#),
        ("POST", "/r/r/_findings", r#"{"note":"x"}"#),
        ("DELETE", "/r/r/_findings", r#"{"id":"x"}"#),
    ];
    // Every pairing of an answer as cookie name part and as cookie value.
    for name in &answers {
        for value in &answers {
            let cookie = format!("gt-owner-{}={value}", &name[..8]);
            for (m, uri, body) in writes {
                let h = forged(addr, &cookie);
                let h: Vec<_> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
                let got = request(addr, m, uri, &h, body).await;
                assert_eq!(got.status, 403, "{m} {uri} with {cookie}: {}", got.body);
            }
        }
    }
    let after = std::fs::read_to_string(settings.join("config.toml")).expect("r");
    assert_eq!(after, "", "a forged request wrote the config");

    // The owner reads the secret file, asks for a ticket, redeems it and writes.
    let secret = crate::add_token(&state, port).expect("secret");
    let ticket =
        request(addr, "POST", "/_launch", &[(crate::add::TOKEN_HEADER, &secret)], "").await;
    assert_eq!(ticket.status, 200, "{}", ticket.body);
    let link = format!("/_launch?t={}&to=/", field(&ticket.body, "ticket"));
    let redeemed = request(addr, "GET", &link, &[], "").await;
    assert_eq!(redeemed.status, 303, "{}", redeemed.head);
    let cookie = redeemed
        .head
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: "))
        .and_then(|v| v.split(';').next())
        .expect("the owner cookie")
        .to_owned();
    let h = forged(addr, &cookie);
    let h: Vec<_> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let ok = request(addr, "POST", "/r/r/_checkpoint", &h, r#"{"scope":"all"}"#).await;
    assert_eq!(ok.status, 200, "the owner's write: {}", ok.body);
    let again = request(addr, "GET", &link, &[], "").await;
    assert_eq!(again.status, 403, "a ticket works once");
}

/// The recovery for a browser opened without a launch link: it asks, the code appears only in
/// the terminal of the server, and typing it in the same-origin page gives the cookie. Nothing
/// a foreign page, a wrong guess or a replay does gives one.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_without_the_cookie_signs_in_with_the_code_from_the_terminal() {
    let tmp = tempfile::tempdir().expect("tmp");
    let root = tmp.path().canonicalize().expect("canon");
    let repo = gitterrace_testkit::Fixture::init(&root.join("r"))
        .write("a.txt", "a\n")
        .commit("feat: one")
        .path()
        .to_owned();
    let state = root.join("state");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let serving = crate::serve_on(
        listener,
        vec![repo],
        None,
        config_with_everything(),
        None,
        Some(state.clone()),
        &[],
    );
    tokio::spawn(async move { drop(serving.await) });
    let port = addr.port();
    gitterrace_testkit::wait::until("the owner secret is published", || async {
        crate::add_token(&state, port).is_ok()
    })
    .await;
    let secret = crate::add_token(&state, port).expect("secret");
    let origin = format!("http://{addr}");
    let same = [("Sec-Fetch-Site", "same-origin"), ("Origin", origin.as_str())];
    let json = [("Content-Type", "application/json")];
    let both = |extra: &[(&'static str, &'static str)]| [&same[..], &json[..], extra].concat();

    let status = request(addr, "GET", "/_owner", &[], "").await;
    assert_eq!(status.status, 200, "{}", status.head);
    assert!(status.body.contains("\"owner\":false"), "{}", status.body);
    assert!(status.head.to_lowercase().contains("no-store"), "{}", status.head);

    // A page of another site, or a client that is no browser page, gets no code sent.
    for h in [
        vec![("Sec-Fetch-Site", "cross-site"), ("Origin", "http://evil.example")],
        vec![("Origin", origin.as_str())],
        vec![("Sec-Fetch-Site", "same-origin"), ("Origin", "http://evil.example")],
    ] {
        let got = request(addr, "POST", "/_owner/pair", &h, "").await;
        assert_eq!(got.status, 403, "{}", got.head);
    }
    assert_eq!(crate::owner::announced(&secret), None, "a refused ask printed a code");

    let ask = request(addr, "POST", "/_owner/pair", &both(&[]), "").await;
    assert_eq!(ask.status, 202, "{}", ask.head);
    let code = crate::owner::announced(&secret).expect("the terminal got a code");
    assert!(!ask.head.contains(&code) && !ask.body.contains(&code), "the reply holds the code");
    let again = request(addr, "POST", "/_owner/pair", &both(&[]), "").await;
    assert_eq!(again.status, 429, "asking again at once: {}", again.head);

    let body = format!(r#"{{"code":"{code}"}}"#);
    let foreign = [("Sec-Fetch-Site", "cross-site"), ("Origin", "http://evil.example")];
    let foreign = [&foreign[..], &json[..]].concat();
    let got = request(addr, "POST", "/_owner/pair/redeem", &foreign, &body).await;
    assert_eq!(got.status, 403, "a foreign page with the right code: {}", got.head);
    assert!(!got.head.to_lowercase().contains("set-cookie"), "{}", got.head);
    let sent = both(&[]);
    // A body far longer than any spelling of a code is refused unread and spends no try.
    let long = format!(r#"{{"code":"{}"}}"#, "A".repeat(4096));
    for _ in 0..8 {
        let got = request(addr, "POST", "/_owner/pair/redeem", &sent, &long).await;
        assert_eq!(got.status, 400, "{}", got.head);
    }
    let wrong =
        request(addr, "POST", "/_owner/pair/redeem", &sent, r#"{"code":"AAAAAAAAAAAA"}"#).await;
    assert_eq!(wrong.status, 403, "{}", wrong.head);
    assert!(!wrong.head.to_lowercase().contains("set-cookie"), "{}", wrong.head);

    let ok = request(addr, "POST", "/_owner/pair/redeem", &both(&[]), &body).await;
    assert_eq!(ok.status, 204, "{}", ok.head);
    let cookie =
        ok.head.lines().find_map(|l| l.strip_prefix("set-cookie: ")).expect("the owner cookie");
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"), "{cookie}");
    let pair = cookie.split(';').next().expect("pair").to_owned();
    let h = forged(addr, &pair);
    let h: Vec<_> = h.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let now = request(addr, "GET", "/_owner", &h, "").await;
    assert!(now.body.contains("\"owner\":true"), "{}", now.body);
    let write = request(addr, "POST", "/r/r/_checkpoint", &h, r#"{"scope":"all"}"#).await;
    assert_eq!(write.status, 200, "the signed-in write: {}", write.body);
    let replay = request(addr, "POST", "/_owner/pair/redeem", &both(&[]), &body).await;
    assert_eq!(replay.status, 403, "a code works once: {}", replay.head);
}
