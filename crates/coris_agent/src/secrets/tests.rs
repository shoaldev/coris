use super::*;

fn names(patterns: &[&str]) -> Names {
    let mut names = Names::own();
    for p in patterns {
        assert_eq!(problem(p), None, "{p}");
        names.add(p, true);
    }
    names
}

fn is(names: &Names, path: &str) -> bool {
    names.is_secret(&Path::new("/w").join(path), &["/w".into()])
}

#[test]
fn files_are_secret_by_their_names() {
    let own = names(&[]);
    for secret in [
        ".env",
        "api/.env",
        ".ENV.local",
        ".env.production.local",
        "certs/server.pem",
        "tls.KEY",
        "id_ed25519",
        ".netrc",
        "vault.kdbx",
        "my.cacert.pem",
    ] {
        assert!(is(&own, secret), "{secret}");
    }
    for open in [
        ".env.example",
        "api/.env.sample",
        ".env.template",
        "cacert.pem",
        "env",
        "src/env.rs",
        ".envrc",
        "id_rsa.pub",
        "keys/readme.md",
        "keyboard.rs",
    ] {
        assert!(!is(&own, open), "{open}");
    }
    // Also outside of the folders.
    assert!(own.is_secret(Path::new("/elsewhere/.env"), &["/w".into()]));
}

#[test]
fn a_pattern_with_a_place_counts_from_the_top_of_a_folder() {
    let own = names(&["config/keys.json", "private/**", "**/local/*.json"]);
    assert!(is(&own, "config/keys.json"));
    assert!(is(&own, "Config/Keys.json"));
    assert!(!is(&own, "sub/config/keys.json"));
    assert!(is(&own, "private/a/b.txt"));
    assert!(is(&own, "local/a.json"));
    assert!(is(&own, "x/y/local/a.json"));
    assert!(!is(&own, "local/deep/a.json"));
    assert!(!own.is_secret(Path::new("/v/config/keys.json"), &["/w".into()]));
}

#[test]
fn only_the_user_takes_files_out_and_the_same_name_puts_them_back() {
    let mut own = names(&["!test.pem", "!fixtures/*.key", "!.env"]);
    assert!(!is(&own, "test.pem"));
    assert!(!is(&own, "fixtures/a.key"));
    assert!(is(&own, "a.key"));
    assert!(!is(&own, ".env"));
    own.add("!server.pem", false);
    assert!(is(&own, "server.pem"));
    own.add(".env", false);
    assert!(is(&own, ".env"));
    own.add(".ENV.example", false);
    assert!(is(&own, ".env.example"));
}

#[test]
fn patterns_that_cannot_be_are_named() {
    for wrong in [
        "", "!", "/etc/x", "../x", "a/../b", "x/", "a[1].env", "a?", "a\\b", "!!x",
    ] {
        assert!(problem(wrong).is_some(), "{wrong}");
    }
}

/// A pattern as Codex reads it, for a name without folders.
fn codex(pattern: &[char], text: &[char]) -> bool {
    match pattern {
        [] => text.is_empty(),
        ['*', rest @ ..] => (0..=text.len()).any(|i| codex(rest, &text[i..])),
        ['?', rest @ ..] => !text.is_empty() && codex(rest, &text[1..]),
        ['[', rest @ ..] => {
            let end = rest.iter().position(|c| *c == ']').expect("closed");
            let (class, rest) = (&rest[..end], &rest[end + 1..]);
            let (not, class) = match class {
                ['!', class @ ..] => (true, class),
                _ => (false, class),
            };
            let within = |c: &char| {
                let range = |r: &[char]| r[1] == '-' && (r[0]..=r[2]).contains(c);
                let one = |(i, x): (usize, &char)| x == c && (*c != '-' || i == 0);
                class.iter().enumerate().any(one) || class.windows(3).any(range)
            };
            text.first()
                .is_some_and(|c| within(c) != not && codex(rest, &text[1..]))
        }
        [c, rest @ ..] => text.first() == Some(c) && codex(rest, &text[1..]),
    }
}

#[test]
fn cut_patterns_mean_the_same_files() {
    let own = names(&["*.key", "!a-b.key", "!.env.exam", "!id_*", "!*.pfx"]);
    let cut: Vec<Vec<char>> = own
        .remaining()
        .iter()
        .map(|p| p.chars().collect())
        .collect();
    let mut texts: Vec<String> = Vec::new();
    for e in [
        ".env.example",
        ".env.exam",
        ".env.sample",
        "cacert.pem",
        "a-b.key",
        "id_rsa",
    ] {
        let chars: Vec<char> = e.chars().collect();
        for n in 0..=chars.len() {
            let begin: String = chars[..n].iter().collect();
            for more in [
                "", "x", "E", ".", "-", ".pem", "pem", ".key", "x.pem", ".env", "p.pem",
            ] {
                texts.push(format!("{begin}{more}"));
                texts.push(format!("{begin}{more}").to_ascii_uppercase());
                texts.push(format!(
                    "{begin}{more}{}",
                    chars[n..].iter().collect::<String>()
                ));
            }
        }
    }
    texts.extend([".env", ".env.", "a.pfx", "x.p12", "id_ed25519"].map(str::to_owned));
    // `id_*` cannot be cut out of `*.pem`, only the names it covers go.
    let covered = |t: &str| t.to_ascii_lowercase().starts_with("id_") && t.contains('.');
    for text in texts.iter().filter(|t| !t.is_empty() && !covered(t)) {
        let chars: Vec<char> = text.chars().collect();
        let closed = cut.iter().any(|p| codex(p, &chars));
        assert_eq!(closed, is(&own, text), "{text}");
    }
    // Neighbours as a range: macOS needs it so.
    let own = Names::own().remaining();
    assert!(own.iter().any(|p| p.ends_with(".[!ES-Tes-t]*")), "{own:?}");
    // What cannot be cut out stays closed.
    let place = names(&["!fixtures/*.key"]);
    assert!(place.remaining().contains("*.[kK][eE][yY]"));
}

#[test]
fn the_files_of_a_folder_are_found() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for file in [
        ".env",
        ".env.example",
        "api/.env.local",
        "node_modules/x/.env",
        "plain.txt",
        "keys/readme",
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "made up").unwrap();
    }
    let mut expected = vec![root.join(".env"), root.join("api/.env.local")];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join(".env"), root.join("link")).unwrap();
        std::os::unix::fs::symlink(root.join("plain.txt"), root.join("other")).unwrap();
        expected.push(root.join("link"));
        let own = names(&[]);
        assert!(own.leads_to_secret(&root.join("link"), &[]));
        assert!(!own.leads_to_secret(&root.join("other"), &[]));
    }
    assert_eq!(names(&[]).find(&root), (expected, true));
}

#[test]
fn an_error_of_a_command_names_the_file() {
    let own = names(&["config/keys.json"]);
    let refused = |text: &str| refused(&[text.to_owned()], &own, Path::new("/w"));
    for (text, file) in [
        ("cat: .env: Operation not permitted", "/w/.env"),
        (
            "ok\ngrep: ./api/.env: Operation not permitted\n",
            "/w/api/.env",
        ),
        (
            "Error: EPERM: operation not permitted, open '/w/.env.local'",
            "/w/.env.local",
        ),
        (
            "PermissionError: [Errno 1] Operation not permitted: 'config/keys.json'",
            "/w/config/keys.json",
        ),
        ("cat: tls.key: Permission denied", "/w/tls.key"),
    ] {
        assert_eq!(refused(text), Some(file.into()), "{text}");
    }
    for text in [
        "cat: .env: No such file",
        "touch: a.txt: Operation not permitted",
        "KEY=1",
    ] {
        assert_eq!(refused(text), None, "{text}");
    }
}

/// The agents that take one list for all folders get what any of them closes.
#[test]
fn two_lists_together_close_what_either_does() {
    let mut both = names(&["a.json", "!fixtures.key", "!b.key"]);
    both.join(&names(&["c.json", "!b.key"]));
    let secret = |name: &str| both.is_secret(Path::new(name), &[]);
    assert!(secret("a.json") && secret("c.json") && secret("fixtures.key"));
    assert!(!secret("b.key") && !secret("d.json"));
}
