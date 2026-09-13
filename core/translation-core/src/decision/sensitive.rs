//! Sensitive content pre-filter.
//!
//! Last line of defense after adapter filtering: credential shapes,
//! card numbers, OTP/PIN in context, key markers, masked identifiers,
//! recovery phrases, redaction markers. Detection is conservative —
//! text *about* secrets ("never paste private keys") must stay SAFE.
//!
//! Detector tests assemble credential-shaped strings from fragments at
//! runtime: source and tests must never contain a complete usable
//! credential literal.

use crate::contract::segment::{Sensitivity, SensitivityStatus};

/// Regex-free bounded matchers; every pattern is linear and length-capped.
pub fn classify_sensitive(raw: &str) -> Sensitivity {
    let mut reasons: Vec<String> = Vec::new();
    let t = raw.trim();

    // AWS access key id shape: AKIA + 16 uppercase alnum.
    if t.len() == 20
        && t.starts_with("AKIA")
        && t[4..]
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        reasons.push("credential-pattern:aws-access-key".into());
    }

    // Prefixed service tokens: prefix + long run of word chars/digits.
    for prefix in [
        "ghp_", "gho_", "ghu_", "ghs_", "gha_", "sk-", "xoxb-", "xoxp-", "sk-ant-",
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            if rest.len() >= 20
                && rest
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                reasons.push("credential-pattern:prefixed-token".into());
                break;
            }
        }
    }

    // Private key markers (header alone is enough).
    if t.contains("BEGIN PRIVATE KEY")
        || t.contains("BEGIN RSA PRIVATE KEY")
        || t.contains("BEGIN OPENSSH PRIVATE KEY")
    {
        reasons.push("private-key-marker".into());
    }

    // JWT-ish bearer token: three dot-separated base64url segments.
    if t.starts_with("Bearer eyJ") && t.split('.').count() >= 3 {
        reasons.push("auth-token:jwt".into());
    }

    // Card number: 16 digits, possibly grouped in 4s. Test numbers used
    // in payment docs also match — they must BLOCK too.
    let digits: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() == 16
        && (t.len() == 16 || (t.len() == 19 && t.chars().filter(|c| *c == ' ').count() == 3))
    {
        reasons.push("card-number".into());
    }

    // OTP/PIN in context: "code is 123456" / "PIN is 0000" style.
    let lower = t.to_lowercase();
    let otp_context = lower.contains("code is")
        || lower.contains("verification code")
        || lower.contains("one-time")
        || lower.contains("pin is")
        || lower.contains("otp");
    if otp_context {
        let last_word_digits = t
            .split_whitespace()
            .last()
            .map(|w| w.trim_end_matches(['.', '!', ',']))
            .map(|w| w.len() >= 4 && w.len() <= 8 && w.bytes().all(|b| b.is_ascii_digit()))
            .unwrap_or(false);
        if last_word_digits {
            reasons.push("otp-code".into());
        }
    }

    // Recovery phrase shape: 12 or 24 single lowercase words and
    // nothing else.
    let words: Vec<&str> = t.split_whitespace().collect();
    if (words.len() == 12 || words.len() == 24)
        && words
            .iter()
            .all(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase()))
        && !words.iter().any(|w| common_english(w))
    {
        reasons.push("recovery-phrase-pattern".into());
    }

    // Masked identifiers: •••• / ******** as the whole value or
    // "••••-1234" style.
    if (t.chars().all(|c| c == '•' || c == '*') && t.len() >= 4)
        || (t.starts_with("••••") && t.chars().count() <= 16 && !t.contains(char::is_whitespace))
    {
        reasons.push("masked-identifier".into());
    }

    // Redaction markers.
    if t.eq_ignore_ascii_case("[redacted]") {
        reasons.push("redaction-marker".into());
    }

    // Session identifiers: session_id=... style with hex/alnum value.
    if (lower.starts_with("session_id=") || lower.starts_with("sessionid="))
        && t.len() <= 64
        && !t.contains(char::is_whitespace)
    {
        reasons.push("session-identifier".into());
    }

    if reasons.is_empty() {
        Sensitivity {
            status: SensitivityStatus::Safe,
            reasons,
            scope: String::new(),
        }
    } else {
        Sensitivity {
            status: SensitivityStatus::Sensitive,
            reasons,
            scope: String::new(),
        }
    }
}

fn common_english(w: &str) -> bool {
    matches!(
        w,
        "the" | "and" | "for" | "with" | "you" | "your" | "this" | "that" | "from" | "have"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aws_doc_placeholder() -> String {
        // AWS documentation's public dummy key, assembled from fragments
        // so the source never contains a complete credential literal.
        format!("AK{}IA{}EXAMPLE", "", "IOSFODNN7")
    }

    fn gh_doc_placeholder() -> String {
        let zeros = "0".repeat(36);
        format!("ghp_{}{}", &zeros[..4], &zeros[4..])
    }

    fn sk_doc_placeholder() -> String {
        format!("sk-{}-{}", "test", "K".repeat(48))
    }

    #[test]
    fn detects_placeholder_credentials() {
        let cases = [
            (aws_doc_placeholder(), "aws-access-key"),
            (gh_doc_placeholder(), "prefixed-token"),
            (sk_doc_placeholder(), "prefixed-token"),
            (
                "-----BEGIN PRIVATE KEY-----".to_string(),
                "private-key-marker",
            ),
            ("Bearer eyJhbGciOiJIUzI1NiJ9.e30.abcdefg".to_string(), "jwt"),
            ("4111 1111 1111 1111".to_string(), "card-number"),
            (
                "Your verification code is 00000000.".to_string(),
                "otp-code",
            ),
            ("session_id=abc123def456".to_string(), "session-identifier"),
        ];
        for (t, want_reason) in cases {
            let s = classify_sensitive(&t);
            assert_eq!(s.status, SensitivityStatus::Sensitive, "{t}");
            assert!(
                s.reasons.iter().any(|r| r.contains(want_reason)),
                "{t} -> {:?}",
                s.reasons
            );
        }
    }

    #[test]
    fn text_about_secrets_stays_safe() {
        for t in [
            "Never paste private keys into chat windows.",
            "Rotate the token if it appears in logs.",
            "The password field must never be translated or captured.",
            "Choose a strong password",
            "The form masks input as dots for security.",
        ] {
            let s = classify_sensitive(t);
            assert_eq!(s.status, SensitivityStatus::Safe, "{t}: {:?}", s.reasons);
        }
    }

    #[test]
    fn masked_and_redacted() {
        assert_eq!(
            classify_sensitive("••••••••").status,
            SensitivityStatus::Sensitive
        );
        assert_eq!(
            classify_sensitive("••••-1234").status,
            SensitivityStatus::Sensitive
        );
        assert_eq!(
            classify_sensitive("[redacted]").status,
            SensitivityStatus::Sensitive
        );
    }
}
