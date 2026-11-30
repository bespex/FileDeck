//! What the connection assistant's single field understands (docs/einrichtung.md, 3.1): whatever one
//! copied anyway. `user@host`, `user@host:port`, `user@host:/path`, `sftp://user@host:port/path`,
//! `ssh -p 2222 -i ~/.ssh/key -J jump user@host`, or the name of a host from ~/.ssh/config.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedInput {
    /// The input is the name of a configured host.
    pub alias: Option<String>,
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
    pub path: Option<String>,
    pub identity_file: Option<String>,
    pub proxy_jump: Option<String>,
}

/// Splits like a shell: whitespace, single and double quotes.
fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quote, mut any) = (None, false);
    for c in s.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `[user@]host[:port|:/path]`, also `[v6]:port`.
fn destination(s: &str, out: &mut ParsedInput) -> Option<()> {
    let (user, rest) = match s.rsplit_once('@') {
        Some((u, r)) => (Some(u.to_owned()), r),
        None => (None, s),
    };
    let (host, after) = if let Some(v6) = rest.strip_prefix('[') {
        let (h, a) = v6.split_once(']')?;
        (h.to_owned(), a.strip_prefix(':'))
    } else {
        match rest.split_once(':') {
            Some((h, a)) => (h.to_owned(), Some(a)),
            None => (rest.to_owned(), None),
        }
    };
    if host.is_empty() || host.contains(['/', ' ']) {
        return None;
    }
    match after {
        Some(a) if !a.is_empty() && a.chars().all(|c| c.is_ascii_digit()) => out.port = Some(a.parse().ok()?),
        Some(a) if !a.is_empty() => out.path = Some(a.to_owned()),
        _ => {}
    }
    out.user = user.filter(|u| !u.is_empty()).or(out.user.take());
    out.host = host;
    Some(())
}

/// Reads the input; `configured` are the host names from ~/.ssh/config. `None`: not understood.
pub fn parse(input: &str, configured: &[String]) -> Option<ParsedInput> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    if configured.iter().any(|h| h == input) {
        return Some(ParsedInput { alias: Some(input.to_owned()), host: input.to_owned(), ..Default::default() });
    }
    let mut out = ParsedInput::default();
    // URL forms
    for scheme in ["sftp://", "ssh://", "scp://"] {
        if let Some(rest) = input.strip_prefix(scheme) {
            let (authority, path) = match rest.find('/') {
                Some(i) => (&rest[..i], Some(&rest[i..])),
                None => (rest, None),
            };
            destination(authority, &mut out)?;
            out.path = path.filter(|p| *p != "/").map(str::to_owned);
            return Some(out);
        }
    }
    // A command line: ssh/sftp/scp with options
    let w = words(input);
    if matches!(w.first().map(String::as_str), Some("ssh" | "sftp" | "scp")) {
        let sftp = w[0] != "ssh";
        let mut i = 1;
        let mut target = None;
        while i < w.len() {
            let word = &w[i];
            let next = w.get(i + 1).cloned();
            match word.as_str() {
                // sftp and scp take the port as -P, ssh as -p
                "-p" if !sftp => (out.port, i) = (next.and_then(|p| p.parse().ok()), i + 1),
                "-P" if sftp => (out.port, i) = (next.and_then(|p| p.parse().ok()), i + 1),
                "-i" => (out.identity_file, i) = (next, i + 1),
                "-J" => (out.proxy_jump, i) = (next, i + 1),
                "-l" => (out.user, i) = (next, i + 1),
                "-o" => {
                    if let Some(opt) = &next {
                        let (k, v) = opt.split_once(['=', ' ']).unwrap_or((opt, ""));
                        match k.to_ascii_lowercase().as_str() {
                            "port" => out.port = v.trim().parse().ok(),
                            "user" => out.user = Some(v.trim().to_owned()),
                            "identityfile" => out.identity_file = Some(v.trim().to_owned()),
                            "proxyjump" => out.proxy_jump = Some(v.trim().to_owned()),
                            _ => {}
                        }
                    }
                    i += 1;
                }
                // Options with a value we do not need
                "-b" | "-c" | "-D" | "-E" | "-e" | "-F" | "-I" | "-L" | "-m" | "-O" | "-Q" | "-R" | "-S" | "-W" | "-w" => i += 1,
                w if w.starts_with('-') => {}
                w if target.is_none() => target = Some(w.to_owned()),
                _ => {}
            }
            i += 1;
        }
        let target = target?;
        if configured.contains(&target) && out == ParsedInput::default() {
            return Some(ParsedInput { alias: Some(target.clone()), host: target, ..Default::default() });
        }
        destination(&target, &mut out)?;
        return Some(out);
    }
    if w.len() != 1 {
        return None;
    }
    destination(input, &mut out)?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(input: &str) -> ParsedInput {
        parse(input, &["homeserver".to_owned()]).unwrap_or_else(|| panic!("not understood: {input}"))
    }

    /// Input, then user, host, port, path as understood.
    type Case<'a> = (&'a str, Option<&'a str>, &'a str, Option<u16>, Option<&'a str>);

    #[test]
    fn forms() {
        let cases: Vec<Case> = vec![
            ("box.example.org", None, "box.example.org", None, None),
            ("deploy@box.example.org", Some("deploy"), "box.example.org", None, None),
            ("u123@u123.your-storagebox.de:23", Some("u123"), "u123.your-storagebox.de", Some(23), None),
            ("deploy@box:/srv/www", Some("deploy"), "box", None, Some("/srv/www")),
            ("sftp://u1@host:2222/data/x", Some("u1"), "host", Some(2222), Some("/data/x")),
            ("ssh://host", None, "host", None, None),
            ("me@[fe80::1]:2200", Some("me"), "fe80::1", Some(2200), None),
        ];
        for (input, user, host, port, path) in cases {
            let r = p(input);
            assert_eq!((r.user.as_deref(), r.host.as_str(), r.port, r.path.as_deref()), (user, host, port, path), "{input}");
        }
    }

    #[test]
    fn command_lines() {
        let r = p("ssh -p 2222 -i '~/.ssh/my key' -J jump@bastion:22 deploy@box.example.org");
        assert_eq!(r.port, Some(2222));
        assert_eq!(r.identity_file.as_deref(), Some("~/.ssh/my key"));
        assert_eq!(r.proxy_jump.as_deref(), Some("jump@bastion:22"));
        assert_eq!((r.user.as_deref(), r.host.as_str()), (Some("deploy"), "box.example.org"));

        let r = p("sftp -P 23 -o User=u9 u9.your-storagebox.de");
        assert_eq!((r.port, r.user.as_deref()), (Some(23), Some("u9")));
        let r = p("ssh box -l admin -p 2200");
        assert_eq!((r.user.as_deref(), r.port, r.host.as_str()), (Some("admin"), Some(2200), "box"));
    }

    #[test]
    fn aliases_and_nonsense() {
        assert_eq!(p("homeserver").alias.as_deref(), Some("homeserver"));
        assert_eq!(p("ssh homeserver").alias.as_deref(), Some("homeserver"));
        assert!(parse("", &[]).is_none());
        assert!(parse("two words", &[]).is_none());
        assert!(parse("ssh -p 22", &[]).is_none());
    }
}
