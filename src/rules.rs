//! Übersetzt Filterlisten in Chromiums eigenes Regelformat (declarativeNetRequest).
//!
//! So entscheidet die Engine selbst über jede Anfrage. Der Umweg über unser Programm
//! kostete auf Seiten mit vielen Bildern bis zur Hälfte der Ladezeit.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};

/// Chromium nimmt je Regelwerk höchstens 1000 reguläre Ausdrücke.
const MAX_REGEX: usize = 900;
const BLOCK: u32 = 1;
const REDIRECT: u32 = 2;
const ALLOW: u32 = 3;
const IMPORTANT: u32 = 3; // Zuschlag
/// Endungen, die für "beispiel.*" eingesetzt werden; das Regelformat kennt keine Platzhalter.
const ENDINGS: &[&str] =
    &["com", "de", "net", "org", "co", "io", "tv", "to", "at", "ch", "fr", "it", "es", "nl", "pl", "co.uk", "eu"];

#[derive(Default, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Options {
    types: Vec<&'static str>,
    not_types: Vec<&'static str>,
    party: Option<bool>,
    from: Vec<String>,
    not_from: Vec<String>,
    to: Vec<String>,
    not_to: Vec<String>,
    methods: Vec<String>,
    match_case: bool,
    important: bool,
    redirect: Option<String>,
    /// Ausnahme für die ganze Seite.
    whole_page: bool,
}

struct Filter {
    allow: bool,
    pattern: String,
    options: Options,
}

/// Baut die Regeln. `is_blocked` sagt, ob eine Adresse schon durch andere Regeln gesperrt ist;
/// `resources` ordnet den Namen aus den Listen die vorhandenen Ersatzdateien zu.
pub fn convert(lists: &[String], resources: &HashMap<String, String>, is_blocked: impl Fn(&str, &str) -> bool) -> Vec<Value> {
    let lines: Vec<&str> = lists.iter().flat_map(|l| l.lines()).map(str::trim).collect();
    let cancelled: HashSet<String> = lines.iter().filter_map(|l| without_badfilter(l)).collect();

    // Reine Domain-Regeln mit gleichen Optionen werden zu einer einzigen zusammengefasst.
    let mut hosts: BTreeMap<(bool, Options), Vec<String>> = BTreeMap::new();
    let mut single: Vec<Filter> = Vec::new();
    let mut seen = HashSet::new();
    for line in lines {
        if line.is_empty() || !seen.insert(line) || cancelled.contains(line) {
            continue;
        }
        let Some(filter) = parse(line, resources, &is_blocked) else { continue };
        match plain_host(&filter.pattern) {
            Some(host) if filter.options.to.is_empty() => {
                hosts.entry((filter.allow, filter.options)).or_default().push(host.to_string());
            }
            _ => single.push(filter),
        }
    }

    let mut rules = Vec::new();
    for ((allow, options), mut list) in hosts {
        list.sort();
        list.dedup();
        let mut condition = conditions(&options);
        condition.insert("requestDomains".into(), json!(list));
        push(&mut rules, allow, &options, condition);
    }
    let mut regexes = 0;
    for f in single {
        let mut condition = conditions(&f.options);
        if let Some(expression) = f.pattern.strip_prefix('/').and_then(|p| p.strip_suffix('/')).filter(|e| !e.is_empty()) {
            if regexes >= MAX_REGEX || expression.len() > 300 || !simple_regex(expression) {
                continue;
            }
            regexes += 1;
            condition.insert("regexFilter".into(), json!(expression));
        } else {
            let pattern = f.pattern.trim_matches('*');
            // "||*" und Zeichen außerhalb von ASCII lehnt Chromium ab.
            if pattern.starts_with("||*") || !pattern.is_ascii() || pattern == "||" || pattern == "|" {
                continue;
            }
            if !pattern.is_empty() {
                condition.insert("urlFilter".into(), json!(pattern));
            } else if f.options == Options::default() {
                continue; // würde alles sperren
            }
        }
        push(&mut rules, f.allow, &f.options, condition);
    }
    rules
}

fn push(rules: &mut Vec<Value>, allow: bool, options: &Options, condition: Map<String, Value>) {
    let extra = if options.important { IMPORTANT } else { 0 };
    let (priority, action) = match &options.redirect {
        _ if options.whole_page => (ALLOW + extra, json!({ "type": "allowAllRequests" })),
        _ if allow => (ALLOW + extra, json!({ "type": "allow" })),
        Some(file) => {
            (REDIRECT + extra, json!({ "type": "redirect", "redirect": { "extensionPath": format!("/ersatz/{file}") } }))
        }
        None => (BLOCK + extra, json!({ "type": "block" })),
    };
    rules.push(json!({ "id": rules.len() + 1, "priority": priority, "action": action, "condition": condition }));
}

fn conditions(o: &Options) -> Map<String, Value> {
    let mut c = Map::new();
    let mut list = |name: &str, values: &[String]| {
        if !values.is_empty() {
            c.insert(name.into(), json!(values));
        }
    };
    list("initiatorDomains", &o.from);
    list("excludedInitiatorDomains", &o.not_from);
    list("requestDomains", &o.to);
    list("excludedRequestDomains", &o.not_to);
    list("requestMethods", &o.methods);
    if o.whole_page {
        c.insert("resourceTypes".into(), json!(["main_frame", "sub_frame"]));
    } else if !o.types.is_empty() {
        c.insert("resourceTypes".into(), json!(o.types));
    } else if !o.not_types.is_empty() {
        let mut not = o.not_types.clone();
        not.push("main_frame");
        c.insert("excludedResourceTypes".into(), json!(not));
    }
    if let Some(third) = o.party {
        c.insert("domainType".into(), json!(if third { "thirdParty" } else { "firstParty" }));
    }
    if o.match_case {
        c.insert("isUrlFilterCaseSensitive".into(), json!(true));
    }
    c
}

/// Die Regel, die eine `badfilter`-Zeile aufhebt.
fn without_badfilter(line: &str) -> Option<String> {
    let (pattern, options) = split_options(line)?;
    let rest: Vec<_> = options.split(',').filter(|o| *o != "badfilter").collect();
    (rest.len() < options.split(',').count())
        .then(|| if rest.is_empty() { pattern.to_string() } else { format!("{pattern}${}", rest.join(",")) })
}

fn split_options(line: &str) -> Option<(&str, &str)> {
    // Bei "/ausdruck/$optionen" darf ein "$" im Ausdruck nicht trennen.
    let from = if line.trim_start_matches("@@").starts_with('/') { line.rfind("/$").map_or(0, |i| i + 1) } else { 0 };
    let at = from + line[from..].rfind('$')?;
    let options = &line[at + 1..];
    let first = options.trim_start_matches('~').split([',', '=']).next()?;
    let name = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    (!first.is_empty() && first.chars().all(name)).then_some((&line[..at], options))
}

fn parse(line: &str, resources: &HashMap<String, String>, is_blocked: &impl Fn(&str, &str) -> bool) -> Option<Filter> {
    if line.starts_with(['!', '[', '#']) || ["##", "#@", "#?", "#$", "#%"].iter().any(|m| line.contains(m)) {
        return None;
    }
    let (allow, line) = line.strip_prefix("@@").map_or((false, line), |l| (true, l));
    let (pattern, raw) = split_options(line).unwrap_or((line, ""));
    if pattern.contains(char::is_whitespace) {
        return None;
    }
    let mut o = Options::default();
    let mut only_popup = false;
    for option in raw.split(',').map(str::trim).filter(|o| !o.is_empty()) {
        let (option, negated) = option.strip_prefix('~').map_or((option, false), |o| (o, true));
        let (name, value) = option.split_once('=').unwrap_or((option, ""));
        let kind = match name {
            "script" => "script",
            "image" => "image",
            "stylesheet" | "css" => "stylesheet",
            "object" | "object-subrequest" => "object",
            "xmlhttprequest" | "xhr" => "xmlhttprequest",
            "subdocument" | "frame" => "sub_frame",
            "ping" | "beacon" => "ping",
            "media" => "media",
            "font" => "font",
            "websocket" => "websocket",
            "other" => "other",
            _ => "",
        };
        if !kind.is_empty() {
            if negated { o.not_types.push(kind) } else { o.types.push(kind) }
            continue;
        }
        match name {
            "third-party" | "3p" | "strict3p" => o.party = Some(!negated),
            "first-party" | "1p" | "strict1p" => o.party = Some(negated),
            "domain" | "from" => domains(value, &mut o.from, &mut o.not_from)?,
            "to" => domains(value, &mut o.to, &mut o.not_to)?,
            "denyallow" => domains(value, &mut o.not_to, &mut Vec::new())?,
            "method" => o.methods.extend(value.split('|').map(str::to_ascii_lowercase)),
            "match-case" => o.match_case = !negated,
            "important" => o.important = true,
            "all" => {}
            "document" | "doc" if allow => o.whole_page = true,
            // Seiten selbst prüft Transit beim Aufrufen, Pop-ups beim Öffnen.
            "document" | "doc" => return None,
            "popup" | "popunder" => only_popup = true,
            "redirect" | "redirect-rule" if !allow => {
                let Some(file) = resources.get(value.split(':').next().unwrap_or("")).cloned() else {
                    // Ohne Ersatzdatei bleibt von "redirect" das Sperren übrig.
                    if name == "redirect" { continue } else { return None }
                };
                // "redirect-rule" gilt nur für Anfragen, die eine andere Regel sperrt.
                if name == "redirect-rule" && !sample(pattern).is_some_and(|url| is_blocked(&url, kind_for(&o))) {
                    return None;
                }
                o.redirect = Some(file);
            }
            _ => return None,
        }
    }
    if only_popup && o.types.is_empty() {
        return None;
    }
    if o.methods.iter().any(|m| m.starts_with('~')) || (!o.types.is_empty() && !o.not_types.is_empty()) {
        return None;
    }
    for list in [&mut o.from, &mut o.not_from, &mut o.to, &mut o.not_to] {
        list.sort();
        list.dedup();
    }
    o.types.sort_unstable();
    o.types.dedup();
    Some(Filter { allow, pattern: pattern.to_string(), options: o })
}

fn kind_for(o: &Options) -> &'static str {
    o.types.first().copied().unwrap_or("script")
}

/// Eine Adresse, auf die das Muster passt; nur für einfache Muster.
fn sample(pattern: &str) -> Option<String> {
    let rest = pattern.strip_prefix("||")?.trim_end_matches(['^', '|', '*']);
    (!rest.contains(['*', '^', '|'])).then(|| format!("https://{rest}"))
}

fn domains(value: &str, include: &mut Vec<String>, exclude: &mut Vec<String>) -> Option<()> {
    for domain in value.split('|') {
        let (domain, not) = domain.strip_prefix('~').map_or((domain, false), |d| (d, true));
        let list = if not { &mut *exclude } else { &mut *include };
        if let Some(name) = domain.strip_suffix(".*") {
            list.extend(ENDINGS.iter().map(|end| format!("{name}.{end}")));
        } else if is_host(domain) {
            list.push(domain.to_ascii_lowercase());
        } else {
            return None;
        }
    }
    Some(())
}

fn is_host(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('.')
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn plain_host(pattern: &str) -> Option<&str> {
    let host = pattern.strip_prefix("||")?.strip_suffix('^')?;
    (is_host(host) && host.contains('.')).then_some(host)
}

/// Chromium nutzt RE2: keine Rückverweise, kein Vor- und Zurückschauen.
fn simple_regex(expression: &str) -> bool {
    expression.is_ascii()
        && !expression.contains("(?")
        && !(1..=9).any(|n| expression.contains(&format!("\\{n}")))
        && expression.matches('{').count() <= 3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(list: &str) -> Vec<Value> {
        let files = HashMap::from([("noopjs".into(), "noop.js".into()), ("noop.js".into(), "noop.js".into())]);
        convert(&[list.into()], &files, |url, _| url.contains("gesperrt"))
    }

    #[test]
    fn plain_domains_are_merged() {
        let r = run("||b.com^\n||a.com^\n||c.com^$third-party\n! x\na.de##.x\n||a.com^");
        assert_eq!(r.len(), 2);
        assert_eq!(r[0]["condition"]["requestDomains"], json!(["a.com", "b.com"]));
        assert_eq!(r[1]["condition"]["domainType"], "thirdParty");
    }

    #[test]
    fn options_become_conditions() {
        let r = run("/ads/*$script,xhr,domain=x.de|~y.x.de,important\n@@||a.com/ok$image\n@@||bank.de^$document");
        let find = |t: &str| r.iter().find(|x| x["action"]["type"] == t).unwrap();
        assert_eq!(find("block")["condition"], json!({ "urlFilter": "/ads/", "resourceTypes": ["script", "xmlhttprequest"],
            "initiatorDomains": ["x.de"], "excludedInitiatorDomains": ["y.x.de"] }));
        assert_eq!((find("block")["priority"].as_u64(), find("allow")["priority"].as_u64()), (Some(4), Some(3)));
        assert_eq!(find("allowAllRequests")["condition"]["resourceTypes"], json!(["main_frame", "sub_frame"]));
    }

    #[test]
    fn what_cannot_be_expressed_is_left_out() {
        for line in [
            "||a.com^$csp=x", "||a.com^$removeparam=x", "||a.com^$popup", "||a.com^$document", "*", "||*x.com",
            "@@||a.com^$generichide", "||a.com/ä", "/a(?=b)/", "||a.com^$domain=/x/", "||weg.com^$script\n||weg.com^$script,badfilter",
        ] {
            assert!(run(line).is_empty(), "{line}: {:?}", run(line));
        }
    }

    #[test]
    fn redirects_need_a_file_and_a_block() {
        let to = |l: &str| run(l).first().map(|r| r["action"].clone());
        let file = json!({ "type": "redirect", "redirect": { "extensionPath": "/ersatz/noop.js" } });
        assert_eq!(to("||a.com/x.js$script,redirect=noopjs:10"), Some(file.clone()));
        assert_eq!(to("||gesperrt.com/x.js$script,redirect-rule=noop.js"), Some(file));
        assert_eq!(to("||frei.com/x.js$script,redirect-rule=noop.js"), None);
        assert_eq!(to("||a.com/x.js$script,redirect=fehlt.js"), Some(json!({ "type": "block" })));
        // "$" im regulären Ausdruck trennt keine Optionen ab.
        assert_eq!(run("/^https:\\/\\/a\\.com$/$script").len(), 1);
    }
}
