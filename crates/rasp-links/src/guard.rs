use std::collections::HashSet;
use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use ureq::Error;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;
use url::Url;

use crate::filter;

pub(crate) const PRIVATE: &str =
    "a redirect leads to a private address that no file of the project names";

pub(crate) struct Guard {
    pub(crate) inner: Arc<dyn Resolver>,
    pub(crate) named: HashSet<String>,
}

impl fmt::Debug for Guard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Guard").finish_non_exhaustive()
    }
}

fn is_shared(ip: Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();
    first == 0 || first == 100 && second & 0b1100_0000 == 64
}

fn is_near_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local() || is_shared(ip)
}

fn is_near_v6(ip: Ipv6Addr) -> bool {
    ip.to_ipv4_mapped().map_or_else(
        || {
            ip.is_loopback()
                || ip.is_unspecified()
                || filter::is_private(ip.into())
                || filter::is_link_local(ip.into())
        },
        is_near_v4,
    )
}

fn is_near(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_near_v4(ip),
        IpAddr::V6(ip) => is_near_v6(ip),
    }
}

pub(crate) fn is_refused(url: &Url, named: &HashSet<String>) -> bool {
    let host = url.host_str().unwrap_or_default();
    !named.contains(host)
        && (filter::ip(url).is_some_and(is_near)
            || host == "localhost"
            || host.ends_with(".localhost"))
}

impl Resolver for Guard {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let found = self.inner.resolve(uri, config, timeout)?;
        let host = uri.host().unwrap_or_default();
        let is_proxy = config.proxy().is_some_and(|proxy| proxy.host() == host);
        if is_proxy || self.named.contains(host) {
            return Ok(found);
        }
        let mut public = self.empty();
        for address in found.iter().filter(|address| !is_near(address.ip())) {
            public.push(*address);
        }
        if public.is_empty() {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, PRIVATE).into())
        } else {
            Ok(public)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_addresses_are_known() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "::",
            "fd00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(is_near(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "100.128.0.1", "172.32.0.1", "2606:4700::1111"] {
            assert!(!is_near(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn only_named_near_hosts_are_asked() {
        let named = HashSet::from(["127.0.0.1".to_owned()]);
        let refused = |url: &str| is_refused(&Url::parse(url).unwrap(), &named);
        assert!(!refused("http://127.0.0.1:3000/x"));
        assert!(!refused("https://a.dev"));
        assert!(refused("http://localhost/x"));
        assert!(refused("http://[::1]/x"));
        assert!(refused("http://169.254.169.254/latest"));
    }
}
