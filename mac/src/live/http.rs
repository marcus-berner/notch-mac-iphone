//! One plain https GET or POST. No redirects, 15 s limits.
use crate::sys::{Result, no};
use std::io::Read;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const LIMIT: Duration = Duration::from_secs(15); // for each part
const MOST: u64 = 4 << 20; // no answer we want is bigger

pub struct Reply {
    pub status: u32,
    pub retry_after: Option<u64>,
    pub body: Vec<u8>,
}

/// `headers` is empty or "Name: value" lines.
pub fn get(host: &str, path: &str, headers: &str) -> Result<Reply> {
    ask(host, path, headers, None)
}
pub fn post(host: &str, path: &str, headers: &str, body: &[u8]) -> Result<Reply> {
    ask(host, path, headers, Some(body))
}

fn ask(host: &str, path: &str, headers: &str, send: Option<&[u8]>) -> Result<Reply> {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let web: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(0) // a login must never follow a redirect to somewhere else
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .user_agent("notch")
        .timeout_resolve(Some(LIMIT))
        .timeout_connect(Some(LIMIT))
        .timeout_send_request(Some(LIMIT))
        .timeout_send_body(Some(LIMIT))
        .timeout_recv_response(Some(LIMIT))
        .timeout_recv_body(Some(LIMIT))
        .build()
        .into();
    let url = format!("https://{host}{path}");
    let lines = headers.lines().filter_map(|l| l.split_once(':')).map(|(n, v)| (n.trim(), v.trim()));
    let got = match send {
        None => lines.fold(web.get(&url), |r, (n, v)| r.header(n, v)).call(),
        Some(b) => lines.fold(web.post(&url), |r, (n, v)| r.header(n, v)).send(b),
    };
    let mut r = got.map_err(no)?;
    let status = r.status().as_u16().into();
    let retry_after = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.trim().parse().ok());
    let mut body = Vec::new();
    r.body_mut().as_reader().take(MOST).read_to_end(&mut body)?;
    Ok(Reply { status, retry_after, body })
}
