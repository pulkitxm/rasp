use std::io;
use std::sync::mpsc::{RecvTimeoutError, sync_channel};
use std::thread::Builder;

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::time::Duration;
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Error};

pub(crate) fn agent(config: Config) -> Agent {
    Agent::with_parts(config, DefaultConnector::new(), InTime)
}

#[derive(Debug)]
pub(crate) struct InTime;

impl Resolver for InTime {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let patient = NextTimeout {
            after: Duration::NotHappening,
            ..timeout
        };
        if timeout.after.is_not_happening() {
            return DefaultResolver::default().resolve(uri, config, patient);
        }
        let (answer, answered) = sync_channel(1);
        let (its_uri, its_config) = (uri.clone(), config.clone());
        let started = Builder::new().spawn(move || {
            let found = DefaultResolver::default().resolve(&its_uri, &its_config, patient);
            drop(answer.send(found));
        });
        let Ok(thread) = started else {
            return DefaultResolver::default().resolve(uri, config, patient);
        };
        match answered.recv_timeout(*timeout.after) {
            Ok(found) => {
                drop(thread.join());
                found
            }
            Err(RecvTimeoutError::Timeout) => Err(Error::Timeout(timeout.reason)),
            Err(RecvTimeoutError::Disconnected) => {
                Err(io::Error::other("the lookup of the host ended without an answer").into())
            }
        }
    }
}
