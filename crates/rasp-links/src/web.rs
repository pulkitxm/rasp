use std::collections::{BTreeMap, HashMap, VecDeque};
use std::num::NonZeroU32;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ureq::Agent;
use ureq::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::resolver::Resolver;
use ureq::unversioned::transport::DefaultConnector;
use url::{Position, Url};

use crate::exchange::{self, Ask, Failure, Fault, Reply};
use crate::fragments::{self, Targets};
use crate::guard::{self, Guard, PRIVATE};
use crate::logins::Logins;
use crate::quirks::{self, Repository};
use crate::settings::{Codes, Fragments, Settings, host_name, host_of};
use crate::{Skip, Why};

const LONGEST_TIMEOUT: Duration = Duration::from_hours(24);
const LONGEST_WAIT: Duration = Duration::from_mins(1);
const CONNECT: Duration = Duration::from_secs(10);
const STACK: usize = 1024 * 1024;
const MOST_REFUSALS: usize = 3;
const TURNS_PROGRAMS_AWAY: [u16; 2] = [403, 999];
const USUAL_ANSWER: Duration = Duration::from_secs(5);

pub struct Net {
    pub roots: RootCerts,
    pub resolver: Arc<dyn Resolver>,
    pub agent: String,
    pub token: Option<String>,
    pub api: String,
    pub patience: Duration,
    pub told: fn(String),
}

impl std::fmt::Debug for Net {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Net").finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy)]
struct Pace {
    together: usize,
    interval: Duration,
}

#[derive(Debug)]
pub(crate) struct Web {
    agent: Agent,
    guard: Guard,
    inside: Mutex<HashMap<String, bool>>,
    accept: Codes,
    takes_timeouts: bool,
    headers: HeaderMap,
    of_hosts: HashMap<String, HeaderMap>,
    paces: HashMap<String, Pace>,
    pace: Pace,
    together: usize,
    logins: Logins,
    method: Option<Method>,
    most_hops: usize,
    most_tries: u32,
    first_wait: Duration,
    needs_https: bool,
    fragments: Fragments,
    token: Option<String>,
    api: String,
    patience: Duration,
}

fn tls(net: &Net, settings: &Settings) -> TlsConfig {
    #[expect(
        deprecated,
        reason = "ring builds on every release target without extra toolchains"
    )]
    let mut provider = rustls::crypto::ring::default_provider();
    if settings.min_tls.as_deref() == Some("TLSv1_3") {
        provider
            .cipher_suites
            .retain(|suite| suite.version() == &rustls::version::TLS13);
    }
    TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(net.roots.clone())
        .disable_verification(settings.insecure == Some(true))
        .unversioned_rustls_crypto_provider(Arc::new(provider))
        .build()
}

impl Web {
    pub(crate) fn new(net: Net, settings: &Settings) -> Result<Self, String> {
        let timeout = Duration::from_secs(settings.timeout.unwrap_or(20)).min(LONGEST_TIMEOUT);
        let mut headers = exchange::headers(&settings.header)?;
        if let Some(agent) = &settings.user_agent {
            let agent = HeaderValue::from_bytes(agent.as_bytes())
                .map_err(|_| "`user_agent` holds a sign that no header can have".to_owned())?;
            _ = headers.insert(header::USER_AGENT, agent);
        }
        let config = Agent::config_builder()
            .tls_config(tls(&net, settings))
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(timeout))
            .timeout_connect(Some(timeout.min(CONNECT)))
            .user_agent(net.agent)
            .build();
        let mut named = settings.named_hosts();
        named.extend(host_of(&net.api));
        let guard = Guard {
            inner: net.resolver,
            named: Arc::new(named),
        };
        let pace = Pace {
            together: settings.host_concurrency.unwrap_or(4).max(1),
            interval: settings
                .host_request_interval
                .unwrap_or(Duration::from_millis(100)),
        };
        let mut paces = HashMap::new();
        let mut of_hosts = HashMap::new();
        for (name, host) in &settings.hosts {
            let name = host_name(name).unwrap_or_else(|| name.clone());
            _ = of_hosts.insert(name.clone(), exchange::headers(&host.headers)?);
            let own = Pace {
                together: host.concurrency.unwrap_or(pace.together).max(1),
                interval: host.request_interval.unwrap_or(pace.interval),
            };
            _ = paces.insert(name.clone(), own);
        }
        let method = settings.method.as_ref().map(|name| {
            Method::from_bytes(name.to_uppercase().as_bytes())
                .map_err(|_| format!("`method` is `{name}`, which is no HTTP method"))
        });
        let method = method.transpose()?;
        Ok(Self {
            agent: Agent::with_parts(config, DefaultConnector::new(), guard.clone()),
            guard,
            inside: Mutex::default(),
            accept: settings.accepted(),
            takes_timeouts: settings.accept_timeouts == Some(true),
            headers,
            of_hosts,
            paces,
            pace,
            together: settings.max_concurrency.unwrap_or(16).max(1),
            logins: Logins::new(settings.basic_auth.as_deref().unwrap_or_default())?,
            method,
            most_hops: settings.max_redirects.unwrap_or(10),
            most_tries: settings.max_retries.unwrap_or(2),
            first_wait: Duration::from_secs(settings.retry_wait_time.unwrap_or(1)),
            needs_https: settings.require_https == Some(true),
            fragments: settings.fragments(),
            token: settings.github_token.clone().or(net.token),
            api: net.api,
            patience: net.patience,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Page,
    Secure,
    Repository { is_whole: bool },
}

#[derive(Debug)]
struct Job {
    page: usize,
    stage: Stage,
    ask: Ask,
    start: Option<Url>,
    hops: usize,
    tries: u32,
    before: Option<Answer>,
}

impl Job {
    fn start_with_get(&mut self) {
        self.ask.method = Method::GET;
        if let Some(start) = self.start.take() {
            self.ask.url = start;
            self.ask.has_left = false;
            self.hops = 0;
        }
    }
}

struct Page {
    url: Url,
    links: Vec<(usize, Url)>,
    reads: bool,
}

#[derive(Debug)]
struct Answer {
    code: Result<u16, Why>,
    targets: Option<Targets>,
}

enum Step {
    Done(Answer),
    Again(Duration),
}

#[derive(Default)]
struct Host {
    waiting: VecDeque<Job>,
    running: usize,
    ready: Option<Instant>,
    refusals: usize,
    lost: Duration,
}

impl Host {
    fn pause(&mut self, wait: Duration) {
        let now = Instant::now();
        let before = self.ready.map_or(now, |known| known.max(now));
        let ready = before.max(now + wait.min(LONGEST_WAIT));
        self.lost += ready.saturating_duration_since(before);
        self.ready = Some(ready);
    }

    fn given_up(&self, patience: Duration) -> Option<Skip> {
        if self.refusals >= MOST_REFUSALS {
            Some(Skip::Busy)
        } else {
            (self.lost >= patience).then_some(Skip::Slow)
        }
    }
}

struct State {
    hosts: BTreeMap<String, Host>,
    silent: HashMap<String, Why>,
    left: usize,
    answers: Vec<Option<Answer>>,
}

struct Round<'a> {
    web: &'a Web,
    pages: &'a [Page],
    state: Mutex<State>,
    news: Condvar,
}

fn origin(url: &Url) -> &str {
    &url[..Position::BeforePath]
}

fn rejected(code: u16) -> Why {
    let reason = StatusCode::from_u16(code)
        .ok()
        .and_then(|code| code.canonical_reason())
        .unwrap_or("Unknown status code");
    Why::Other(format!("Rejected status code: {code} {reason}"))
}

const fn may_pass(code: u16) -> bool {
    matches!(code, 408 | 429 | 500 | 502..=504)
}

fn is_upgrade(from: &Url, to: &Url) -> bool {
    from.scheme() == "http" && to.scheme() == "https" && from.host_str() == to.host_str()
}

impl Web {
    fn first(&self, page: usize, of: &Page) -> Job {
        let given = self.method.clone();
        let given = given.filter(|method| !of.reads || *method != Method::HEAD);
        let method = given.unwrap_or(if of.reads { Method::GET } else { Method::HEAD });
        Job {
            page,
            stage: Stage::Page,
            ask: Ask {
                url: of.url.clone(),
                method,
                has_left: false,
                wants_page: quirks::wants_a_page(&of.url),
                reads: of.reads,
                token: None,
            },
            start: None,
            hops: 0,
            tries: 0,
            before: None,
        }
    }

    fn leads_inside(&self, url: &Url) -> bool {
        let host = url.host_str().unwrap_or_default();
        let known = || self.inside.lock().unwrap_or_else(PoisonError::into_inner);
        let before = known().get(host).copied();
        before.unwrap_or_else(|| {
            let uri = Uri::try_from(url.as_str());
            let config = self.agent.config();
            let leads = uri.is_ok_and(|uri| self.guard.leads_a_proxy_inside(&uri, config));
            _ = known().insert(host.to_owned(), leads);
            leads
        })
    }

    fn send(&self, job: &Job) -> Result<Reply, Failure> {
        let url = &job.ask.url;
        if guard::is_refused(url, &self.guard.named) || self.leads_inside(url) {
            return Err(Failure {
                fault: Fault::Private,
                reason: format!("Network error: {PRIVATE}"),
            });
        }
        let refused = |reason: String| Failure {
            fault: Fault::Refused,
            reason,
        };
        let of_host = url.host_str().and_then(|host| self.of_hosts.get(host));
        let request =
            exchange::request(&job.ask, &self.headers, of_host, &self.logins).map_err(refused)?;
        exchange::send(&self.agent, &job.ask, request)
    }

    fn wait(&self, tries: u32) -> Duration {
        let doubled = 1_u32.checked_shl(tries).and_then(NonZeroU32::new);
        self.first_wait
            .saturating_mul(doubled.map_or(1, NonZeroU32::get))
            .min(LONGEST_WAIT)
    }

    fn again(&self, job: &mut Job, asked: Option<Duration>) -> Step {
        let wait = self.wait(job.tries).max(asked.unwrap_or_default());
        job.tries += 1;
        Step::Again(wait)
    }

    fn is_guess(&self, job: &Job) -> bool {
        self.method.is_none() && job.ask.method == Method::HEAD
    }

    fn step(&self, job: &mut Job, answer: Result<Reply, Failure>) -> Step {
        let reply = match answer {
            Ok(reply) => reply,
            Err(failure) => return self.failed(job, failure),
        };
        let is_redirect = matches!(reply.code, 301..=303 | 307 | 308);
        if let Some(next) = reply.next.filter(|_| is_redirect)
            && job.hops < self.most_hops
        {
            if !matches!(next.scheme(), "http" | "https") {
                let opens_an_app = !matches!(next.scheme(), "file" | "data" | "javascript");
                return done(
                    opens_an_app
                        .then_some(StatusCode::OK.as_u16())
                        .ok_or_else(|| {
                            Why::Other(format!(
                                "The page leads to `{next}`, which is no web address"
                            ))
                        }),
                );
            }
            let stays = origin(&job.ask.url) == origin(&next) || is_upgrade(&job.ask.url, &next);
            job.ask.has_left |= !stays;
            let asked = std::mem::replace(&mut job.ask.url, next);
            _ = job.start.get_or_insert(asked);
            job.hops += 1;
            return Step::Again(Duration::ZERO);
        }
        if let Stage::Repository { is_whole } = job.stage {
            let is_known = reply.code == 200 && (is_whole || reply.is_private);
            return done(
                is_known
                    .then_some(reply.code)
                    .ok_or_else(|| rejected(reply.code)),
            );
        }
        if self.accept.holds(reply.code) {
            return Step::Done(Answer {
                code: Ok(reply.code),
                targets: reply.targets,
            });
        }
        let is_busy = reply.code == 429 || reply.wait.is_some();
        let asks_to_wait = is_busy || reply.code == 503;
        let host = job.ask.url.host_str().unwrap_or_default().to_owned();
        if self.is_guess(job) && !is_redirect {
            job.start_with_get();
            if !asks_to_wait {
                return Step::Again(Duration::ZERO);
            }
        }
        let has_time = reply.wait.is_none_or(|wait| wait <= LONGEST_WAIT);
        if may_pass(reply.code) && job.tries < self.most_tries && has_time {
            return self.again(job, reply.wait);
        }
        if is_busy {
            return done(Err(Why::NotAsked(Skip::Busy, host)));
        }
        if TURNS_PROGRAMS_AWAY.contains(&reply.code) {
            return done(Err(Why::NotAsked(Skip::Closed, host)));
        }
        done(Err(rejected(reply.code)))
    }

    fn failed(&self, job: &mut Job, failure: Failure) -> Step {
        if failure.fault == Fault::Private && job.hops == 0 {
            let host = job.ask.url.host_str().unwrap_or_default().to_owned();
            return done(Err(Why::NotAsked(Skip::Private, host)));
        }
        let is_late = matches!(failure.fault, Fault::Slow | Fault::Silent);
        if is_late && self.takes_timeouts {
            return done(Ok(StatusCode::OK.as_u16()));
        }
        if self.is_guess(job)
            && matches!(
                failure.fault,
                Fault::Broken | Fault::Refused | Fault::Private | Fault::Slow
            )
        {
            job.start_with_get();
            if is_late {
                job.tries += 1;
            }
            return Step::Again(Duration::ZERO);
        }
        if (is_late || failure.fault == Fault::Broken) && job.tries < self.most_tries {
            return self.again(job, None);
        }
        done(Err(match failure.fault {
            Fault::Gone | Fault::Silent => Why::NoHost(failure.reason),
            Fault::Slow | Fault::Broken | Fault::Refused | Fault::Private => {
                Why::Other(failure.reason)
            }
        }))
    }

    fn more(&self, job: &Job, page: &Page, answer: &Answer) -> Option<Job> {
        if job.stage != Stage::Page {
            return None;
        }
        let mut next = self.first(job.page, page);
        next.ask.reads = false;
        if answer.code.is_ok() {
            if !self.needs_https || page.url.scheme() != "http" {
                return None;
            }
            next.stage = Stage::Secure;
            next.ask.url.set_scheme("https").ok()?;
        } else {
            let Repository { name, is_whole } = quirks::repository(&page.url)?;
            next.ask.token = Some(self.token.clone()?);
            next.stage = Stage::Repository { is_whole };
            next.ask.url = Url::parse(&format!("{}/repos/{name}", self.api)).ok()?;
            next.ask.method = Method::GET;
        }
        Some(next)
    }
}

fn done(code: Result<u16, Why>) -> Step {
    Step::Done(Answer {
        code,
        targets: None,
    })
}

fn settled(job: Job, answer: Answer) -> Answer {
    match (job.stage, &answer.code) {
        (Stage::Secure, Ok(_)) => {
            let secure = &job.ask.url;
            let text = format!("Insecure HTTP URL used, where '{secure}' can be used instead");
            Answer {
                code: Err(Why::Other(text)),
                targets: None,
            }
        }
        (Stage::Secure | Stage::Repository { .. }, Err(_)) => job.before.unwrap_or(answer),
        _ => answer,
    }
}

impl Round<'_> {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pace(&self, host: &str) -> Pace {
        self.web.paces.get(host).copied().unwrap_or(self.web.pace)
    }

    fn take(&self) -> Option<Job> {
        let mut state = self.state();
        loop {
            if state.left == 0 {
                return None;
            }
            let now = Instant::now();
            let mut soonest = None;
            for (name, host) in &mut state.hosts {
                let pace = self.pace(name);
                if host.waiting.is_empty() || host.running >= pace.together {
                    continue;
                }
                let is_open = host.given_up(self.web.patience).is_none();
                if let Some(ready) = host.ready.filter(|ready| is_open && *ready > now) {
                    soonest = Some(soonest.map_or(ready, |soonest: Instant| soonest.min(ready)));
                    continue;
                }
                if let Some(job) = host.waiting.pop_front() {
                    host.running += 1;
                    if is_open {
                        host.ready = Some(now + pace.interval);
                    }
                    return Some(job);
                }
            }
            state = match soonest {
                Some(soonest) => {
                    let wait = soonest.saturating_duration_since(now);
                    let woken = self.news.wait_timeout(state, wait);
                    woken.unwrap_or_else(PoisonError::into_inner).0
                }
                None => self
                    .news
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    fn known(&self, job: &Job) -> Option<Why> {
        let state = self.state();
        let url = &job.ask.url;
        if let Some(why) = state.silent.get(origin(url)) {
            return Some(why.clone());
        }
        let name = url.host_str().unwrap_or_default();
        let skip = state.hosts.get(name)?.given_up(self.web.patience)?;
        Some(Why::NotAsked(skip, name.to_owned()))
    }

    fn work(&self) {
        while let Some(mut job) = self.take() {
            let asked = job.ask.url.clone();
            let (step, pause, lost) = if let Some(why) = self.known(&job) {
                (done(Err(why)), None, Duration::ZERO)
            } else {
                let began = Instant::now();
                let answer = self.web.send(&job);
                let usual = match &answer {
                    Ok(reply) if !may_pass(reply.code) => USUAL_ANSWER,
                    _ => Duration::ZERO,
                };
                let lost = began.elapsed().saturating_sub(usual);
                let told = answer.as_ref().ok();
                let told = told.filter(|reply| !self.web.accept.holds(reply.code));
                let pause = told.and_then(|reply| reply.wait);
                (self.web.step(&mut job, answer), pause, lost)
            };
            self.settle(job, &asked, step, (pause, lost));
            self.news.notify_all();
        }
    }

    fn settle(
        &self,
        job: Job,
        asked: &Url,
        step: Step,
        (pause, lost): (Option<Duration>, Duration),
    ) {
        let mut state = self.state();
        let wait = match &step {
            Step::Again(wait) => pause.unwrap_or_default().max(*wait),
            Step::Done(_) => pause.unwrap_or_default(),
        };
        let host = state
            .hosts
            .entry(asked.host_str().unwrap_or_default().to_owned())
            .or_default();
        host.running = host.running.saturating_sub(1);
        host.lost += lost;
        if !wait.is_zero() {
            host.pause(wait);
        }
        let answer = match step {
            Step::Again(_) => return state.put(job),
            Step::Done(answer) => answer,
        };
        match &answer.code {
            Ok(_) if host.refusals < MOST_REFUSALS => host.refusals = 0,
            Err(Why::NotAsked(Skip::Busy, _)) if wait > LONGEST_WAIT => {
                host.refusals = MOST_REFUSALS;
            }
            Err(Why::NotAsked(Skip::Busy, _)) => host.refusals += 1,
            Err(why @ Why::NoHost(_)) => {
                host.ready = None;
                _ = state.silent.insert(origin(asked).to_owned(), why.clone());
            }
            Ok(_) | Err(_) => {}
        }
        let more = self
            .pages
            .get(job.page)
            .and_then(|page| self.web.more(&job, page, &answer));
        if let Some(mut more) = more {
            more.before = Some(answer);
            return state.put(more);
        }
        let page = job.page;
        if let Some(place) = state.answers.get_mut(page) {
            *place = Some(settled(job, answer));
        }
        state.left = state.left.saturating_sub(1);
    }
}

impl State {
    fn put(&mut self, job: Job) {
        let host = job.ask.url.host_str().unwrap_or_default().to_owned();
        self.hosts.entry(host).or_default().waiting.push_front(job);
    }
}

fn pages(urls: &[Url], checks: Fragments, method: Option<&Method>) -> Vec<Page> {
    let sends_a_page = method.is_none_or(|method| [Method::GET, Method::HEAD].contains(method));
    let mut pages: Vec<Page> = Vec::new();
    let mut known: HashMap<Url, usize> = HashMap::new();
    for (index, url) in urls.iter().enumerate() {
        let link = quirks::asked(url);
        let mut url = link.clone();
        url.set_fragment(None);
        let place = *known.entry(url).or_insert_with_key(|url| {
            pages.push(Page {
                url: url.clone(),
                links: Vec::new(),
                reads: false,
            });
            pages.len() - 1
        });
        if let Some(page) = pages.get_mut(place) {
            page.reads |= sends_a_page && fragments::is_asked(&link, checks);
            page.links.push((index, link));
        }
    }
    pages
}

pub(crate) fn check(web: &Web, urls: &[Url]) -> Vec<Result<u16, Why>> {
    let pages = pages(urls, web.fragments, web.method.as_ref());
    let mut hosts: BTreeMap<String, Host> = BTreeMap::new();
    for (index, page) in pages.iter().enumerate() {
        let host = page.url.host_str().unwrap_or_default().to_owned();
        let job = web.first(index, page);
        hosts.entry(host).or_default().waiting.push_back(job);
    }
    let round = Round {
        web,
        pages: &pages,
        state: Mutex::new(State {
            hosts,
            silent: HashMap::new(),
            left: pages.len(),
            answers: pages.iter().map(|_| None).collect(),
        }),
        news: Condvar::new(),
    };
    std::thread::scope(|scope| {
        let mut started = 0;
        for _ in 0..web.together.min(pages.len()) {
            let worker = std::thread::Builder::new()
                .name("links".to_owned())
                .stack_size(STACK);
            started += usize::from(worker.spawn_scoped(scope, || round.work()).is_ok());
        }
        if started == 0 {
            round.work();
        }
    });
    let state = round.state.into_inner();
    let answers = state.unwrap_or_else(PoisonError::into_inner).answers;
    let mut found: Vec<Result<u16, Why>> = urls.iter().map(|_| Ok(0)).collect();
    for (page, answer) in pages.iter().zip(answers) {
        let host = || {
            let host = page.url.host_str().unwrap_or_default();
            Why::NotAsked(Skip::Slow, host.to_owned())
        };
        let answer = answer.unwrap_or_else(|| Answer {
            code: Err(host()),
            targets: None,
        });
        for (index, link) in &page.links {
            if let Some(place) = found.get_mut(*index) {
                *place = result(&answer, link, web.fragments);
            }
        }
    }
    found
}

fn result(answer: &Answer, link: &Url, checks: Fragments) -> Result<u16, Why> {
    let code = answer.code.clone()?;
    let holds = |targets: &Targets| targets.hold(link, checks);
    if answer.targets.as_ref().is_none_or(holds) {
        Ok(code)
    } else {
        Err(Why::NoAnchor)
    }
}
