//! Proof that a write comes from the person running the server, not from another user of the
//! machine. Loopback is shared: any local user can fetch any page, so no page may hold a secret
//! and no header a client sets itself can count as proof.
//!
//! The secret is the per-process token in the 0600 file the add route already uses. A browser
//! gets proof by a launch link: `git terrace` reads the file, asks the server for a one-time
//! ticket (`POST /_launch`, secret in a header, no browser markers) and opens
//! `/_launch?t=TICKET`. Redeeming it sets an `HttpOnly`, `SameSite=Strict` cookie holding a hash of
//! the secret. Every write and the settings page demand that cookie, besides the same-origin
//! checks that stop other sites. A ticket works once and dies after a minute, so a copy that
//! reaches a process list or a history is no use later.
//!
//! A browser opened without that link (the plain address) can recover in place. The page asks
//! the server for a pairing code (`POST /_owner/pair`), the server prints the code to its own
//! terminal and never returns it, and the page takes it back typed in (`POST
//! /_owner/pair/redeem`). Only the person who can read that terminal learns it. A code is
//! single-use, lives five minutes, dies after five wrong guesses and is asked for at most once
//! in twenty seconds, so another user of the machine, who can call both routes, gets no
//! better than a few guesses in 2^60 per minute. Both routes demand same-origin fetch
//! metadata and `Origin`, and the global guard demands a known `Host`, so another site and a
//! rebound name get nothing.

use std::io::IsTerminal as _;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use gitterrace_actions::Token;

/// How long a ticket opens the launch link.
const TICKET_TTL: Duration = Duration::from_secs(60);
/// Unredeemed tickets kept: the oldest goes first, so a flood cannot grow memory. Not
/// configurable: one launch needs one ticket, and the bound only caps a flood.
const MAX_TICKETS: usize = 16;
/// Symbols of a pairing code, each one of 32: 60 bits, drawn uniformly. The rate bounds below
/// already make guessing hopeless at fewer bits; the margin is for a bound that a later change
/// loosens and for a code read off a shared screen in part.
const CODE_LEN: usize = 12;
/// Symbols per group when the code is shown, so it is read and typed in three short pieces.
const CODE_GROUP: usize = 4;
/// How long a pairing code can be typed in.
const CODE_TTL: Duration = Duration::from_secs(300);
/// Wrong guesses a code survives. With `ASK_GAP` this bounds a guesser to a few tries a minute.
const PAIR_TRIES: u8 = 5;
/// The least time between two codes, so a local client cannot flood the owner's terminal.
const ASK_GAP: Duration = Duration::from_secs(20);

/// The symbols of a code: Crockford's base32, digits and capitals without `I`, `L`, `O`, `U`.
/// A fixed alphabet of exactly 32 lets one random byte give one uniform symbol (32 divides 256),
/// and the reading rules in `typed_code` forgive the letters a person mistakes for digits.
const CODE_SYMBOLS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A fresh code from the system generator, one byte per symbol. `None` when the generator fails.
fn new_code() -> Option<String> {
    let mut raw = [0u8; CODE_LEN];
    getrandom::fill(&mut raw).ok()?;
    Some(raw.iter().map(|b| code_symbol(*b)).collect())
}

/// The symbol for a uniform byte: its low five bits, so each symbol takes exactly 8 of the 256
/// byte values and none is favoured. No rejection loop, so no time or bias depends on the draw.
fn code_symbol(b: u8) -> char {
    char::from(CODE_SYMBOLS[usize::from(b & 0x1f)])
}

/// The code as shown: groups of `CODE_GROUP` joined by `-`.
fn grouped(code: &str) -> String {
    let mut out = String::with_capacity(code.len() + code.len() / CODE_GROUP);
    for (i, c) in code.chars().enumerate() {
        if i > 0 && i.is_multiple_of(CODE_GROUP) {
            out.push('-');
        }
        out.push(c);
    }
    out
}

/// What a person typed, read as a code: case, spaces and dashes do not count, and the letters
/// Crockford reads as digits (`O` as `0`, `I` and `L` as `1`) are read so.
fn typed_code(offered: &str) -> String {
    offered
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect()
}

/// Equality that takes the same time wherever the first difference is.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// What the tests saw announced: the secret of the server, the code, and whether the pairing
/// lock was free while it was written.
#[cfg(test)]
static ANNOUNCED: Mutex<Vec<(String, String, bool)>> = Mutex::new(Vec::new());

/// The code announced for the server holding `secret`, for the tests.
#[cfg(test)]
pub(crate) fn announced(secret: &str) -> Option<String> {
    let g = ANNOUNCED.lock().unwrap_or_else(PoisonError::into_inner);
    g.iter().rev().find(|(s, ..)| s == secret).map(|(_, c, _)| c.clone())
}

/// The servers that pointed their log to launch instead of printing a code, for the tests.
#[cfg(test)]
static POINTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// How often the server holding `secret` pointed its log to launch.
#[cfg(test)]
fn pointed(secret: &str) -> usize {
    POINTED.lock().unwrap_or_else(PoisonError::into_inner).iter().filter(|s| *s == secret).count()
}

/// Whether the last code announced for `secret` was written with the pairing lock free.
#[cfg(test)]
fn announced_unlocked(secret: &str) -> Option<bool> {
    let g = ANNOUNCED.lock().unwrap_or_else(PoisonError::into_inner);
    g.iter().rev().find(|(s, ..)| s == secret).map(|(.., free)| *free)
}

/// The answer to a request for a pairing code. The code itself never leaves the server.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Sent,
    /// No randomness: nothing was minted.
    Failed,
    /// Too soon after the last code: seconds to wait.
    Wait(u64),
    /// The server has no terminal to print a code to: the way in is `git terrace launch`.
    NoTerminal,
}

/// Who reads the stderr of the server, and so whether a sign-in code may go there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Terminal {
    /// A terminal: the person who started the server reads it, now, and nobody later.
    Attended,
    /// Anything else: journald (readable by the `adm` and `systemd-journal` groups), the
    /// launchd log file, a pipe or a redirect. It is kept, and maybe read by others.
    Detached,
}

impl Terminal {
    /// The terminal of this process. `TEST_SIGNIN_ANY_STDERR` set counts any stderr as a
    /// terminal, for the browser harness, which reads the server through a pipe: whoever sets
    /// it already owns that stderr, so it opens nothing to anyone else. The unit tests always
    /// get `Attended`, so the wire tests see codes whatever runs them.
    pub(crate) fn of_stderr() -> Self {
        if cfg!(test)
            || std::io::stderr().is_terminal()
            || std::env::var_os("TEST_SIGNIN_ANY_STDERR").is_some()
        {
            Self::Attended
        } else {
            Self::Detached
        }
    }
}

pub(crate) struct Owner {
    token: Arc<Token>,
    terminal: Terminal,
    tickets: Mutex<Vec<(Token, Instant)>>,
    pairing: Mutex<Pairing>,
}

struct Pairing {
    /// The live code, when it was minted and how many guesses it has taken.
    code: Option<(String, Instant, u8)>,
    asked: Option<Instant>,
}

#[cfg(test)]
thread_local! {
    /// The cookie of the last owner built on this thread, for the tests to send.
    static LAST_COOKIE: std::cell::RefCell<String> =
        const { std::cell::RefCell::new(String::new()) };
}

/// The cookie pair (`name=value`) the last server built on this thread accepts.
#[cfg(test)]
pub(crate) fn test_cookie() -> String {
    LAST_COOKIE.with(|c| c.borrow().clone())
}

impl Owner {
    pub(crate) const fn new(token: Arc<Token>, terminal: Terminal) -> Self {
        Self {
            token,
            terminal,
            tickets: Mutex::new(Vec::new()),
            pairing: Mutex::new(Pairing { code: None, asked: None }),
        }
    }

    /// Makes `test_cookie` answer for this owner.
    #[cfg(test)]
    pub(crate) fn remember_for_tests(&self) {
        LAST_COOKIE.with(|c| *c.borrow_mut() = self.cookie());
    }

    /// The cookie pair a launched browser holds.
    pub(crate) fn cookie(&self) -> String {
        format!("{}={}", self.token.cookie_name(), self.token.session())
    }

    /// Whether the request carries the owner cookie.
    pub(crate) fn proven(&self, h: &HeaderMap) -> bool {
        let name = self.token.cookie_name();
        h.get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|kv| kv.trim().strip_prefix(&name)?.strip_prefix('='))
            .any(|v| self.token.verify_session(v))
    }

    /// A person asked to sign in: mints a pairing code, replacing any earlier one, and tells
    /// the terminal of the server. The code goes nowhere else.
    ///
    /// A server whose stderr is no terminal mints nothing: it answers `NoTerminal` and logs,
    /// at most once per `ASK_GAP`, that the way in is `git terrace launch`.
    pub(crate) fn ask(&self, now: Instant) -> Asked {
        let mut g = self.pairing.lock().unwrap_or_else(PoisonError::into_inner);
        if self.terminal == Terminal::Detached {
            let quiet = g.asked.is_some_and(|at| now.saturating_duration_since(at) < ASK_GAP);
            if !quiet {
                g.asked = Some(now);
            }
            drop(g);
            if !quiet {
                self.point_to_launch();
            }
            return Asked::NoTerminal;
        }
        if let Some(at) = g.asked {
            let since = now.saturating_duration_since(at);
            if since < ASK_GAP {
                return Asked::Wait((ASK_GAP - since).as_secs() + 1);
            }
        }
        let Some(code) = new_code() else { return Asked::Failed };
        g.code = Some((code.clone(), now, 0));
        g.asked = Some(now);
        drop(g);
        self.announce(&code);
        Asked::Sent
    }

    /// Tells the person at the terminal of the server. Stderr, because stdout may carry output
    /// of a command. A log keeps the line for good, which is harmless once the code is spent or
    /// five minutes old.
    ///
    /// Called with the pairing lock released: a write to stderr can block (a full pipe, a
    /// stopped terminal, a slow log), and holding the lock through it would stall every later
    /// ask and pair and the worker thread they run on. The code is live a moment before it is
    /// printed, which gives nobody anything.
    #[cfg_attr(
        not(test),
        expect(clippy::unused_self, reason = "the test build records the server and its lock")
    )]
    fn announce(&self, code: &str) {
        #[cfg(test)]
        ANNOUNCED.lock().unwrap_or_else(PoisonError::into_inner).push((
            self.token.as_str().to_owned(),
            code.to_owned(),
            self.pairing.try_lock().is_ok(),
        ));
        #[cfg(not(test))]
        {
            use std::io::Write as _;
            let line = format!(
                "gitterrace: sign-in code {} (one use, five minutes). Type it into the browser \
                 page that asked, nowhere else.\n",
                grouped(code)
            );
            std::io::stderr().write_all(line.as_bytes()).ok();
        }
    }

    /// Tells the log of a server without a terminal that a browser asked, and the way in that
    /// needs no code. Never a code: whoever reads this log may not be the owner.
    #[cfg_attr(
        not(test),
        expect(clippy::unused_self, reason = "the test build records which server logged")
    )]
    fn point_to_launch(&self) {
        #[cfg(test)]
        POINTED.lock().unwrap_or_else(PoisonError::into_inner).push(self.token.as_str().to_owned());
        #[cfg(not(test))]
        {
            use std::io::Write as _;
            let line = "gitterrace: a browser asked for a sign-in code. This server runs without \
                        a terminal (as a service), so it prints none. Run `git terrace launch` \
                        to open a tab that can save.\n";
            std::io::stderr().write_all(line.as_bytes()).ok();
        }
    }

    /// Spends `offered` against the pairing code: true once, for the live code. Every wrong
    /// guess counts, and the code dies with the last allowed one.
    pub(crate) fn pair(&self, offered: &str, now: Instant) -> bool {
        let mut g = self.pairing.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((code, at, tries)) = g.code.as_mut() else { return false };
        if now.saturating_duration_since(*at) >= CODE_TTL {
            g.code = None;
            return false;
        }
        let typed = typed_code(offered);
        if ct_eq(code.as_bytes(), typed.as_bytes()) {
            g.code = None;
            return true;
        }
        *tries += 1;
        if *tries >= PAIR_TRIES {
            g.code = None;
        }
        false
    }

    fn tickets(&self) -> std::sync::MutexGuard<'_, Vec<(Token, Instant)>> {
        let mut g = self.tickets.lock().unwrap_or_else(PoisonError::into_inner);
        g.retain(|(_, at)| at.elapsed() < TICKET_TTL);
        g
    }

    fn mint(&self) -> Option<String> {
        let t = Token::generate().ok()?;
        let out = t.as_str().to_owned();
        let mut g = self.tickets();
        if g.len() >= MAX_TICKETS {
            g.remove(0);
        }
        g.push((t, Instant::now()));
        Some(out)
    }

    /// Spends `offered`: true once for a live ticket.
    fn redeem(&self, offered: &str) -> bool {
        let mut g = self.tickets();
        let Some(i) = g.iter().position(|(t, _)| t.verify(offered)) else {
            return false;
        };
        g.remove(i);
        true
    }
}

/// Mounted only on a loopback bind, never public.
pub(crate) fn router(owner: Arc<Owner>) -> Router {
    Router::new()
        .route("/_launch", get(redeem).post(mint))
        .route("/_owner", get(status))
        .route("/_owner/pair", post(ask))
        .route("/_owner/pair/redeem", post(pair))
        .with_state(owner)
}

#[derive(serde::Deserialize)]
struct Launch {
    #[serde(default)]
    t: String,
    #[serde(default)]
    to: String,
}

/// A same-site path the launch may land on, `/` for anything else: never another host, never
/// a header break.
fn landing(to: &str) -> &str {
    let plain = to.bytes().all(|b| (0x20..0x7f).contains(&b) && b != b'\\');
    if to.starts_with('/') && !to.starts_with("//") && plain { to } else { "/" }
}

/// `GET /_launch?t=TICKET&to=/path`: spends the ticket, sets the owner cookie, lands on `to`.
async fn redeem(State(owner): State<Arc<Owner>>, Query(q): Query<Launch>) -> Response {
    if !owner.redeem(&q.t) {
        return (StatusCode::FORBIDDEN, "forbidden: launch link used or expired\n").into_response();
    }
    let cookie = format!("{}; Path=/; HttpOnly; SameSite=Strict", owner.cookie());
    let mut res = StatusCode::SEE_OTHER.into_response();
    let h = res.headers_mut();
    h.insert(
        header::LOCATION,
        HeaderValue::from_str(landing(&q.to)).unwrap_or_else(|_| HeaderValue::from_static("/")),
    );
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        h.insert(header::SET_COOKIE, v);
    }
    crate::guard::no_store(res)
}

/// `GET /_owner`: whether this request carries the owner cookie, so a page can say in place
/// that it is read-only. It says nothing a client does not already know about itself.
async fn status(State(owner): State<Arc<Owner>>, headers: HeaderMap) -> Response {
    let body = format!("{{\"owner\":{}}}", owner.proven(&headers));
    let res = ([(header::CONTENT_TYPE, "application/json")], body).into_response();
    crate::guard::no_store(res)
}

/// `POST /_owner/pair`: prints a sign-in code to the terminal of the server.
async fn ask(State(owner): State<Arc<Owner>>, headers: HeaderMap) -> Response {
    if let Some(why) = crate::guard::same_origin_only(&headers) {
        return (StatusCode::FORBIDDEN, why).into_response();
    }
    let res = match owner.ask(Instant::now()) {
        Asked::Sent => (StatusCode::ACCEPTED, "{\"sent\":true}").into_response(),
        Asked::Wait(s) => {
            let mut r =
                (StatusCode::TOO_MANY_REQUESTS, "wait before asking again\n").into_response();
            if let Ok(v) = HeaderValue::from_str(&s.to_string()) {
                r.headers_mut().insert(header::RETRY_AFTER, v);
            }
            r
        }
        Asked::NoTerminal => {
            (StatusCode::CONFLICT, "no terminal: run `git terrace launch`\n").into_response()
        }
        Asked::Failed => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    crate::guard::no_store(res)
}

#[derive(serde::Deserialize)]
struct Code {
    code: String,
}

/// `POST /_owner/pair/redeem`: the typed code, for the cookie.
async fn pair(
    State(owner): State<Arc<Owner>>,
    headers: HeaderMap,
    Json(body): Json<Code>,
) -> Response {
    if let Some(why) = crate::guard::same_origin_only(&headers) {
        return (StatusCode::FORBIDDEN, why).into_response();
    }
    if !owner.pair(&body.code, Instant::now()) {
        let why = "forbidden: wrong, used or expired code, ask for a new one\n";
        return crate::guard::no_store((StatusCode::FORBIDDEN, why).into_response());
    }
    let cookie = format!("{}; Path=/; HttpOnly; SameSite=Strict", owner.cookie());
    let mut res = StatusCode::NO_CONTENT.into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    crate::guard::no_store(res)
}

#[derive(serde::Serialize)]
struct Ticket<'a> {
    ticket: &'a str,
}

/// `POST /_launch`: a ticket for the holder of the secret in the 0600 file. A browser cannot
/// ask: it cannot read the file, and any browser marker is refused as on the add route.
async fn mint(State(owner): State<Arc<Owner>>, headers: HeaderMap) -> Response {
    if let Some(why) = crate::add::refusal(&headers, &owner.token) {
        return (StatusCode::FORBIDDEN, why).into_response();
    }
    owner.mint().map_or_else(
        || StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        |t| crate::guard::no_store(axum::Json(Ticket { ticket: &t }).into_response()),
    )
}

#[cfg(test)]
mod tests {
    use super::{Owner, landing};
    use gitterrace_actions::Token;
    use std::sync::Arc;

    fn owner() -> Owner {
        Owner::new(Arc::new(Token::generate().expect("rng")), super::Terminal::Attended)
    }

    #[test]
    fn a_ticket_works_once() {
        let o = owner();
        let t = o.mint().expect("ticket");
        assert!(!o.redeem("nope"));
        assert!(o.redeem(&t));
        assert!(!o.redeem(&t), "spent");
    }

    #[test]
    fn unredeemed_tickets_are_bounded() {
        let o = owner();
        let first = o.mint().expect("ticket");
        for _ in 0..super::MAX_TICKETS {
            o.mint().expect("ticket");
        }
        assert!(!o.redeem(&first), "the oldest was dropped");
        assert!(o.tickets().len() <= super::MAX_TICKETS);
    }

    #[test]
    fn only_a_same_site_path_is_a_landing() {
        assert_eq!(landing("/r/x/log/HEAD?a=1"), "/r/x/log/HEAD?a=1");
        for bad in
            ["", "x", "//evil.example", "http://evil.example", "/a\\b", "/a\r\nSet-Cookie: x"]
        {
            assert_eq!(landing(bad), "/", "{bad:?}");
        }
    }

    #[test]
    fn the_cookie_proves_only_its_own_server() {
        let (a, b) = (owner(), owner());
        let mut h = axum::http::HeaderMap::new();
        h.insert("cookie", format!("x=1; {}; y=2", a.cookie()).parse().expect("v"));
        assert!(a.proven(&h));
        assert!(!b.proven(&h));
        assert!(!a.proven(&axum::http::HeaderMap::new()));
    }

    use super::Asked;
    use std::time::{Duration, Instant};

    fn owner_with_code() -> (Owner, String, Instant) {
        let o = owner();
        let now = Instant::now();
        assert_eq!(o.ask(now), Asked::Sent);
        let code = super::announced(o.token.as_str()).expect("the code reached the terminal");
        (o, code, now)
    }

    #[test]
    fn a_pairing_code_works_once_in_any_spelling() {
        let (o, code, now) = owner_with_code();
        assert_eq!(code.len(), super::CODE_LEN);
        assert!(!o.pair("", now));
        let spelled = format!(" {} ", super::grouped(&code).to_lowercase());
        assert!(o.pair(&spelled, now));
        assert!(!o.pair(&code, now), "spent");
    }

    #[test]
    fn a_pairing_code_dies_after_a_few_wrong_guesses() {
        let (o, code, now) = owner_with_code();
        for _ in 0..super::PAIR_TRIES {
            assert!(!o.pair("AAAAAAAAAAAA", now));
        }
        assert!(!o.pair(&code, now), "burned by the guesses");
    }

    #[test]
    fn a_pairing_code_expires() {
        let (o, code, now) = owner_with_code();
        assert!(!o.pair(&code, now + super::CODE_TTL + Duration::from_secs(1)));
    }

    #[test]
    fn codes_are_asked_for_at_a_bounded_rate() {
        let (o, first, now) = owner_with_code();
        assert!(matches!(o.ask(now + Duration::from_secs(1)), Asked::Wait(s) if s > 0));
        assert_eq!(o.ask(now + super::ASK_GAP), Asked::Sent);
        assert!(!o.pair(&first, now + super::ASK_GAP), "a new code replaces the old one");
    }

    #[test]
    fn a_pairing_code_holds_at_least_sixty_uniform_bits() {
        let symbols = super::CODE_SYMBOLS;
        let distinct: std::collections::BTreeSet<u8> = symbols.iter().copied().collect();
        assert_eq!(distinct.len(), symbols.len(), "no symbol twice");
        let bits = super::CODE_LEN as f64 * (symbols.len() as f64).log2();
        assert!(bits >= 60.0, "{bits} bits");
        // Every byte value maps to a symbol, and each symbol takes the same share of them.
        let mut hits = std::collections::BTreeMap::<char, usize>::new();
        for b in 0..=u8::MAX {
            *hits.entry(super::code_symbol(b)).or_default() += 1;
        }
        assert_eq!(hits.len(), symbols.len());
        assert!(hits.values().all(|n| *n == 256 / symbols.len()), "{hits:?}");
        let (_, code, _) = owner_with_code();
        assert_eq!(code.len(), super::CODE_LEN);
        assert!(code.bytes().all(|c| symbols.contains(&c)), "{code}");
    }

    #[test]
    fn the_code_is_written_with_the_pairing_lock_released() {
        let (o, _, _) = owner_with_code();
        assert_eq!(super::announced_unlocked(o.token.as_str()), Some(true));
    }

    #[test]
    fn a_server_without_a_terminal_prints_no_code_and_points_to_launch() {
        let o = Owner::new(Arc::new(Token::generate().expect("rng")), super::Terminal::Detached);
        let secret = o.token.as_str();
        let now = Instant::now();
        assert_eq!(o.ask(now), Asked::NoTerminal);
        assert_eq!(super::announced(secret), None, "a code reached a log");
        assert_eq!(super::pointed(secret), 1);
        assert_eq!(o.ask(now + Duration::from_secs(1)), Asked::NoTerminal);
        assert_eq!(super::pointed(secret), 1, "the log line is rate bound like a code");
        assert_eq!(o.ask(now + super::ASK_GAP), Asked::NoTerminal);
        assert_eq!(super::pointed(secret), 2);
        assert!(!o.pair("AAAAAAAAAAAA", now), "no code is live to guess");
        assert_eq!(super::announced(secret), None);
    }

    #[test]
    fn a_typed_code_forgives_case_dashes_and_lookalike_letters() {
        assert_eq!(super::typed_code(" 0il1-abcd-wxyz "), "0111ABCDWXYZ");
        assert_eq!(super::typed_code("o0O0"), "0000");
        assert_eq!(super::grouped("0123456789AB"), "0123-4567-89AB");
    }
}
