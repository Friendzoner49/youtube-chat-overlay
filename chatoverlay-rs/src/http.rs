//! Gọi mạng trong app. Cookie chỉ đi trong phần đầu của yêu cầu, không bao giờ nằm trên dòng lệnh.
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36";

/// Proxy của hệ thống: biến môi trường, rồi cài đặt mạng của Windows (VPN hay đặt ở đó).
fn proxy() -> Option<ureq::Proxy> {
    if let Some(p) = ureq::Proxy::try_from_env() { return Some(p); }
    #[cfg(windows)]
    {
        let k = "Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings";
        if crate::win::reg_dword(k, "ProxyEnable") == Some(1) {
            let s = crate::win::reg_get(k, "ProxyServer")?;
            let s = if s.contains('=') { s.split(';').find_map(|x| x.strip_prefix("https=")).or_else(|| s.split(';').find_map(|x| x.strip_prefix("http=")))?.to_string() } else { s };
            return ureq::Proxy::new(&if s.contains("://") { s } else { format!("http://{s}") }).ok();
        }
    }
    None
}
/// Không tự đi theo chuyển hướng: nơi gọi phải tự xét địa chỉ mới trước khi gửi cookie tới đó.
fn build(redirects: u32, total: Option<u64>) -> Agent {
    Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .proxy(proxy()).max_redirects(redirects).max_redirects_will_error(false).http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(20))).timeout_recv_response(Some(Duration::from_secs(40)))
        .timeout_global(total.map(Duration::from_secs)).user_agent(UA).max_idle_connections_per_host(16)
        .build().new_agent()
}
/// yêu cầu ngắn có cookie
pub fn api() -> Agent { build(0, Some(60)) }
/// ảnh avatar, emoji: nhiều tệp nhỏ, dùng lại kết nối
pub fn images() -> Agent { build(5, Some(15)) }
/// tải tệp lớn
pub fn files() -> Agent { build(5, None) }

pub fn get_bytes(url: &str, secs: u64) -> Result<Vec<u8>, String> {
    let mut r = build(8, Some(secs)).get(url).header("User-Agent", "ChatOverlay").call().map_err(|e| e.to_string())?;
    if !r.status().is_success() { return Err(format!("HTTP {}", r.status().as_u16())); }
    r.body_mut().with_config().limit(200 << 20).read_to_vec().map_err(|e| e.to_string())
}
