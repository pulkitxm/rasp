use std::collections::HashSet;
use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::time::Duration;

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;
use ureq::{Error, Timeout};
use url::Url;

use crate::filter;

const PATIENCE: Duration = Duration::from_secs(5);
pub(crate) const PRIVATE: &str = "a redirect leads to a private address that no setting names";

#[derive(Clone)]
pub(crate) struct Guard {
    pub(crate) inner: Arc<dyn Resolver>,
    pub(crate) named: Arc<HashSet<String>>,
}

impl Guard {
    pub(crate) fn leads_a_proxy_inside(&self, uri: &Uri, config: &Config) -> bool {
        if config.proxy().is_none() || self.named.contains(uri.host().unwrap_or_default()) {
            return false;
        }
        let patience = NextTimeout {
            after: PATIENCE.into(),
            reason: Timeout::Resolve,
            ..NextTimeout::default()
        };
        let found = self.inner.resolve(uri, config, patience);
        found.is_ok_and(|found| !found.is_empty() && found.iter().all(|one| is_near(one.ip())))
    }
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

fn inner_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let [first, second, third, .., high, low] = ip.segments();
    let of = |high: u16, low: u16| Some(Ipv4Addr::from(u32::from(high) << 16 | u32::from(low)));
    match (first, second) {
        (0x64, 0xff9b) => of(high, low),
        (0x2002, _) => of(second, third),
        _ => ip.to_ipv4_mapped(),
    }
}

fn is_near_v6(ip: Ipv6Addr) -> bool {
    inner_v4(ip).map_or_else(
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
            "64:ff9b::a9fe:a9fe",
            "2002:7f00:1::",
        ] {
            assert!(is_near(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "1.1.1.1",
            "100.128.0.1",
            "172.32.0.1",
            "2606:4700::1111",
            "64:ff9b::101:101",
        ] {
            assert!(!is_near(ip.parse().unwrap()), "{ip}");
        }
    }

    #[derive(Debug)]
    struct Fixed(&'static [[u8; 4]]);

    impl Resolver for Fixed {
        fn resolve(
            &self,
            _: &Uri,
            _: &Config,
            _: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, Error> {
            let mut found = self.empty();
            for ip in self.0 {
                found.push((*ip, 80).into());
            }
            if self.0.is_empty() {
                Err(Error::HostNotFound)
            } else {
                Ok(found)
            }
        }
    }

    #[test]
    fn a_proxy_is_not_sent_to_a_private_name() {
        let proxy = ureq::Proxy::new("http://127.0.0.1:3128").unwrap();
        let config = |proxy| ureq::Agent::config_builder().proxy(proxy).build();
        let leads = |found, host: &str, proxy| {
            let guard = Guard {
                inner: Arc::new(Fixed(found)),
                named: Arc::new(HashSet::from(["named.corp".to_owned()])),
            };
            let uri = Uri::try_from(format!("http://{host}/x")).unwrap();
            guard.leads_a_proxy_inside(&uri, &config(proxy))
        };
        let inside: &[[u8; 4]] = &[[10, 0, 0, 1], [127, 0, 0, 1]];
        assert!(leads(inside, "wiki.corp", Some(proxy.clone())));
        assert!(!leads(inside, "named.corp", Some(proxy.clone())));
        assert!(!leads(inside, "wiki.corp", None));
        let mixed: &[[u8; 4]] = &[[10, 0, 0, 1], [1, 1, 1, 1]];
        assert!(!leads(mixed, "a.dev", Some(proxy.clone())));
        assert!(!leads(&[], "unknown.dev", Some(proxy)));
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
