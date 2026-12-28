//! Adressen verbessern, bevor sie geladen werden: Tracking-Anhängsel weg, HTTPS statt HTTP.

use std::net::IpAddr;

use percent_encoding::percent_decode_str;
use url::{Host, Url};

/// Anhängsel, die nur der Wiedererkennung dienen. Grundlage: Gunwale (MIT), siehe LIESMICH.
const TRACKING: &[&str] = &[
    "fbclid", "gclid", "gbraid", "wbraid", "dclid", "msclkid", "mc_cid", "mc_eid", "igshid", "igsh",
    "_hsenc", "_hsmi", "yclid", "twclid", "ttclid", "mkt_tok", "oly_enc_id", "oly_anon_id", "vero_id",
    "vero_conv", "s_cid", "wickedid", "epik", "sc_cid", "_openstat", "rb_clickid", "guccounter",
    "guce_referrer", "guce_referrer_sig",
];

fn is_tracking(key: &str, host: &str) -> bool {
    let key = percent_decode_str(key).decode_utf8_lossy().to_ascii_lowercase();
    // "si" ist nur in geteilten Links dieser Seiten ein Kennzeichen, anderswo kann es alles sein.
    let shared = ["youtube.com", "youtu.be", "spotify.com"].iter().any(|h| host.ends_with(h));
    key.starts_with("utm_") || TRACKING.contains(&key.as_str()) || (key == "si" && shared)
}

/// Die Adresse ohne Tracking-Anhängsel; `None`, wenn es nichts zu entfernen gibt.
pub fn without_tracking(url: &str) -> Option<String> {
    let mut parsed = Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    let host = parsed.host_str()?.to_string();
    let query = parsed.query()?.to_string();
    let kept: Vec<_> = query
        .split('&')
        .filter(|part| !is_tracking(part.split('=').next().unwrap_or(""), &host))
        .collect();
    if kept.len() == query.split('&').count() {
        return None;
    }
    parsed.set_query((!kept.is_empty()).then(|| kept.join("&")).as_deref());
    Some(parsed.into())
}

/// Dieselbe Adresse über HTTPS; `None` bei Geräten im eigenen Netz und eigenen Ports.
pub fn with_https(url: &str) -> Option<String> {
    let mut parsed = Url::parse(url).ok().filter(|u| u.scheme() == "http" && u.port().is_none())?;
    let public = match parsed.host()? {
        Host::Domain(d) => {
            d.contains('.') && ![".local", ".localhost", ".test", ".lan", ".home", ".internal", ".box"]
                .iter()
                .any(|end| d.ends_with(end))
        }
        Host::Ipv4(ip) => is_public(ip.into()),
        Host::Ipv6(ip) => is_public(ip.into()),
    };
    if !public {
        return None;
    }
    parsed.set_scheme("https").ok()?;
    Some(parsed.into())
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => !(ip.is_private() || ip.is_loopback() || ip.is_link_local()),
        IpAddr::V6(ip) => !(ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_only_tracking() {
        let clean = |u| without_tracking(u);
        assert_eq!(
            clean("https://a.de/x?id=4&utm_source=n&UTM_Medium=s&fbclid=1&q=a%20b#c").as_deref(),
            Some("https://a.de/x?id=4&q=a%20b#c")
        );
        assert_eq!(clean("https://a.de/?gclid=1").as_deref(), Some("https://a.de/"));
        assert_eq!(clean("https://youtu.be/abc?si=xyz&t=5").as_deref(), Some("https://youtu.be/abc?t=5"));
        for same in ["https://a.de/?si=1&ref=2", "https://a.de/?", "https://a.de/", "ftp://a.de/?fbclid=1"] {
            assert_eq!(clean(same), None, "{same}");
        }
    }

    #[test]
    fn upgrades_only_public_sites() {
        assert_eq!(with_https("http://a.de/x?y=1").as_deref(), Some("https://a.de/x?y=1"));
        for same in [
            "https://a.de/", "http://a.de:8080/", "http://localhost/", "http://192.168.1.1/", "http://fritz.box/",
            "http://nas/", "http://transit.localhost/home", "http://[::1]/",
        ] {
            assert_eq!(with_https(same), None, "{same}");
        }
    }
}
