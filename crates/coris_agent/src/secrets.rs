//! Which files hold secrets, by their names (`093`): the list of Coris and of
//! the settings, the files of a folder it means, and the list as the agents'
//! sandboxes take it. Nothing here opens a file.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Coris's own list (research R2). `cacert.pem` holds the public authorities
/// that programs check a server with.
const OWN: [&str; 18] = [
    ".env",
    ".env.*",
    "!.env.example",
    "!.env.sample",
    "!.env.template",
    "*.pem",
    "!cacert.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "*.kdbx",
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    ".netrc",
    ".pgpass",
    ".git-credentials",
];

/// Folders of others' files, where nobody keeps a secret of their own.
const LEFT_OUT: [&str; 5] = [".git", "node_modules", "target", ".venv", "venv"];

/// Above this many entries a folder is not searched to its end.
const ENTRIES: usize = 200_000;

/// The patterns that apply at one place. In them `*` stands for any
/// characters of one name, `**` also for folders; case never counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    names: Vec<String>,
    /// Taken out again. They win over `names`.
    except: Vec<String>,
}

/// See [`Names::told`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    pub ask: Vec<String>,
    pub closed: Vec<String>,
}

impl Names {
    /// Coris's own list.
    pub fn own() -> Self {
        let mut names = Names::default();
        for pattern in OWN {
            names.add(pattern, true);
        }
        names
    }

    /// Adds a pattern of a layer. Only the user's own settings may take files
    /// out with `!`: a folder must not say that its secrets are none.
    pub fn add(&mut self, pattern: &str, may_except: bool) {
        let (list, other) = match pattern.strip_prefix('!') {
            Some(_) if !may_except => return,
            Some(_) => (&mut self.except, None),
            None => (&mut self.names, Some(&mut self.except)),
        };
        let pattern = pattern.trim_start_matches('!');
        if let Some(other) = other {
            other.retain(|p| !p.eq_ignore_ascii_case(pattern));
        }
        if !list.iter().any(|p| p.eq_ignore_ascii_case(pattern)) {
            list.push(pattern.to_owned());
        }
    }

    /// The same names in an order that says nothing of where they came from.
    pub fn sorted(mut self) -> Self {
        self.names.sort();
        self.except.sort();
        self
    }

    /// Both lists at once: what either closes stays closed.
    pub fn join(&mut self, other: &Names) {
        let of = |names: &Names, p: &String| names.except.iter().any(|e| e.eq_ignore_ascii_case(p));
        self.except.retain(|p| of(other, p));
        for pattern in &other.names {
            if !self.names.iter().any(|p| p.eq_ignore_ascii_case(pattern)) {
                self.names.push(pattern.clone());
            }
        }
    }

    /// The patterns, with `!` before those that take files out.
    pub fn patterns(&self) -> impl Iterator<Item = String> + '_ {
        let except = self.except.iter().map(|p| format!("!{p}"));
        self.names.iter().cloned().chain(except)
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The patterns of files that are secret in any folder, and those with a
    /// place, from the top of a folder of the session.
    pub(crate) fn by_place(&self) -> (Vec<&str>, Vec<&str>) {
        let names = self.names.iter().map(String::as_str);
        names.partition(|p| !p.contains('/'))
    }

    /// Whether `path` is secret by its name, or by its place in one of
    /// `folders`.
    pub fn is_secret(&self, path: &Path, folders: &[PathBuf]) -> bool {
        let Some(name) = path.file_name().map(lower) else {
            return false;
        };
        let places: Vec<String> = folders
            .iter()
            .filter_map(|f| path.strip_prefix(f).ok())
            .map(|p| lower(p.as_os_str()).replace('\\', "/"))
            .collect();
        let one_of = |list: &[String]| {
            list.iter().any(|p| match p.contains('/') {
                true => places.iter().any(|place| matches(p, place)),
                false => matches(p, &name),
            })
        };
        one_of(&self.names) && !one_of(&self.except)
    }

    /// The same, also when `path` is a link to such a file. Asks the disk.
    pub fn leads_to_secret(&self, path: &Path, folders: &[PathBuf]) -> bool {
        self.is_secret(path, folders)
            || path
                .canonicalize()
                .is_ok_and(|real| real != path && self.is_secret(&real, folders))
    }

    /// The secret files in `folder`, sorted, and whether that is all of them.
    /// Searches the disk: not for the UI thread.
    pub fn find(&self, folder: &Path) -> (Vec<PathBuf>, bool) {
        let folders = [folder.to_owned()];
        let mut found = Vec::new();
        let mut dirs = vec![folder.to_owned()];
        let mut left = ENTRIES;
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if left == 0 {
                    found.sort();
                    return (found, false);
                }
                left -= 1;
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let path = entry.path();
                if kind.is_dir() {
                    if !LEFT_OUT.iter().any(|n| entry.file_name() == *n) {
                        dirs.push(path);
                    }
                } else if match kind.is_symlink() {
                    true => self.leads_to_secret(&path, &folders) && !path.is_dir(),
                    false => self.is_secret(&path, &folders),
                } {
                    found.push(path);
                }
            }
        }
        found.sort();
        (found, true)
    }

    /// What Claude Code is told for a session in `folders`: the rules that
    /// make its tool ask, and with `closed` the files its commands cannot
    /// read, without those of `opened` (research R1, R3).
    pub(crate) fn told(&self, folders: &[PathBuf], closed: bool, opened: &[PathBuf]) -> Told {
        let (names, places) = self.by_place();
        let anywhere = names.iter().map(|n| format!("Read(//**/{n})"));
        let mut told = Told {
            ask: anywhere.collect(),
            closed: Vec::new(),
        };
        for folder in folders {
            let folder = folder.to_string_lossy();
            // As in a `.gitignore`, and in parentheses.
            let mut escaped = String::new();
            for c in folder.chars() {
                if "\\*?[]()!#".contains(c) {
                    escaped.push('\\');
                }
                escaped.push(c);
            }
            let rules = places.iter().map(|p| format!("Read(/{escaped}/{p})"));
            told.ask.extend(rules);
            if !closed {
                continue;
            }
            let (found, all) = self.find(Path::new(&*folder));
            let mut add = |path: String| {
                if !told.closed.contains(&path) {
                    told.closed.push(path);
                }
            };
            // Of a link, also the file it leads to.
            for path in found {
                let real = path.canonicalize().unwrap_or_else(|_| path.clone());
                if opened.contains(&path) || opened.contains(&real) {
                    continue;
                }
                add(path.to_string_lossy().into_owned());
                add(real.to_string_lossy().into_owned());
            }
            // Too much to search: what the patterns close, exceptions and all.
            if !all {
                names
                    .iter()
                    .for_each(|n| add(format!("{folder}/**/{}", either_case(n))));
                places.iter().for_each(|p| add(format!("{folder}/{p}")));
            }
        }
        told
    }

    /// Patterns for a sandbox that has no exceptions, for either case: what
    /// is taken out is cut from the patterns that match it. Only a whole name
    /// can be cut out of a name with at most one `*`; any other stays closed.
    pub(crate) fn remaining(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for pattern in &self.names {
            let pattern = pattern.to_ascii_lowercase();
            let whole = |e: &&String| {
                e.eq_ignore_ascii_case(&pattern)
                    || !pattern.contains(['*', '/']) && matches(e, &pattern)
            };
            if self.except.iter().any(|e| whole(&e)) {
                continue;
            }
            let except: Vec<Vec<char>> = self
                .except
                .iter()
                .map(|e| e.to_ascii_lowercase())
                .filter(|e| !e.contains(['*', '/']) && matches(&pattern, e))
                .map(|e| e.chars().collect())
                .collect();
            match pattern.split_once('*') {
                Some((start, end))
                    if !except.is_empty() && !end.contains('*') && !pattern.contains('/') =>
                {
                    cut(start, end, &except, &mut out);
                }
                _ => {
                    out.insert(either_case(&pattern));
                }
            }
        }
        out
    }
}

/// `start*end` without the names `except`. At each beginning they share with
/// a name: the name ends there, or goes on with another letter.
fn cut(start: &str, end: &str, except: &[Vec<char>], out: &mut BTreeSet<String>) {
    let from = start.chars().count();
    let beginnings: BTreeSet<&[char]> = except
        .iter()
        .flat_map(|e| (from..=e.len()).map(|n| &e[..n]))
        .collect();
    for begin in beginnings {
        let text: String = begin.iter().collect();
        let ends = format!("{text}{end}");
        if !except.iter().any(|e| e.iter().copied().eq(ends.chars())) {
            out.insert(either_case(&ends));
        }
        let next: BTreeSet<char> = except
            .iter()
            .filter(|e| e.starts_with(begin))
            .filter_map(|e| e.get(begin.len()).copied())
            .collect();
        let other = match next.is_empty() {
            true => "?".to_owned(),
            false => {
                let next = next.iter().flat_map(|c| [*c, c.to_ascii_uppercase()]);
                format!("[!{}]", class(next.collect()))
            }
        };
        let (text, end) = (either_case(&text), either_case(end));
        out.insert(format!("{text}{other}*{end}"));
    }
}

/// Characters inside `[]`: a hyphen first, since between two it means a range,
/// and neighbours as a range. macOS matches a class such as `[^est]` wrongly
/// in the rules of its sandbox, and `[^es-t]` rightly.
fn class(chars: BTreeSet<char>) -> String {
    let mut out = match chars.contains(&'-') {
        true => "-".to_owned(),
        false => String::new(),
    };
    let mut ranges: Vec<(char, char)> = Vec::new();
    for c in chars.into_iter().filter(|c| *c != '-') {
        match ranges.last_mut() {
            Some((_, last)) if *last as u32 + 1 == c as u32 => *last = c,
            _ => ranges.push((c, c)),
        }
    }
    for (first, last) in ranges {
        out.push(first);
        if first != last {
            out.extend(['-', last]);
        }
    }
    out
}

fn either_case(pattern: &str) -> String {
    let one = |c: char| match c.is_ascii_alphabetic() {
        true => format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase()),
        false => c.to_string(),
    };
    pattern.chars().map(one).collect()
}

fn lower(name: &std::ffi::OsStr) -> String {
    name.to_string_lossy().to_ascii_lowercase()
}

/// Whether `pattern` matches the whole `text`, which is in lower case.
fn matches(pattern: &str, text: &str) -> bool {
    fn from(p: &[u8], t: &[u8]) -> bool {
        match p {
            [] => t.is_empty(),
            [b'*', b'*', b'/', rest @ ..] => {
                from(rest, t) || (0..t.len()).any(|i| t[i] == b'/' && from(rest, &t[i + 1..]))
            }
            [b'*', b'*', rest @ ..] => (0..=t.len()).any(|i| from(rest, &t[i..])),
            [b'*', rest @ ..] => {
                let end = t.iter().position(|c| *c == b'/').unwrap_or(t.len());
                (0..=end).any(|i| from(rest, &t[i..]))
            }
            [c, rest @ ..] => t.first() == Some(&c.to_ascii_lowercase()) && from(rest, &t[1..]),
        }
    }
    from(pattern.as_bytes(), text.as_bytes())
}

/// What is wrong with a pattern of the settings.
pub fn problem(pattern: &str) -> Option<&'static str> {
    let pattern = pattern.strip_prefix('!').unwrap_or(pattern);
    if pattern.is_empty() {
        Some("empty pattern")
    } else if pattern.starts_with('/') || pattern.split('/').any(|part| part == "..") {
        Some("must be a name, or a path from the top of the folder")
    } else if pattern.ends_with('/') {
        Some("names a folder: write /** after it for the files in it")
    } else if pattern.contains(['?', '[', ']', '{', '}', '(', ')', '!', '\\', ',', '"']) {
        Some("only * and ** stand for other characters")
    } else {
        None
    }
}

/// The secret file that a command could not read, as its output names it.
pub fn refused(output: &[String], names: &Names, folder: &Path) -> Option<PathBuf> {
    let says = |line: &&str| {
        let line = line.to_ascii_lowercase();
        line.contains("operation not permitted") || line.contains("permission denied")
    };
    let lines = output.iter().flat_map(|text| text.lines()).filter(says);
    let mut words = lines.flat_map(|line| line.split([' ', '\t', '\'', '"', '`']));
    words.find_map(|word| {
        let word = word.trim_matches([':', ',', '(', ')', ';']);
        let path = crate::permissions::normalize(&folder.join(word));
        (!word.is_empty() && names.is_secret(&path, &[folder.to_owned()])).then_some(path)
    })
}

#[cfg(test)]
mod tests;
