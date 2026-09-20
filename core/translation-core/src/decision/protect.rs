//! Parser-based protected-span detection (docs/06 step 3-4).
//!
//! Bounded, linear detectors over whitespace tokens. DOM/adapter hints
//! (annotated spans on the segment) always outrank these heuristics;
//! heuristics exist for adapters without structural signal (OCR, UIA,
//! ASR). Detection is a single left-to-right pass:
//!
//! 1. specific single-token detectors (URL/email/IP/UUID/version/hash/
//!    path/filename/flag/header/number/identifier),
//! 2. shell command grammar from a command vocabulary,
//! 3. math formula runs,
//! 4. code runs: consecutive code-shaped tokens joined by code
//!    punctuation (generics, signatures, key=value, selectors).

use crate::contract::segment::{ProtectedSpan, ProtectedSpanStrategy, ProtectedSpanType};

#[derive(Debug, Clone)]
pub struct Token {
    pub start: u32,
    pub end: u32,
    pub core_start: u32,
    pub core_end: u32,
    pub text: String,
}

const TRAIL_PUNCT: [char; 7] = ['.', ',', ';', ':', '!', '?', ')'];
const LEAD_PUNCT: [char; 4] = ['(', '"', '\'', '['];

pub fn tokenize(raw: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len()
            && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\r' || bytes[i] == b'\n')
        {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len()
            && bytes[i] != b' '
            && bytes[i] != b'\t'
            && bytes[i] != b'\r'
            && bytes[i] != b'\n'
        {
            i += 1;
        }
        let end = i;
        let text = &raw[start..end];
        let trimmed = text
            .trim_end_matches(|c| TRAIL_PUNCT.contains(&c))
            .trim_start_matches(|c| LEAD_PUNCT.contains(&c));
        let lead = text.len() - text.trim_start_matches(|c| LEAD_PUNCT.contains(&c)).len();
        let core_start = (start + lead) as u32;
        let core_end = core_start + trimmed.len() as u32;
        out.push(Token {
            start: start as u32,
            end: end as u32,
            core_start,
            core_end,
            text: trimmed.to_string(),
        });
    }
    out
}

#[derive(Debug, Clone)]
pub struct DetectedSpan {
    pub start_byte: u32,
    pub end_byte: u32,
    pub span_type: ProtectedSpanType,
    pub original: String,
    pub evidence: &'static str,
}

pub fn detect_spans(raw: &str) -> Vec<DetectedSpan> {
    let tokens = tokenize(raw);
    let mut spans: Vec<DetectedSpan> = Vec::new();
    let mut i = 0usize;

    while i < tokens.len() {
        let tok = &tokens[i];
        let t = tok.text.as_str();
        if t.is_empty() {
            i += 1;
            continue;
        }

        // --- Shell commands ---
        if command_starts(&tokens, i) {
            let end = scan_command(&tokens, i);
            let last = &tokens[end - 1];
            let span_text = &raw[tok.core_start as usize..last.core_end as usize];
            spans.push(DetectedSpan {
                start_byte: tok.core_start,
                end_byte: last.core_end,
                span_type: ProtectedSpanType::Command,
                original: span_text.to_string(),
                evidence: "shell-grammar",
            });
            i = end;
            continue;
        }

        // --- Formulas ---
        {
            // Core text trims a trailing ')' ("sigmoid(z)."), so mathy
            // detection runs against the punct-trimmed raw token.
            let eff = &raw[tok.core_start as usize..tok.end as usize]
                .trim_end_matches(['.', ',', ';', ':']);
            if is_mathy(eff) {
                let (end, ok) = scan_formula(&tokens, i);
                // A backward prefix like "E =" may itself supply the '='.
                let mut begin = i;
                while begin > 0 {
                    let prev = tokens[begin - 1].text.as_str();
                    let is_prefix = (prev.len() == 1
                        && prev.chars().next().unwrap().is_ascii_alphabetic())
                        || is_operator_word(prev);
                    if is_prefix && i - begin < 2 {
                        begin -= 1;
                    } else {
                        break;
                    }
                }
                let prefix_eq = begin < i && tokens[begin..i].iter().any(|x| x.text.contains('='));
                if ok || prefix_eq {
                    let first = &tokens[begin];
                    let last = &tokens[end - 1];
                    let span_text = &raw[first.core_start as usize..last.core_end as usize];
                    spans.push(DetectedSpan {
                        start_byte: first.core_start,
                        end_byte: last.core_end,
                        span_type: ProtectedSpanType::Formula,
                        original: span_text.to_string(),
                        evidence: "math-grammar",
                    });
                    i = end;
                    continue;
                }
            }
        }

        // --- Balanced call inside one raw token: the trailing ')' was
        // trimmed from core text (iter().map(f).collect()). ---
        {
            let raw_tok = &raw[tok.start as usize..tok.end as usize];
            if raw_tok.contains('(') && raw_tok.contains(')') && t.contains('(') {
                // End at the raw ')' position, skipping sentence punct.
                let trimmed_raw = raw_tok.trim_end_matches(['.', ',', ';']);
                spans.push(DetectedSpan {
                    start_byte: tok.core_start,
                    end_byte: (tok.start as usize + trimmed_raw.len()) as u32,
                    span_type: ProtectedSpanType::InlineCode,
                    original: raw[tok.core_start as usize..tok.start as usize + trimmed_raw.len()]
                        .to_string(),
                    evidence: "call-grammar",
                });
                i += 1;
                continue;
            }
        }

        // --- Self-closed call: '(' and ')' inside one raw token
        // (getUserById(42)) — core text trimmed the trailing ')'.
        if t.contains('(') && !t.contains(')') {
            let raw_tok = &raw[tok.start as usize..tok.end as usize];
            if let Some(p) = raw_tok.find(')') {
                let close = tok.start as usize + p + 1;
                let span_text = &raw[tok.core_start as usize..close];
                spans.push(DetectedSpan {
                    start_byte: tok.core_start,
                    end_byte: close as u32,
                    span_type: ProtectedSpanType::InlineCode,
                    original: span_text.to_string(),
                    evidence: "call-grammar",
                });
                i += 1;
                continue;
            }
        }

        // --- Unbalanced paren: function-call / math start; consume to
        // the token that closes the paren (bounded). Note: the core
        // text trims trailing ')' so the raw token range is what counts.
        if t.contains('(')
            && !t.contains(')')
            && t.chars()
                .next()
                .map(|c| c.is_ascii_alphanumeric())
                .unwrap_or(false)
        {
            let mut end = i + 1;
            let mut closed = false;
            while end < tokens.len() && end <= i + 12 {
                let nt = tokens[end].text.as_str();
                let raw_tok = &raw[tokens[end].start as usize..tokens[end].end as usize];
                let closes = raw_tok
                    .trim_end_matches(['.', ',', ';', ':'])
                    .ends_with(')');
                if closes || nt.contains(')') && !nt.contains('(') {
                    closed = true;
                    end += 1;
                    break;
                }
                if STOPWORDS.contains(&nt.to_ascii_lowercase().as_str()) && nt.len() > 2 {
                    break;
                }
                end += 1;
            }
            if closed {
                let last = &tokens[end - 1];
                // Include the closing paren (trimmed from core text).
                let raw_last = &raw[last.start as usize..last.end as usize];
                let close_off = last.start as usize + raw_last.find(')').unwrap_or(0) + 1;
                let span_text = &raw[tok.core_start as usize..close_off];
                spans.push(DetectedSpan {
                    start_byte: tok.core_start,
                    end_byte: close_off as u32,
                    span_type: ProtectedSpanType::InlineCode,
                    original: span_text.to_string(),
                    evidence: "call-grammar",
                });
                i = end;
                continue;
            }
        }

        // --- Code runs: consecutive code-shaped tokens. Runs come
        // BEFORE single-token classification so multi-token technical
        // fragments (POST /v1/render, SELECT count(*)) stay whole; lone
        // strong tokens fall through to the specific classifiers. ---
        let mut strength = code_strength(t, i == 0);
        // Header-shaped tokens ("Authorization:") upgrade to strong:
        // the trailing colon lives in the raw token only.
        if strength == CodeStrength::Weak
            && raw[tok.start as usize..tok.end as usize].ends_with(':')
            && t.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        {
            strength = CodeStrength::Strong;
        }
        if strength == CodeStrength::Strong {
            let end = scan_code_run(&tokens, i, i == 0);
            if end - i >= 2 {
                let last = &tokens[end - 1];
                let span_text = &raw[tok.core_start as usize..last.core_end as usize];
                spans.push(DetectedSpan {
                    start_byte: tok.core_start,
                    end_byte: last.core_end,
                    span_type: ProtectedSpanType::InlineCode,
                    original: span_text.to_string(),
                    evidence: "code-run",
                });
                i = end;
                continue;
            }
        }

        // --- "class User" pattern: PascalCase right after a
        // declaration keyword is a type name. ---
        if i > 0 && DECL_KEYWORDS.contains(&tokens[i - 1].text.as_str()) && {
            let prev = tokens[i - 1].text.as_str();
            let _ = prev;
            code_strength(t, false) == CodeStrength::Weak
                && t.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        } {
            spans.push(DetectedSpan {
                start_byte: tok.core_start,
                end_byte: tok.core_end,
                span_type: ProtectedSpanType::ClassName,
                original: t.to_string(),
                evidence: "decl-type",
            });
            i += 1;
            continue;
        }

        // --- Number followed by a unit token: protect the PAIR as one
        // span ("8 GB", "2.0 GHz", "310 MB"). Covering only the number
        // let the model translate the unit ("GHz" -> "千赫"), corrupting
        // technical values (P3 fixture 07). A unit suffix legitimizes
        // even bare 1-2 digit numbers ("8 GB") that is_number_token
        // otherwise treats as prose ordinals. ---
        if is_number_token(t) || {
            // Bare decimal number (digits, optional . , grouping).
            let core = t
                .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%')
                .replace('_', "");
            !core.is_empty()
                && core.bytes().all(|b| b.is_ascii_digit() || b == b'.' || b == b',')
                && core.bytes().any(|b| b.is_ascii_digit())
        } {
            if let Some(next) = tokens.get(i + 1) {
                let n = next.text.as_str();
                const UNITS: &[&str] = &[
                    "GB", "MB", "KB", "TB", "ms", "s", "h", "m", "GHz", "MHz", "kHz", "Hz",
                    "kHz", "THz", "px", "pt", "°C", "°F", "K", "kbps", "Mbps", "Gbps", "TB/s",
                    "GB/s", "MB/s", "GHz/s", "FPS", "fps", "dpi", "PPI", "ppi", "W", "kW",
                    "V", "mA", "mAh", "Ah", "Ω", "cores", "vCPU", "x", "hours", "days",
                    "minutes", "seconds", "weeks", "months", "years", "Jan", "Feb", "Mar",
                    "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
                ];
                if UNITS.contains(&n) {
                    let span_text = &raw[tok.core_start as usize..next.core_end as usize];
                    spans.push(DetectedSpan {
                        start_byte: tok.core_start,
                        end_byte: next.core_end,
                        span_type: ProtectedSpanType::Number,
                        original: span_text.to_string(),
                        evidence: "number-with-unit",
                    });
                    i += 2;
                    continue;
                }
            }
        }

        // --- Specific single-token detectors ---
        if let Some(kind) = classify_token(t) {
            spans.push(DetectedSpan {
                start_byte: tok.core_start,
                end_byte: tok.core_end,
                span_type: kind,
                original: t.to_string(),
                evidence: "lexical-parser",
            });
            i += 1;
            continue;
        }

        // --- Keyboard keys only when a press/hold verb precedes. ---
        if matches!(t, "Shift" | "Enter" | "Esc" | "Tab" | "Space" | "Backspace") && i > 0 {
            let prev = tokens[i - 1].text.to_ascii_lowercase();
            if ["press", "hold", "hit", "tap", "type"].contains(&prev.as_str()) {
                spans.push(DetectedSpan {
                    start_byte: tok.core_start,
                    end_byte: tok.core_end,
                    span_type: ProtectedSpanType::InlineCode,
                    original: t.to_string(),
                    evidence: "key-with-verb",
                });
                i += 1;
                continue;
            }
        }

        // --- Lone strong token with no detector hit and no run: not a
        // span (bare keywords/ALLCAPS in prose stay translatable). ---
        if strength == CodeStrength::Strong {
            i += 1;
            continue;
        }

        i += 1;
    }

    // Recover structural trailing characters the core trim removed
    // (path slash, closing paren) — bounded, and the original must
    // stay inside the raw text.
    for sp in &mut spans {
        let mut end = sp.end_byte as usize;
        let raw_b = raw.as_bytes();
        let mut extra = 0;
        let can_semi = matches!(
            sp.span_type,
            ProtectedSpanType::InlineCode | ProtectedSpanType::Command
        );
        while end < raw_b.len() && extra < 3 {
            let c = raw_b[end];
            if c == b')' || c == b'/' || (c == b';' && can_semi) {
                end += 1;
                extra += 1;
            } else {
                break;
            }
        }
        if end != sp.end_byte as usize {
            sp.original = raw[sp.start_byte as usize..end].to_string();
            sp.end_byte = end as u32;
        }
    }
    spans.sort_by_key(|s| (s.start_byte, s.end_byte));
    spans
}

// ---------------------------------------------------------------------------
// Command grammar
// ---------------------------------------------------------------------------

const COMMANDS: &[&str] = &[
    "git",
    "npm",
    "npx",
    "yarn",
    "pnpm",
    "cargo",
    "rustup",
    "rustc",
    "docker",
    "podman",
    "kubectl",
    "helm",
    "terraform",
    "ansible",
    "make",
    "cmake",
    "ninja",
    "python",
    "python3",
    "pip",
    "pip3",
    "virtualenv",
    "conda",
    "sudo",
    "apt",
    "apt-get",
    "dnf",
    "yum",
    "brew",
    "systemctl",
    "journalctl",
    "service",
    "curl",
    "wget",
    "ssh",
    "scp",
    "sftp",
    "rsync",
    "tar",
    "gzip",
    "gunzip",
    "zip",
    "unzip",
    "7z",
    "chmod",
    "chown",
    "ls",
    "cd",
    "pwd",
    "cp",
    "mv",
    "rm",
    "mkdir",
    "rmdir",
    "touch",
    "cat",
    "less",
    "more",
    "head",
    "tail",
    "grep",
    "rg",
    "find",
    "awk",
    "sed",
    "sort",
    "uniq",
    "wc",
    "xargs",
    "which",
    "where",
    "echo",
    "printf",
    "export",
    "source",
    "alias",
    "env",
    "printenv",
    "gpg",
    "openssl",
    "ffmpeg",
    "ffprobe",
    "dotnet",
    "java",
    "javac",
    "jar",
    "mvn",
    "gradle",
    "go",
    "gcc",
    "clang",
    "cl",
    "msbuild",
    "wsl",
    "az",
    "gcloud",
    "aws",
    "firebase",
    "vercel",
    "netlify",
    "kind",
    "minikube",
    "vagrant",
    "vite",
    "vitest",
    "jest",
    "mocha",
    "pytest",
    "tox",
    "mkdocs",
    "sphinx",
    "doxygen",
    "uniffi-bindgen",
    "wasm-pack",
    "wasm-bindgen",
    "black",
    "ruff",
    "eslint",
    "prettier",
    "clang-format",
    "sqlcmd",
    "psql",
    "mysql",
    "ping",
    "arp",
    "netstat",
    "ifconfig",
    "traceroute",
    "dig",
    "nslookup",
    "ip",
];

const SUBCOMMANDS: &[&str] = &[
    "install",
    "uninstall",
    "update",
    "upgrade",
    "add",
    "remove",
    "create",
    "init",
    "new",
    "build",
    "rebuild",
    "test",
    "run",
    "exec",
    "start",
    "stop",
    "restart",
    "status",
    "logs",
    "push",
    "pull",
    "fetch",
    "clone",
    "commit",
    "merge",
    "rebase",
    "reset",
    "checkout",
    "branch",
    "tag",
    "stash",
    "cherry-pick",
    "revert",
    "clean",
    "diff",
    "apply",
    "up",
    "down",
    "ps",
    "images",
    "volume",
    "network",
    "compose",
    "container",
    "service",
    "config",
    "get",
    "describe",
    "edit",
    "delete",
    "del",
    "list",
    "watch",
    "serve",
    "dev",
    "preview",
    "publish",
    "pack",
    "restore",
    "format",
    "lint",
    "check",
    "fix",
    "audit",
    "login",
    "logout",
    "whoami",
    "version",
    "info",
    "docs",
    "generate",
    "gen",
    "migrate",
    "seed",
    "deploy",
    "rollback",
    "scale",
    "port-forward",
    "top",
    "cp",
    "mv",
    "wait",
    "sleep",
    "kill",
    "help",
    "completion",
    "search",
    "show",
    "prune",
    "stats",
    "inspect",
    "attach",
    "enter",
    "sync",
    "link",
    "unlink",
    "optimize",
    "verify",
    "sign",
    "bench",
    "tree",
    "graph",
    "record",
    "replay",
    "shell",
];

const STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "then", "else", "when", "while", "before", "after",
    "above", "below", "in", "out", "on", "off", "over", "under", "again", "further", "once",
    "here", "there", "all", "any", "both", "each", "few", "more", "most", "other", "some", "such",
    "nor", "not", "only", "own", "same", "so", "than", "too", "very", "can", "will", "just",
    "should", "now", "is", "are", "was", "were", "be", "been", "being", "have", "has", "had", "do",
    "does", "did", "would", "could", "might", "must", "shall", "may", "this", "that", "these",
    "those", "i", "you", "he", "she", "it", "we", "they", "them", "his", "her", "its", "our",
    "from", "with", "for", "to", "of", "at", "by", "about", "into", "through", "during", "without",
    "within", "between", "against", "your", "their", "first", "next", "where", "why", "how",
    "what", "which", "who", "whom", "one", "two", "three", "please", "thanks", "yes", "no",
];

/// Commands that are also ordinary English words: they only count in
/// original lowercase and when an argument/subcommand follows.
const AMBIGUOUS_COMMANDS: &[&str] = &[
    "source", "echo", "find", "export", "which", "where", "sort", "touch", "sleep", "wait", "kill",
    "enter", "pass", "sign", "link", "cat", "ip", "service", "ping", "dig", "make", "more", "less",
    "go",
];

fn is_command_word(t: &str) -> bool {
    COMMANDS.contains(&t.to_ascii_lowercase().as_str())
}

/// True when the token at `idx` plausibly starts a command even for
/// ambiguous vocabulary (requires an argument-ish successor).
fn command_starts(tokens: &[Token], idx: usize) -> bool {
    let t = tokens[idx].text.as_str();
    if !is_command_word(t) {
        return false;
    }
    if !AMBIGUOUS_COMMANDS.contains(&t.to_ascii_lowercase().as_str()) {
        return true;
    }
    // Ambiguous: original token must be lowercase (not sentence-case).
    if t.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) {
        return false;
    }
    tokens.get(idx + 1).is_some_and(|n| {
        let nt = n.text.as_str();
        is_flagish(nt) || is_subcommand(nt) || looks_like_arg(nt) || is_command_word(nt)
    })
}

fn is_subcommand(t: &str) -> bool {
    SUBCOMMANDS.contains(&t.to_ascii_lowercase().as_str())
}

fn is_flagish(t: &str) -> bool {
    (t.starts_with("--") && t.len() > 2)
        || (t.starts_with('-')
            && t.len() > 1
            && t[1..]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'=' || b == b'.'))
}

fn is_joiner(t: &str) -> bool {
    matches!(t, "&&" | "||" | "|" | "&" | ";" | ">>" | "2>")
}

/// Scan a command starting at `start`; returns the exclusive end index.
fn scan_command(tokens: &[Token], start: usize) -> usize {
    let mut end = start + 1;
    while end < tokens.len() {
        let t = tokens[end].text.as_str();
        if is_joiner(t) {
            let next = tokens.get(end + 1).map(|x| x.text.as_str());
            let continues = next
                .map(|n| {
                    is_command_word(n) || is_subcommand(n) || is_flagish(n) || looks_like_arg(n)
                })
                .unwrap_or(false);
            if continues {
                end += 2;
                continue;
            }
            break;
        }
        if is_flagish(t) || is_subcommand(t) || is_command_word(t) || looks_like_arg(t) {
            end += 1;
            continue;
        }
        if is_bare_command_word(t) {
            end += 1;
            continue;
        }
        break;
    }
    end
}

/// Bare lowercase words that may continue commands (refs, names) but
/// never begin them; excludes common English words.
fn is_bare_command_word(t: &str) -> bool {
    !STOPWORDS.contains(&t.to_ascii_lowercase().as_str())
        && !is_common_english_word(t)
        && t.chars()
            .next()
            .map(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            .unwrap_or(false)
        && t.len() > 1
        && !t.contains('\'')
}

fn is_common_english_word(t: &str) -> bool {
    const COMMON: &[&str] = &[
        "project", "server", "client", "data", "text", "value", "error", "warning", "time", "work",
        "works", "working", "need", "needs", "needed", "make", "made", "take", "took", "give",
        "gave", "know", "use", "used", "using", "user", "users", "name", "names", "home", "page",
        "pages", "list", "item", "items", "last", "them", "they", "there", "here", "very", "just",
        "like", "also", "some", "more", "most", "many", "much", "than", "then", "when", "where",
        "what", "which", "while", "these", "those", "into", "onto", "upon", "each", "every", "any",
        "both", "none", "open", "close", "start", "stop", "see", "seen", "get", "got", "put",
        "set", "let", "run", "ran", "new", "old", "big", "small", "good", "bad", "best", "type",
        "kind", "part", "file", "files", "line", "lines", "code", "test", "tests", "next", "call",
        "called", "find", "found", "keep", "kept", "left", "right", "want", "wants", "think",
        "thing", "things", "week", "day", "days", "month", "year", "years", "morning", "night",
    ];
    COMMON.contains(&t.to_lowercase().as_str())
}

fn looks_like_arg(t: &str) -> bool {
    if t.is_empty() {
        return false;
    }
    t.contains('/')
        || t.contains('\\')
        || (t.contains('=') && !t.contains("==") && !t.starts_with('='))
        || t.starts_with('$')
        || t.starts_with('<')
        || t.starts_with('\'')
        || t.starts_with('"')
        || t.starts_with('#')
        || t.starts_with('{')
        || t.starts_with('[')
        || t.starts_with('@')
        || (t.bytes().all(|b| b.is_ascii_digit() || b == b',')
            && t.bytes().any(|b| b.is_ascii_digit()))
        || is_version(t)
        || is_number_token(t)
        || (t.contains(':') && !t.contains("://") && t.len() <= 32)
        || is_filename(t)
}

// ---------------------------------------------------------------------------
// Formula grammar
// ---------------------------------------------------------------------------

fn is_mathy(t: &str) -> bool {
    t.contains('^')
        || t.contains("_{")
        || t.starts_with('\\')
        || matches!(
            t,
            "softmax"
                | "sigmoid"
                | "sqrt"
                | "sum"
                | "log"
                | "exp"
                | "sin"
                | "cos"
                | "tan"
                | "avg"
                | "max"
                | "min"
                | "lim"
                | "grad"
                | "norm"
                | "entropy"
        )
        || (t.ends_with(')') && t.contains('(') && t.chars().any(|c| "^_{}".contains(c)))
        || (t.ends_with(')')
            && t.split('(')
                .next()
                .map(|n| {
                    matches!(
                        n,
                        "softmax"
                            | "sigmoid"
                            | "sqrt"
                            | "log"
                            | "exp"
                            | "sin"
                            | "cos"
                            | "tan"
                            | "avg"
                            | "max"
                            | "min"
                    )
                })
                .unwrap_or(false))
}

fn is_operator_word(t: &str) -> bool {
    matches!(
        t,
        "=" | "+"
            | "-"
            | "*"
            | "/"
            | "<"
            | ">"
            | "<="
            | ">="
            | "=="
            | "!="
            | "+="
            | "-="
            | "^"
            | "%"
            | "e"
    )
}

/// Scan a formula run; ok=true when the run contains '=' or >=2 mathy
/// tokens.
fn scan_formula(tokens: &[Token], start: usize) -> (usize, bool) {
    let mut end = start + 1;
    let mut mathy = 1usize;
    let mut has_eq = tokens[start].text.contains('=');
    while end < tokens.len() {
        let t = tokens[end].text.as_str();
        if is_mathy(t) {
            mathy += 1;
            if t.contains('=') {
                has_eq = true;
            }
            end += 1;
            continue;
        }
        if is_operator_word(t)
            || t.chars().all(|c| c.is_ascii_digit() || c == '.')
            || (t
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_(){}^/*+-.".contains(c))
                && t.len() <= 16
                && !is_common_english_word(t)
                && !STOPWORDS.contains(&t.to_ascii_lowercase().as_str()))
        {
            if t.contains('=') {
                has_eq = true;
            }
            end += 1;
            continue;
        }
        break;
    }
    (end, has_eq || mathy >= 2)
}

// ---------------------------------------------------------------------------
// Code-shape runs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CodeStrength {
    None,
    Weak,
    Strong,
}

const CODE_KEYWORDS: &[&str] = &[
    "impl",
    "trait",
    "fn",
    "pub",
    "struct",
    "enum",
    "match",
    "where",
    "as",
    "const",
    "let",
    "mut",
    "ref",
    "dyn",
    "async",
    "await",
    "return",
    "type",
    "mod",
    "crate",
    "super",
    "extern",
    "unsafe",
    "move",
    "static",
    "interface",
    "extends",
    "implements",
    "package",
    "import",
    "class",
    "void",
    "GET",
    "POST",
    "PUT",
    "DELETE",
    "PATCH",
    "HEAD",
    "OPTIONS",
    "SELECT",
    "FROM",
    "WHERE",
    "INSERT",
    "INTO",
    "defer",
    "func",
    "chan",
    "var",
    "nil",
    "range",
    "VALUES",
    "UPDATE",
    "DELETE",
    "JOIN",
    "GROUP",
    "LIMIT",
    "HAVING",
    "DISTINCT",
    "ON",
    "CONFLICT",
    "EXCLUDED",
    "SET",
    "NULL",
    "TRUE",
    "FALSE",
];

const STD_STREAMS: &[&str] = &["stdin", "stdout", "stderr"];

/// Declaration keywords: absorbed into runs, never start them.
const DECL_KEYWORDS: &[&str] = &[
    "struct",
    "class",
    "interface",
    "impl",
    "trait",
    "enum",
    "fn",
    "mod",
    "package",
    "extends",
    "implements",
];

const CAPS_ALLOWLIST: &[&str] = &[
    "OK", "YES", "NO", "FAQ", "START", "STOP", "SUBMIT", "CANCEL", "SAVE", "HOME", "END", "TOP",
    "FAQS", "WIP", "TODO",
];

/// Common tech acronyms that read as prose vocabulary, not identifiers.
/// They stay translatable unless directly assigned (`NAME = ...`).
const ACRONYM_PROSE: &[&str] = &[
    "SDK", "API", "RAM", "CSS", "UTC", "JSON", "HTTP", "HTML", "CPU", "GPU", "PDF", "XML", "ERROR",
    "WARN", "INFO", "DEBUG", "SSID", "LAN", "WAN",
];

/// Mixed-case tech words that read as product names, not identifiers.
const PROSE_TECH: &[&str] = &[
    "IPv4",
    "IPv6",
    "Wi-Fi",
    "Bluetooth",
    "macOS",
    "iOS",
    "iPad",
    "iPhone",
    "GitHub",
    "GitLab",
    "YouTube",
    "WhatsApp",
    "JavaScript",
    "TypeScript",
];

fn code_strength(t: &str, sentence_start: bool) -> CodeStrength {
    if t.is_empty() {
        return CodeStrength::None;
    }
    // Code punctuation (excluding bare <> which appear in menu paths).
    if t.chars().any(|c| "{}()[]#$%&*/\\=;@`~".contains(c))
        || t.contains("::")
        || t.contains("->")
        || t.contains("=>")
    {
        return CodeStrength::Strong;
    }
    // Angle brackets attached to identifiers: generics (Iterator<Item).
    if (t.contains('<') || t.contains('>')) && t.chars().any(|c| c.is_ascii_alphanumeric()) {
        return CodeStrength::Strong;
    }
    if t.starts_with('#') || t.starts_with('@') {
        return CodeStrength::Strong;
    }
    if t.starts_with("--") && t.len() > 2 {
        return CodeStrength::Strong;
    }
    if DECL_KEYWORDS.contains(&t) {
        // Declaration keywords absorb into runs but never start one
        // ("struct implements Iterator<Item...").
        return CodeStrength::Weak;
    }
    if CODE_KEYWORDS.contains(&t) {
        return CodeStrength::Strong;
    }
    // CSS selector / dotted-brand tokens.
    if (t.starts_with('.') || t.starts_with('#')) && t.len() > 1 {
        return CodeStrength::Strong;
    }
    // Numeric tokens join code runs (".NET 10.0", "HTTP/2").
    if is_version(t) || is_hash_like(t) {
        return CodeStrength::Strong;
    }
    if STD_STREAMS.contains(&t) {
        return CodeStrength::Strong;
    }
    let alnum = t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !alnum {
        return CodeStrength::None;
    }
    // ALL-CAPS identifiers (2+ chars, not UI allowlist).
    if t.len() >= 2
        && !CAPS_ALLOWLIST.contains(&t)
        && !ACRONYM_PROSE.contains(&t)
        && t.bytes()
            .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit())
        && (t.contains('_') || t.len() >= 3)
    {
        return CodeStrength::Strong;
    }
    // snake_case with lowercase.
    if t.contains('_') && t.chars().any(|c| c.is_ascii_lowercase()) && t.len() >= 3 {
        return CodeStrength::Strong;
    }
    // camelCase.
    if t.chars()
        .next()
        .map(|c| c.is_ascii_lowercase())
        .unwrap_or(false)
        && t.chars().skip(1).any(|c| c.is_ascii_uppercase())
    {
        return CodeStrength::Strong;
    }
    // PascalCase: weak — sentence-initial words share the shape.
    if t.chars()
        .next()
        .map(|c| c.is_ascii_uppercase())
        .unwrap_or(false)
        && t.chars().skip(1).any(|c| c.is_ascii_lowercase())
        && t.len() >= 2
        && !sentence_start
    {
        return CodeStrength::Weak;
    }
    CodeStrength::None
}

fn scan_code_run(tokens: &[Token], start: usize, sentence_start: bool) -> usize {
    let mut end = start + 1;
    let mut strong_count = 1usize; // caller checked start is strong
    let mut weak_run = 0usize;
    while end < tokens.len() {
        let t = tokens[end].text.as_str();
        // Sentence boundary resets: token after . ! ? starts a new
        // sentence, its capitalization is weak.
        let prev_ends_sentence = tokens[end - 1].text.ends_with(['.', '!', '?'])
            || tokens[end - 1].end == tokens[end - 1].core_end
                && raw_prev_ends_sentence(tokens, end - 1);
        let _ = sentence_start;
        let strength = code_strength(t, prev_ends_sentence);
        match strength {
            CodeStrength::Strong => {
                strong_count += 1;
                weak_run = 0;
                end += 1;
            }
            CodeStrength::Weak => {
                if weak_run == 0 && strong_count >= 1 {
                    weak_run += 1;
                    end += 1;
                } else {
                    break;
                }
            }
            CodeStrength::None => break,
        }
    }
    // Trim trailing weak tokens not followed by a strong one.
    while end > start + 1
        && code_strength(&tokens[end - 1].text, false) == CodeStrength::Weak
        && weak_run > 0
    {
        end -= 1;
        weak_run -= 1;
    }
    if strong_count >= 1 && end > start + 1 {
        end
    } else {
        start + 1
    }
}

fn raw_prev_ends_sentence(tokens: &[Token], idx: usize) -> bool {
    // The raw token (not core-trimmed) ends with sentence punctuation.
    tokens[idx].end == tokens[idx].core_end && tokens[idx].text.ends_with(['.', '!', '?'])
}

// ---------------------------------------------------------------------------
// Single-token classifiers
// ---------------------------------------------------------------------------

fn classify_token(t: &str) -> Option<ProtectedSpanType> {
    if contains_scheme(t) {
        return Some(ProtectedSpanType::Url);
    }
    if is_email(t) {
        return Some(ProtectedSpanType::Email);
    }
    if is_ipv4(t) || is_ipv6(t) || is_cidr(t) {
        return Some(ProtectedSpanType::IpAddress);
    }
    if is_uuid(t) {
        return Some(ProtectedSpanType::Uuid);
    }
    if is_version(t) {
        return Some(ProtectedSpanType::Version);
    }
    if t.starts_with("sha256:") || t.starts_with("sha1:") || t.starts_with("md5:") {
        return Some(ProtectedSpanType::Hash);
    }
    if is_hash_like(t) {
        return Some(ProtectedSpanType::Hash);
    }
    if is_path(t) {
        return Some(ProtectedSpanType::Path);
    }
    if is_filename(t) {
        return Some(ProtectedSpanType::Path);
    }
    if is_number_token(t) {
        return Some(ProtectedSpanType::Number);
    }
    if is_flagish(t) {
        return Some(ProtectedSpanType::InlineCode);
    }
    if is_keyish(t) {
        return Some(ProtectedSpanType::VariableName);
    }
    if t.starts_with("Ctrl+") || t.starts_with("Cmd+") || t.starts_with("Alt+") {
        return Some(ProtectedSpanType::InlineCode);
    }
    // Shift/Enter/Esc/Tab handled at call site (verb context needed).
    if t.ends_with(')') && t.contains('(') {
        return Some(ProtectedSpanType::InlineCode);
    }
    if t.starts_with('^') && t.ends_with('$') && t.len() > 2 {
        return Some(ProtectedSpanType::InlineCode);
    }
    if t.contains("::") || t.contains("->") || t.contains("=>") {
        return Some(ProtectedSpanType::InlineCode);
    }
    if t.starts_with('@') && t.len() > 1 {
        return Some(ProtectedSpanType::ApiName);
    }
    if t.starts_with("#[") && t.contains(']') {
        return Some(ProtectedSpanType::InlineCode);
    }
    // Generic type shape: alnum with < or > (Option<T>).
    if t.chars().any(|c| c == '<' || c == '>') && t.chars().any(|c| c.is_ascii_alphanumeric()) {
        return Some(ProtectedSpanType::ClassName);
    }
    // Dotted brands: .NET, .env-style.
    if t.starts_with('.') && t.len() >= 2 && t[1..].chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some(ProtectedSpanType::Other);
    }
    // Package names: lombok.Getter, org.example.core.
    if t.matches('.').count() >= 1
        && !t.starts_with('.')
        && !t.ends_with('.')
        && t.split('.').all(|seg| {
            !seg.is_empty() && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        && t.chars()
            .next()
            .map(|c| c.is_ascii_lowercase())
            .unwrap_or(false)
    {
        return Some(ProtectedSpanType::PackageName);
    }
    // Bare domains: cdn.example.net (2+ labels, alpha TLD).
    if is_domain(t) {
        return Some(ProtectedSpanType::Domain);
    }
    if STD_STREAMS.contains(&t) {
        return Some(ProtectedSpanType::VariableName);
    }
    // CSS selectors: .sidebar, #app.
    if (t.starts_with('.') || t.starts_with('#')) && t.len() > 1 {
        return Some(ProtectedSpanType::InlineCode);
    }
    // Spreadsheet refs (sheet1!A1:B2) and other bang-qualified tokens.
    if t.contains('!')
        && t.chars().any(|c| c.is_ascii_alphanumeric())
        && !t.contains(char::is_whitespace)
    {
        return Some(ProtectedSpanType::InlineCode);
    }
    // Key=value assignments (GRADLE_HOME=..., Server=db01;...).
    if t.contains('=') && !t.contains("==") && !t.starts_with('=') {
        let (k, _) = t.split_once('=').unwrap();
        if k.len() >= 2 && !k.contains(char::is_whitespace) {
            return Some(ProtectedSpanType::InlineCode);
        }
    }
    // snake_case identifiers (user_events, audio_start_ms).
    if t.len() >= 3
        && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && t.contains('_')
        && t.chars().any(|c| c.is_ascii_lowercase())
    {
        return Some(ProtectedSpanType::VariableName);
    }
    // Mixed-case identifiers with digits (W32Time, UTF16Str).
    if !PROSE_TECH.contains(&t)
        && t.chars().any(|c| c.is_ascii_digit())
        && t.chars().any(|c| c.is_ascii_uppercase())
        && t.chars().any(|c| c.is_ascii_lowercase())
        && t.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return Some(ProtectedSpanType::VariableName);
    }
    // Hyphenated header style (X-Request-Id): parts each start
    // uppercase, no spaces.
    if !PROSE_TECH.contains(&t)
        && t.matches('-').count() >= 1
        && t.split('-')
            .all(|p| !p.is_empty() && p.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
        && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && t.chars().any(|c| c.is_ascii_lowercase())
    {
        return Some(ProtectedSpanType::VariableName);
    }
    // Lowercase multi-hyphen package ids (opus-mt-en-zh).
    if t.matches('-').count() >= 2
        && t.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && t.chars().next().is_some_and(|c| c.is_ascii_lowercase())
    {
        return Some(ProtectedSpanType::PackageName);
    }
    // Hyphenated product/model ids (HP-LaserJet-4050, nginx:1.27-alpine).
    if t.matches('-').count() >= 1
        && t.chars().any(|c| c.is_ascii_digit())
        && !t.contains(' ')
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ':' || c == '.')
    {
        return Some(ProtectedSpanType::Other);
    }
    None
}

fn contains_scheme(t: &str) -> bool {
    const SCHEMES: &[&str] = &[
        "http://",
        "https://",
        "ws://",
        "wss://",
        "ftp://",
        "ftps://",
        "file://",
        "chrome://",
        "about:",
        "unix://",
        "gs://",
        "s3://",
        "postgres://",
        "mysql://",
        "mongodb://",
        "redis://",
        "ssh://",
        "ldap://",
        "ldaps://",
        "mailto:",
        "git@",
    ];
    SCHEMES.iter().any(|s| t.starts_with(s))
}

fn is_domain(t: &str) -> bool {
    if !t.contains('.') || t.contains('_') || t.contains(' ') || t.len() < 4 {
        return false;
    }
    let labels: Vec<&str> = t.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && labels
            .last()
            .is_some_and(|l| l.len() >= 2 && l.chars().all(|c| c.is_ascii_alphabetic()))
        && !t.contains("://")
}

fn is_email(t: &str) -> bool {
    let Some((local, domain)) = t.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && (domain.contains('.') || domain == "localhost")
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && domain
            .chars()
            .all(|c| c.is_alphanumeric() || ".-".contains(c))
        && local.len() <= 64
        && domain.len() <= 255
        && !t.chars().any(|c| c.is_whitespace())
        && !t.contains("..")
        && local
            .chars()
            .all(|c| c.is_alphanumeric() || ".+-_".contains(c))
}

fn is_ipv4(t: &str) -> bool {
    let host = t.split(':').next().unwrap_or(t);
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 3
                && p.bytes().all(|b| b.is_ascii_digit())
                && p.parse::<u16>().map(|v| v <= 255).unwrap_or(false)
        })
}

fn is_ipv6(t: &str) -> bool {
    (t.contains(':')
        && t.matches(':').count() >= 2
        && t.chars().all(|c| c.is_ascii_hexdigit() || c == ':')
        && !t.contains('.'))
        || (t.starts_with('[') && t.ends_with(']'))
}

fn is_cidr(t: &str) -> bool {
    let Some((base, suffix)) = t.split_once('/') else {
        return false;
    };
    !suffix.is_empty()
        && suffix.bytes().all(|b| b.is_ascii_digit())
        && (is_ipv4(base) || is_ipv6(base))
}

fn is_uuid(t: &str) -> bool {
    let parts: Vec<&str> = t.split('-').collect();
    parts.len() == 5
        && [
            parts[0].len(),
            parts[1].len(),
            parts[2].len(),
            parts[3].len(),
            parts[4].len(),
        ] == [8, 4, 4, 4, 12]
        && t.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

fn is_version(t: &str) -> bool {
    let core = t.strip_prefix('v').unwrap_or(t);
    if !core.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    let Some((major, rest)) = core.split_once('.') else {
        return false;
    };
    if !major.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let rest_parts: Vec<&str> = rest.split('.').collect();
    rest_parts.iter().all(|p| {
        !p.is_empty()
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'+' || b == b'_')
            && p.bytes()
                .next()
                .map(|b| b.is_ascii_digit() || b == b'x')
                .unwrap_or(false)
    })
}

fn is_hash_like(t: &str) -> bool {
    if !t.bytes().all(|b| b.is_ascii_hexdigit()) || !t.bytes().any(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    matches!(t.len(), 7..=8 | 32 | 40 | 64)
}

fn is_path(t: &str) -> bool {
    if t.len() < 2 {
        return false;
    }
    if t.starts_with('/') || t.starts_with("~/") || t.starts_with("./") || t.starts_with("../") {
        return true;
    }
    if t.len() >= 3
        && t.as_bytes()[1] == b':'
        && (t.as_bytes()[2] == b'\\' || t.as_bytes()[2] == b'/')
    {
        return true;
    }
    if t.starts_with('%') && t.contains('%') && t.contains('\\') {
        return true;
    }
    if t.contains('/') && !t.contains("://") {
        return true;
    }
    false
}

fn is_filename(t: &str) -> bool {
    let Some((stem, ext)) = t.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && (2..=5).contains(&ext.len())
        && ext.bytes().all(|b| b.is_ascii_lowercase())
        && !stem.contains('.')
        && stem
            .chars()
            .all(|c| c.is_alphanumeric() || "-_".contains(c))
        && !t.starts_with('.')
}

fn is_number_token(t: &str) -> bool {
    if t.is_empty() {
        return false;
    }
    // NBSP binds a number to its unit inside one token ("50\u{a0}%").
    let t = &t.replace('\u{a0}', "");
    if let Some(h) = t.strip_prefix("0x") {
        return !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if t.matches(':').count() == 2
        && t.split(':')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return true;
    }
    if t.matches(':').count() == 1
        && t.len() == 5
        && t.split(':')
            .all(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_digit()))
    {
        return true;
    }
    let core = t
        .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%' || c == ',' || c == '.')
        .replace('_', "");
    if core.is_empty()
        || !core
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b'-' || b == b'+' || b == b',')
    {
        return false;
    }
    // Digit-grouping commas must sit between digits.
    if core.contains(',') {
        let bytes = core.as_bytes();
        let ok = core.matches(',').count() > 0
            && core.match_indices(',').all(|(idx, _)| {
                idx > 0
                    && idx + 1 < bytes.len()
                    && bytes[idx - 1].is_ascii_digit()
                    && bytes[idx + 1].is_ascii_digit()
            });
        if !ok {
            return false;
        }
    }
    let digits = core.chars().filter(|c| c.is_ascii_digit()).count();
    let suffix = &t[core.len()..];
    let unit_ok = suffix.is_empty()
        || suffix == "%"
        || (suffix.chars().all(|c| c.is_ascii_alphabetic()) && suffix.len() <= 4);
    // Bare 1-2 digit integers read as prose ordinals ("version 3");
    // require units, decimals, grouping, or >=3 digits to protect.
    let bare_small = t.len() <= 2 && t.bytes().all(|b| b.is_ascii_digit());
    digits >= 1
        && unit_ok
        && !bare_small
        && (t.chars().next().unwrap().is_ascii_digit() || t.starts_with('-') || t.starts_with('+'))
}

fn is_keyish(t: &str) -> bool {
    if ACRONYM_PROSE.contains(&t) {
        return false;
    }
    if t.len() >= 3
        && !CAPS_ALLOWLIST.contains(&t)
        && t.bytes()
            .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit())
        && (t.contains('_') || (t.len() >= 3 && !t.bytes().next().unwrap().is_ascii_digit()))
    {
        return true;
    }
    t.len() >= 4
        && t.matches('-').count() >= 1
        && t.split('-').all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        })
        && t.chars()
            .next()
            .map(|c| c.is_ascii_uppercase())
            .unwrap_or(false)
}

/// Convert detected spans into contract spans with stable ids.
pub fn to_protected_spans(detected: &[DetectedSpan]) -> Vec<ProtectedSpan> {
    detected
        .iter()
        .enumerate()
        .map(|(i, d)| ProtectedSpan {
            id: format!("pp{i}"),
            start_byte: d.start_byte,
            end_byte: d.end_byte,
            span_type: d.span_type.clone(),
            original: d.original.clone(),
            strategy: ProtectedSpanStrategy::Exact,
            evidence: vec![d.evidence.to_string()],
            confidence: 0.9,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(spans: &'a [DetectedSpan], original: &str) -> Option<&'a DetectedSpan> {
        spans.iter().find(|s| s.original == original)
    }

    #[test]
    fn detects_command_in_sentence() {
        let spans = detect_spans("Run npm install before starting the project.");
        assert_eq!(find(&spans, "npm install").map(|s| s.start_byte), Some(4));
    }

    #[test]
    fn detects_docker_compose() {
        let spans = detect_spans("Open Settings and run docker compose up -d.");
        assert_eq!(
            find(&spans, "docker compose up -d").map(|s| s.start_byte),
            Some(22)
        );
    }

    #[test]
    fn detects_locators() {
        let spans = detect_spans(
            "See https://example.com/docs or mail ops@example.org from 10.0.0.1 about 550e8400-e29b-41d4-a716-446655440000 at v2.4.1 with d41d8cd98f00b204e9800998ecf8427e please.",
        );
        for needle in [
            "https://example.com/docs",
            "ops@example.org",
            "10.0.0.1",
            "550e8400-e29b-41d4-a716-446655440000",
            "v2.4.1",
            "d41d8cd98f00b204e9800998ecf8427e",
        ] {
            assert!(
                find(&spans, needle).is_some(),
                "{needle} missing: {spans:?}"
            );
        }
    }

    #[test]
    fn detects_generic_type_run() {
        let spans = detect_spans("The struct implements Iterator<Item = Token> directly.");
        assert!(
            spans
                .iter()
                .any(|s| s.original.contains("Iterator<Item") && s.original.ends_with("Token>")),
            "{spans:?}"
        );
    }

    #[test]
    fn prose_stays_unprotected() {
        let spans = detect_spans("The museum opens after sunrise and closes before sunset.");
        assert!(spans.is_empty(), "{spans:?}");
    }

    #[test]
    fn menu_path_not_code() {
        let spans = detect_spans("Choose Settings > Privacy > Clear translation memory.");
        assert!(spans.is_empty(), "{spans:?}");
    }

    #[test]
    fn caps_allowlist_translates() {
        assert!(detect_spans("OK").is_empty());
    }

    #[test]
    fn git_push_with_refs() {
        let spans = detect_spans("Deploy with git push origin main now.");
        assert!(find(&spans, "git push origin main").is_some(), "{spans:?}");
    }

    #[test]
    fn formulas_detected() {
        let spans = detect_spans("Complexity is O(n log n) for the average case.");
        assert!(
            spans.iter().any(|s| s.original.contains("O(n log n)")),
            "{spans:?}"
        );
    }
}
