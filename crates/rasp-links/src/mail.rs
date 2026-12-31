use std::collections::HashMap;
use std::net::{IpAddr, UdpSocket};
use std::time::Duration;

use email_address::EmailAddress;
use percent_encoding::percent_decode_str;
use url::Url;

use crate::Why;

const SERVERS: &str = "/etc/resolv.conf";
const PORT: u16 = 53;
const PATIENCE: Duration = Duration::from_secs(5);
const TRIES: usize = 2;
const MX: u8 = 15;
const NO_SUCH_NAME: u8 = 3;

fn servers(text: &str) -> Vec<IpAddr> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("nameserver"))
        .filter_map(|server| server.trim().parse().ok())
        .collect()
}

fn question(domain: &str) -> Option<Vec<u8>> {
    let mut packet = vec![0x52, 0x53, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in domain.trim_end_matches('.').split('.') {
        let length = u8::try_from(label.len()).ok()?;
        if !(1..=63).contains(&length) {
            return None;
        }
        packet.push(length);
        packet.extend(label.bytes());
    }
    packet.extend([0, 0, MX, 0, 1]);
    Some(packet)
}

#[derive(Debug, PartialEq, Eq)]
enum Post {
    Taken,
    Refused,
    NoDomain,
}

fn post(question: &[u8], answer: &[u8]) -> Option<Post> {
    if answer.get(..2)? != question.get(..2)? || answer.get(2)? & 0x80 == 0 {
        return None;
    }
    let code = answer.get(3)? & 0x0f;
    if code == NO_SUCH_NAME {
        return Some(Post::NoDomain);
    }
    let is_single = answer.get(6..8)? == [0, 1];
    let record = answer.get(question.len()..).filter(|_| is_single);
    let refuses = |record: &[u8]| {
        record.get(..4) == Some(&[0xc0, 12, 0, MX]) && record.get(10..) == Some(&[0, 3, 0, 0, 0])
    };
    Some(if code == 0 && record.is_some_and(refuses) {
        Post::Refused
    } else {
        Post::Taken
    })
}

fn ask(server: IpAddr, port: u16, question: &[u8]) -> Option<Post> {
    let here = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(here).ok()?;
    socket.set_read_timeout(Some(PATIENCE)).ok()?;
    socket.connect((server, port)).ok()?;
    _ = socket.send(question).ok()?;
    let mut answer = [0; 1500];
    let length = socket.recv(&mut answer).ok()?;
    post(question, answer.get(..length)?)
}

fn look_up(servers: &[IpAddr], port: u16, domain: &str) -> Option<Post> {
    let question = question(domain)?;
    (0..TRIES)
        .flat_map(|_| servers)
        .find_map(|server| ask(*server, port, &question))
}

fn addresses(mail: &Url) -> impl Iterator<Item = String> {
    let text = percent_decode_str(mail.path()).decode_utf8_lossy();
    let named: Vec<String> = text.split(',').map(|one| one.trim().to_owned()).collect();
    named.into_iter().filter(|one| !one.is_empty())
}

pub(crate) fn check(mails: &[Url]) -> Vec<Result<(), Why>> {
    if mails.is_empty() {
        return Vec::new();
    }
    let servers = servers(&rasp_write::own_text(SERVERS.as_ref()).unwrap_or_default());
    check_with(mails, |domain| look_up(&servers, PORT, domain))
}

fn check_with(mails: &[Url], look_up: impl Fn(&str) -> Option<Post>) -> Vec<Result<(), Why>> {
    let mut known = HashMap::new();
    let mut check = |mail: &Url| {
        for address in addresses(mail) {
            let wrong = |reason: &str| Why::Other(format!("Unreachable mail address: {reason}"));
            if !EmailAddress::is_valid(&address) {
                return Err(wrong(&format!("`{address}` is not written like one")));
            }
            let domain = address
                .rsplit('@')
                .next()
                .unwrap_or_default()
                .to_lowercase();
            let post = known
                .entry(domain.clone())
                .or_insert_with(|| look_up(&domain));
            match post {
                Some(Post::NoDomain) => return Err(wrong(&format!("there is no domain {domain}"))),
                Some(Post::Refused) => return Err(wrong(&format!("{domain} takes no mail"))),
                Some(Post::Taken) | None => {}
            }
        }
        Ok(())
    };
    mails.iter().map(&mut check).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answered(question: &[u8], code: u8, records: &[u8], count: u8) -> Vec<u8> {
        let mut answer = question.to_vec();
        answer[2] |= 0x80;
        answer[3] = code;
        answer[7] = count;
        answer.extend(records);
        answer
    }

    #[test]
    fn answers_about_mail_are_read() {
        let asked = question("a.dev").unwrap();
        let none = [0xc0, 12, 0, 15, 0, 1, 0, 0, 0, 9, 0, 3, 0, 0, 0];
        let one = [
            0xc0, 12, 0, 15, 0, 1, 0, 0, 0, 9, 0, 6, 0, 10, 1, b'm', 0xc0, 12,
        ];
        for (code, records, count, wanted) in [
            (0, &one[..], 1, Some(Post::Taken)),
            (0, &none, 1, Some(Post::Refused)),
            (0, &[], 0, Some(Post::Taken)),
            (3, &[], 0, Some(Post::NoDomain)),
            (2, &[], 0, Some(Post::Taken)),
        ] {
            assert_eq!(
                post(&asked, &answered(&asked, code, records, count)),
                wanted
            );
        }
        assert_eq!(post(&asked, &asked), None);
        assert_eq!(post(&asked, b"x"), None);
        assert_eq!(question("a..dev"), None);
    }

    #[test]
    fn a_name_server_is_asked() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let place = server.local_addr().unwrap();
        let answering = std::thread::spawn(move || {
            let mut asked = [0; 512];
            let (length, from) = server.recv_from(&mut asked).unwrap();
            let answer = answered(&asked[..length], 3, &[], 0);
            _ = server.send_to(&answer, from).unwrap();
        });
        assert_eq!(
            look_up(&[place.ip()], place.port(), "gone.dev"),
            Some(Post::NoDomain)
        );
        answering.join().unwrap();
    }

    #[test]
    fn every_address_is_checked() {
        let mails = [
            "mailto:a@good.dev?subject=x",
            "mailto:a@good.dev,b@GONE.dev",
            "mailto:a@none.dev",
            "mailto:not-an-address",
            "mailto:a@unknown.dev",
        ];
        let mails = mails.map(|mail| Url::parse(mail).unwrap());
        let found = check_with(&mails, |domain| match domain {
            "good.dev" => Some(Post::Taken),
            "gone.dev" => Some(Post::NoDomain),
            "none.dev" => Some(Post::Refused),
            _ => None,
        });
        let is_good: Vec<bool> = found.iter().map(Result::is_ok).collect();
        assert_eq!(is_good, [true, false, false, false, true]);
    }

    #[test]
    fn name_servers_are_read_from_the_system() {
        let text = "# x\nsearch a.dev\nnameserver 1.1.1.1\nnameserver\tfe80::1\nnameserver x\n";
        let wanted = ["1.1.1.1", "fe80::1"].map(|ip| ip.parse::<IpAddr>().unwrap());
        assert_eq!(servers(text), wanted);
    }
}
