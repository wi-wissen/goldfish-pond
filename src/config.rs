//! The server configuration `pond.json`: which services this server provides.
//!
//! Rules as for the configuration files of Goldfish OS: an object with
//! `"version": 1`, unknown keys and duplicate keys are refused, every problem
//! names the file, the line and the reason in English and German.
//!
//! ```json
//! {
//!   "version": 1,
//!   "site": "local",
//!   "tenants": ["lopsgy"],
//!   "services": { "cache": true, "wake": true }
//! }
//! ```
//!
//! The schema is described in README.md ("The configuration pond.json").

use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::net::Ipv4Addr;

pub const VERSION: u64 = 1;

/// Every service of the concept, in the order of its build plan.
pub const SERVICES: &[&str] = &["cache", "wake", "signin", "files", "config", "classroom_certificates"];
/// The services this version can run.
pub const BUILT: &[&str] = &["cache", "wake"];
/// Services only a server inside the school network can provide.
pub const LOCAL_ONLY: &[&str] = &["cache", "wake"];

pub const DEFAULT_CACHE_IMAGE: &str = "ghcr.io/wi-wissen/goldfish-os";
pub const DEFAULT_WAKE_PORT: u16 = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Site {
    /// On a Goldfish OS device with the server role, inside the school network.
    Local,
    /// Docker Compose on a host in the internet.
    Remote,
}

impl Site {
    pub fn name(self) -> &'static str {
        match self {
            Site::Local => "local",
            Site::Remote => "remote",
        }
    }
}

/// An image the cache keeps, split into registry host and repository path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedImage {
    pub host: String,
    pub repository: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub site: Site,
    pub tenants: Vec<String>,
    /// The switched-on services.
    pub services: BTreeSet<String>,
    pub cache_images: Vec<CachedImage>,
    pub wake_broadcast: Ipv4Addr,
    pub wake_port: u16,
    pub files_storage: String,
}

impl Config {
    pub fn provides(&self, service: &str) -> bool {
        self.services.contains(service)
    }

    /// The Docker Compose profiles of the switched-on services, comma
    /// separated (the value of COMPOSE_PROFILES).
    pub fn compose_profiles(&self) -> String {
        SERVICES.iter().filter(|s| self.provides(s)).copied().collect::<Vec<_>>().join(",")
    }
}

// --- Problems -------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub file: String,
    /// 0: the file as a whole.
    pub line: usize,
    pub english: String,
    pub german: String,
}

impl Problem {
    pub fn text(&self, german: bool) -> String {
        let reason = if german { &self.german } else { &self.english };
        if self.line > 0 {
            format!("{}, {} {}: {}", self.file, if german { "Zeile" } else { "line" }, self.line, reason)
        } else {
            format!("{}: {}", self.file, reason)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigError(pub Vec<Problem>);

impl ConfigError {
    pub fn text(&self, german: bool) -> String {
        self.0.iter().map(|p| p.text(german)).collect::<Vec<_>>().join("\n")
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text(false))
    }
}

impl std::error::Error for ConfigError {}

// --- Lines of values ------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Step {
    Key(String),
    Index(usize),
}

type Path = Vec<Step>;

/// The line of every value of a JSON text that serde_json has already
/// accepted, and the first duplicate key (path and line), if any.
struct Lines {
    lines: HashMap<Path, usize>,
    duplicate: Option<(Path, usize)>,
}

impl Lines {
    fn of(text: &str) -> Lines {
        let mut scan = Scan { text: text.as_bytes(), pos: 0, lines: HashMap::new(), duplicate: None };
        scan.value(Vec::new());
        Lines { lines: scan.lines, duplicate: scan.duplicate }
    }

    /// The line of PATH, or of its nearest parent that exists.
    fn line(&self, path: &[Step]) -> usize {
        let mut path = path.to_vec();
        loop {
            if let Some(line) = self.lines.get(&path) {
                return *line;
            }
            if path.pop().is_none() {
                return 0;
            }
        }
    }
}

struct Scan<'a> {
    text: &'a [u8],
    pos: usize,
    lines: HashMap<Path, usize>,
    duplicate: Option<(Path, usize)>,
}

impl Scan<'_> {
    fn skip(&mut self) {
        while self.pos < self.text.len() && matches!(self.text[self.pos], b' ' | b'\t' | b'\n' | b'\r') {
            self.pos += 1;
        }
    }

    fn line(&self) -> usize {
        self.text[..self.pos].iter().filter(|&&b| b == b'\n').count() + 1
    }

    /// Reads a string at self.pos (on the opening quote) and returns it.
    fn string(&mut self) -> String {
        let start = self.pos;
        self.pos += 1;
        while self.text[self.pos] != b'"' {
            self.pos += if self.text[self.pos] == b'\\' { 2 } else { 1 };
        }
        self.pos += 1;
        let raw = std::str::from_utf8(&self.text[start..self.pos]).unwrap_or("\"\"");
        serde_json::from_str(raw).unwrap_or_default()
    }

    fn value(&mut self, path: Path) {
        self.skip();
        self.lines.insert(path.clone(), self.line());
        match self.text[self.pos] {
            b'{' => {
                self.pos += 1;
                let mut seen = BTreeSet::new();
                loop {
                    self.skip();
                    if self.text[self.pos] == b'}' {
                        self.pos += 1;
                        return;
                    }
                    if self.text[self.pos] == b',' {
                        self.pos += 1;
                        self.skip();
                    }
                    let line = self.line();
                    let key = self.string();
                    let mut child = path.clone();
                    child.push(Step::Key(key.clone()));
                    if !seen.insert(key) && self.duplicate.is_none() {
                        self.duplicate = Some((child.clone(), line));
                    }
                    self.skip();
                    self.pos += 1; // ':'
                    self.value(child);
                }
            }
            b'[' => {
                self.pos += 1;
                let mut index = 0;
                loop {
                    self.skip();
                    if self.text[self.pos] == b']' {
                        self.pos += 1;
                        return;
                    }
                    if self.text[self.pos] == b',' {
                        self.pos += 1;
                    }
                    let mut child = path.clone();
                    child.push(Step::Index(index));
                    self.value(child);
                    index += 1;
                }
            }
            b'"' => {
                self.string();
            }
            _ => {
                while self.pos < self.text.len()
                    && !matches!(self.text[self.pos], b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
                {
                    self.pos += 1;
                }
            }
        }
    }
}

// --- Parsing and checking -------------------------------------------------------

struct Checker<'a> {
    file: &'a str,
    lines: Lines,
    problems: Vec<Problem>,
}

fn key(name: &str) -> Step {
    Step::Key(name.to_string())
}

impl Checker<'_> {
    fn add(&mut self, path: &[Step], english: impl Into<String>, german: impl Into<String>) {
        self.problems.push(Problem {
            file: self.file.to_string(),
            line: self.lines.line(path),
            english: english.into(),
            german: german.into(),
        });
    }

    /// Refuses keys of OBJECT that are not in ALLOWED.
    fn known_keys(&mut self, object: &serde_json::Map<String, Value>, path: &[Step], allowed: &[&str]) {
        for name in object.keys() {
            if !allowed.contains(&name.as_str()) {
                let mut at = path.to_vec();
                at.push(key(name));
                let list = allowed.join(", ");
                self.add(
                    &at,
                    format!("unknown key \"{name}\". Allowed here: {list}."),
                    format!("unbekannter Schlüssel \"{name}\". Erlaubt sind hier: {list}."),
                );
            }
        }
    }
}

fn valid_tenant(id: &str) -> bool {
    let bytes = id.as_bytes();
    (2..=63).contains(&bytes.len())
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && bytes[0] != b'-'
        && bytes[bytes.len() - 1] != b'-'
}

/// Splits "ghcr.io/owner/name" into host and repository. The host must
/// contain a dot (as registries do); no tag or digest.
fn cached_image(text: &str) -> Option<CachedImage> {
    let (host, repository) = text.split_once('/')?;
    let host_ok = host.contains('.')
        && host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
    let repo_ok = !repository.is_empty()
        && repository.split('/').all(|part| {
            !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        });
    (host_ok && repo_ok).then(|| CachedImage { host: host.to_string(), repository: repository.to_string() })
}

/// Parses and checks the text of a pond.json. FILE names the file in the
/// problems.
pub fn parse(file: &str, raw: &[u8]) -> Result<Config, ConfigError> {
    let one = |line: usize, english: &str, german: &str| {
        ConfigError(vec![Problem {
            file: file.to_string(),
            line,
            english: english.to_string(),
            german: german.to_string(),
        }])
    };
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    let text = std::str::from_utf8(raw).map_err(|_| {
        one(
            0,
            "the file is not saved as UTF-8. Save it again with the encoding UTF-8.",
            "die Datei ist nicht als UTF-8 gespeichert. Bitte mit der Codierung UTF-8 neu speichern.",
        )
    })?;
    let data: Value = serde_json::from_str(text).map_err(|error| {
        let reason = error.to_string();
        let reason = reason.split(" at line ").next().unwrap_or(&reason).to_string();
        ConfigError(vec![Problem {
            file: file.to_string(),
            line: error.line(),
            english: format!("this is not valid JSON ({reason})."),
            german: format!("das ist kein gültiges JSON ({reason})."),
        }])
    })?;
    let mut c = Checker { file, lines: Lines::of(text), problems: Vec::new() };
    if let Some((path, line)) = c.lines.duplicate.clone() {
        let name = match path.last() {
            Some(Step::Key(name)) => name.clone(),
            _ => String::new(),
        };
        return Err(one(
            line,
            &format!("the key \"{name}\" appears twice."),
            &format!("der Schlüssel \"{name}\" kommt doppelt vor."),
        ));
    }
    let Some(top) = data.as_object() else {
        return Err(one(
            1,
            "the file must contain one object { ... }.",
            "die Datei muss ein Objekt { ... } enthalten.",
        ));
    };
    c.known_keys(top, &[], &["version", "site", "tenants", "services", "cache", "wake", "files"]);

    // version
    match top.get("version") {
        None => c.add(&[], "\"version\": 1 is missing.", "\"version\": 1 fehlt."),
        Some(v) if v.as_u64() == Some(VERSION) => {}
        Some(_) => c.add(&[key("version")], "\"version\" must be 1.", "\"version\" muss 1 sein."),
    }

    // site
    let site = match top.get("site") {
        None => {
            c.add(
                &[],
                "\"site\" is missing: \"local\" (inside the school network) or \"remote\" (in the internet).",
                "\"site\" fehlt: \"local\" (im Schulnetz) oder \"remote\" (im Internet).",
            );
            None
        }
        Some(Value::String(s)) if s == "local" => Some(Site::Local),
        Some(Value::String(s)) if s == "remote" => Some(Site::Remote),
        Some(_) => {
            c.add(
                &[key("site")],
                "\"site\" must be \"local\" (inside the school network) or \"remote\" (in the internet).",
                "\"site\" muss \"local\" (im Schulnetz) oder \"remote\" (im Internet) sein.",
            );
            None
        }
    };

    // tenants
    let mut tenants = Vec::new();
    match top.get("tenants") {
        None => c.add(
            &[],
            "\"tenants\" is missing: the list of schools on this server, e.g. [\"lopsgy\"].",
            "\"tenants\" fehlt: die Liste der Schulen auf diesem Server, z. B. [\"lopsgy\"].",
        ),
        Some(Value::Array(list)) if !list.is_empty() => {
            for (i, item) in list.iter().enumerate() {
                let at = [key("tenants"), Step::Index(i)];
                match item.as_str() {
                    Some(id) if valid_tenant(id) => {
                        if tenants.iter().any(|t| t == id) {
                            c.add(&at, format!("the tenant \"{id}\" appears twice."),
                                  format!("der Mandant \"{id}\" kommt doppelt vor."));
                        } else {
                            tenants.push(id.to_string());
                        }
                    }
                    _ => c.add(&at,
                               "a tenant is a name of 2 to 63 characters: lower-case letters, digits and hyphens, not at the start or end.",
                               "ein Mandant ist ein Name aus 2 bis 63 Zeichen: Kleinbuchstaben, Ziffern und Bindestriche, nicht am Anfang oder Ende."),
                }
            }
        }
        Some(_) => c.add(
            &[key("tenants")],
            "\"tenants\" must be a list of at least one school, e.g. [\"lopsgy\"].",
            "\"tenants\" muss eine Liste mit mindestens einer Schule sein, z. B. [\"lopsgy\"].",
        ),
    }

    // services
    let mut services = BTreeSet::new();
    match top.get("services") {
        None => c.add(
            &[],
            "\"services\" is missing: which services this server provides, e.g. {\"cache\": true}.",
            "\"services\" fehlt: welche Dienste dieser Server erbringt, z. B. {\"cache\": true}.",
        ),
        Some(Value::Object(map)) => {
            c.known_keys(map, &[key("services")], SERVICES);
            for (name, value) in map {
                if !SERVICES.contains(&name.as_str()) {
                    continue;
                }
                let at = [key("services"), key(name)];
                match value {
                    Value::Bool(false) => {}
                    Value::Bool(true) => {
                        if !BUILT.contains(&name.as_str()) {
                            c.add(&at, format!("the service \"{name}\" is not built yet in this version. Set it to false."),
                                  format!("der Dienst \"{name}\" ist in dieser Version noch nicht gebaut. Bitte auf false setzen."));
                        } else if site == Some(Site::Remote) && LOCAL_ONLY.contains(&name.as_str()) {
                            let (en, de) = if name == "cache" {
                                (
                                    "a remote server does not cache: the devices fetch updates straight from the origin. Set \"cache\" to false or \"site\" to \"local\".",
                                    "ein entfernter Server bietet keinen Cache an: Die Geräte laden Updates direkt von der Quelle. Bitte \"cache\" auf false oder \"site\" auf \"local\" setzen.",
                                )
                            } else {
                                (
                                    "a remote server cannot wake devices: the wake-up signal does not leave the school network. Set \"wake\" to false or \"site\" to \"local\".",
                                    "ein entfernter Server kann keine Geräte wecken: Das Wecksignal verlässt das Schulnetz nicht. Bitte \"wake\" auf false oder \"site\" auf \"local\" setzen.",
                                )
                            };
                            c.add(&at, en, de);
                        } else {
                            services.insert(name.clone());
                        }
                    }
                    _ => c.add(
                        &at,
                        format!("\"{name}\" must be true or false."),
                        format!("\"{name}\" muss true oder false sein."),
                    ),
                }
            }
        }
        Some(_) => c.add(
            &[key("services")],
            "\"services\" must be an object, e.g. {\"cache\": true}.",
            "\"services\" muss ein Objekt sein, z. B. {\"cache\": true}.",
        ),
    }

    // cache
    let mut cache_images = Vec::new();
    match top.get("cache") {
        None => cache_images.push(cached_image(DEFAULT_CACHE_IMAGE).expect("valid default")),
        Some(Value::Object(map)) => {
            c.known_keys(map, &[key("cache")], &["images"]);
            match map.get("images") {
                None => cache_images.push(cached_image(DEFAULT_CACHE_IMAGE).expect("valid default")),
                Some(Value::Array(list)) if !list.is_empty() => {
                    for (i, item) in list.iter().enumerate() {
                        let at = [key("cache"), key("images"), Step::Index(i)];
                        match item.as_str().and_then(cached_image) {
                            Some(image) => {
                                if cache_images.iter().any(|o: &CachedImage| o.repository == image.repository) {
                                    c.add(&at, format!("the image path \"{}\" appears twice.", image.repository),
                                          format!("der Image-Pfad \"{}\" kommt doppelt vor.", image.repository));
                                } else {
                                    cache_images.push(image);
                                }
                            }
                            None => c.add(&at,
                                          "an image is written as registry/path without tag, e.g. \"ghcr.io/wi-wissen/goldfish-os\".",
                                          "ein Image wird als Registry/Pfad ohne Tag angegeben, z. B. \"ghcr.io/wi-wissen/goldfish-os\"."),
                        }
                    }
                }
                Some(_) => c.add(&[key("cache"), key("images")],
                                 "\"images\" must be a list of at least one image, e.g. [\"ghcr.io/wi-wissen/goldfish-os\"].",
                                 "\"images\" muss eine Liste mit mindestens einem Image sein, z. B. [\"ghcr.io/wi-wissen/goldfish-os\"]."),
            }
        }
        Some(_) => c.add(&[key("cache")], "\"cache\" must be an object.", "\"cache\" muss ein Objekt sein."),
    }

    // wake
    let mut wake_broadcast = Ipv4Addr::BROADCAST;
    let mut wake_port = DEFAULT_WAKE_PORT;
    match top.get("wake") {
        None => {}
        Some(Value::Object(map)) => {
            c.known_keys(map, &[key("wake")], &["broadcast", "port"]);
            if let Some(value) = map.get("broadcast") {
                match value.as_str().and_then(|s| s.parse::<Ipv4Addr>().ok()) {
                    Some(address) => wake_broadcast = address,
                    None => c.add(
                        &[key("wake"), key("broadcast")],
                        "\"broadcast\" must be an IPv4 address, e.g. \"255.255.255.255\" or \"10.1.255.255\".",
                        "\"broadcast\" muss eine IPv4-Adresse sein, z. B. \"255.255.255.255\" oder \"10.1.255.255\".",
                    ),
                }
            }
            if let Some(value) = map.get("port") {
                match value.as_u64().filter(|p| (1..=65535).contains(p)) {
                    Some(port) => wake_port = port as u16,
                    None => c.add(
                        &[key("wake"), key("port")],
                        "\"port\" must be a number from 1 to 65535 (usually 9).",
                        "\"port\" muss eine Zahl von 1 bis 65535 sein (meist 9).",
                    ),
                }
            }
        }
        Some(_) => c.add(&[key("wake")], "\"wake\" must be an object.", "\"wake\" muss ein Objekt sein."),
    }

    // files
    let mut files_storage = "disk".to_string();
    match top.get("files") {
        None => {}
        Some(Value::Object(map)) => {
            c.known_keys(map, &[key("files")], &["storage"]);
            match map.get("storage") {
                None => {}
                Some(Value::String(s)) if s == "disk" || s == "s3" => files_storage = s.clone(),
                Some(_) => c.add(
                    &[key("files"), key("storage")],
                    "\"storage\" must be \"disk\" (the server's own disk) or \"s3\" (S3 object storage).",
                    "\"storage\" muss \"disk\" (Platte des Servers) oder \"s3\" (S3-Speicher) sein.",
                ),
            }
        }
        Some(_) => c.add(&[key("files")], "\"files\" must be an object.", "\"files\" muss ein Objekt sein."),
    }

    if !c.problems.is_empty() {
        c.problems.sort_by_key(|p| p.line);
        return Err(ConfigError(c.problems));
    }
    Ok(Config {
        site: site.expect("checked"),
        tenants,
        services,
        cache_images,
        wake_broadcast,
        wake_port,
        files_storage,
    })
}

/// Reads and checks the pond.json at PATH.
pub fn load(path: &str) -> Result<Config, ConfigError> {
    let name = std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path).to_string();
    let raw = std::fs::read(path).map_err(|error| {
        ConfigError(vec![Problem {
            file: path.to_string(),
            line: 0,
            english: format!("cannot read the file ({error})."),
            german: format!("die Datei kann nicht gelesen werden ({error})."),
        }])
    })?;
    parse(&name, &raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(text: &str) -> Result<Config, ConfigError> {
        parse("pond.json", text.as_bytes())
    }

    fn problems(text: &str) -> Vec<(usize, String)> {
        check(text).unwrap_err().0.into_iter().map(|p| (p.line, p.english)).collect()
    }

    const LOCAL: &str = r#"{
  "version": 1,
  "site": "local",
  "tenants": ["lopsgy"],
  "services": { "cache": true, "wake": true, "files": false }
}"#;

    #[test]
    fn local_example() {
        let config = check(LOCAL).unwrap();
        assert_eq!(config.site, Site::Local);
        assert_eq!(config.tenants, vec!["lopsgy"]);
        assert!(config.provides("cache") && config.provides("wake") && !config.provides("files"));
        assert_eq!(config.compose_profiles(), "cache,wake");
        assert_eq!(
            config.cache_images,
            vec![CachedImage { host: "ghcr.io".into(), repository: "wi-wissen/goldfish-os".into() }]
        );
        assert_eq!(config.wake_broadcast, Ipv4Addr::BROADCAST);
        assert_eq!(config.wake_port, 9);
        assert_eq!(config.files_storage, "disk");
    }

    #[test]
    fn example_files_are_valid() {
        for path in ["examples/local/pond.json", "examples/remote/pond.json"] {
            let full = format!("{}/{path}", env!("CARGO_MANIFEST_DIR"));
            load(&full).unwrap_or_else(|e| panic!("{path}: {e}"));
        }
    }

    #[test]
    fn byte_order_mark_and_crlf_are_accepted() {
        let text = format!("\u{feff}{}", LOCAL.replace('\n', "\r\n"));
        assert!(check(&text).is_ok());
    }

    #[test]
    fn remote_refuses_cache_and_wake_with_lines() {
        let text = r#"{
  "version": 1,
  "site": "remote",
  "tenants": ["lopsgy"],
  "services": {
    "cache": true,
    "wake": true
  }
}"#;
        let found = problems(text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, 6);
        assert!(found[0].1.starts_with("a remote server does not cache"));
        assert_eq!(found[1].0, 7);
        assert!(found[1].1.starts_with("a remote server cannot wake"));
    }

    #[test]
    fn remote_without_local_services_is_valid() {
        let text = r#"{"version": 1, "site": "remote", "tenants": ["a1", "b2"], "services": {"cache": false}}"#;
        let config = check(text).unwrap();
        assert!(config.services.is_empty());
        assert_eq!(config.compose_profiles(), "");
    }

    #[test]
    fn unknown_keys_are_refused_with_their_line() {
        let text = "{\n \"version\": 1,\n \"site\": \"local\",\n \"tenants\": [\"ab\"],\n \"services\": {\"cache\": true, \"printing\": true},\n \"colour\": 3\n}";
        let found = problems(text);
        assert_eq!(found[0].0, 5);
        assert!(found[0].1.starts_with("unknown key \"printing\""));
        assert_eq!(found[1].0, 6);
        assert!(found[1].1.starts_with("unknown key \"colour\""));
    }

    #[test]
    fn services_not_built_are_refused() {
        let text = r#"{"version": 1, "site": "remote", "tenants": ["ab"], "services": {"signin": true}}"#;
        assert!(problems(text)[0].1.contains("not built yet"));
    }

    #[test]
    fn missing_keys_are_listed() {
        let found = problems("{}");
        assert_eq!(found.len(), 4);
        assert!(found.iter().all(|(line, _)| *line == 1));
    }

    #[test]
    fn wrong_values() {
        let text = r#"{"version": 2, "site": "cloud", "tenants": ["Lop", "ab", "ab"],
            "services": {"cache": "yes"}, "cache": {"images": ["goldfish-os:latest"]},
            "wake": {"broadcast": "300.1.1.1", "port": 0}, "files": {"storage": "nfs"}}"#;
        let found = problems(text);
        let reasons: Vec<&str> = found.iter().map(|(_, r)| r.as_str()).collect();
        assert_eq!(reasons.len(), 9, "{reasons:#?}");
        assert!(reasons.iter().any(|r| r.contains("tenant \"ab\" appears twice")));
        assert!(reasons.iter().any(|r| r.contains("registry/path")));
        assert_eq!(found[0].0, 1);
        assert_eq!(found.last().unwrap().0, 3);
    }

    #[test]
    fn duplicate_keys_are_refused() {
        let found = problems("{\n\"version\": 1,\n\"version\": 1}");
        assert_eq!(found, vec![(3, "the key \"version\" appears twice.".to_string())]);
    }

    #[test]
    fn syntax_errors_name_the_line() {
        let found = problems("{\n\"version\": 1,\n}");
        assert_eq!(found[0].0, 3);
        assert!(found[0].1.starts_with("this is not valid JSON"));
    }

    #[test]
    fn german_text() {
        let error = check("[]").unwrap_err();
        assert_eq!(error.text(true), "pond.json, Zeile 1: die Datei muss ein Objekt { ... } enthalten.");
    }

    #[test]
    fn utf16_is_refused() {
        let error = parse("pond.json", b"\xff\xfe{\x00}\x00").unwrap_err();
        assert!(error.0[0].english.contains("UTF-8"));
    }

    #[test]
    fn cache_images_are_parsed() {
        let text = r#"{"version": 1, "site": "local", "tenants": ["ab"], "services": {"cache": true},
            "cache": {"images": ["ghcr.io/wi-wissen/goldfish-os", "quay.io/school/os-fork"]}}"#;
        let config = check(text).unwrap();
        assert_eq!(config.cache_images[1], CachedImage { host: "quay.io".into(), repository: "school/os-fork".into() });
    }
}
