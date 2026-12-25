//! Secret redaction for logs and audit records.

use std::sync::RwLock;

/// Thread-safe registry of secrets that must never appear in logs or audit records.
#[derive(Debug, Default)]
pub struct SecretRedactor {
    secrets: RwLock<Vec<String>>,
}

impl SecretRedactor {
    /// Register a secret value (passwords, private keys, API tokens).
    ///
    /// Empty or whitespace-only strings are ignored so normal text is not mangled.
    pub fn register(&self, secret: &str) {
        if secret.trim().len() < 3 {
            return;
        }
        if let Ok(mut guard) = self.secrets.write()
            && !guard.iter().any(|s| s == secret)
        {
            guard.push(secret.to_owned());
            // Replace longest matches first.
            guard.sort_by_key(|s| std::cmp::Reverse(s.len()));
        }
    }

    /// Replace every registered secret inside `input` with `[REDACTED]`.
    pub fn scrub(&self, input: &str) -> String {
        let Ok(guard) = self.secrets.read() else {
            return input.to_owned();
        };
        let mut out = input.to_owned();
        for s in guard.iter() {
            if out.contains(s.as_str()) {
                out = out.replace(s.as_str(), "[REDACTED]");
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_registered_secrets_longest_first() {
        let redactor = SecretRedactor::default();
        redactor.register("ExampleSecret");
        redactor.register("ExampleSecretPassword!987654");
        redactor.register("x"); // ignored (< 3 chars)

        let raw = "echo ExampleSecretPassword!987654 | sudo -S id # x";
        let scrubbed = redactor.scrub(raw);
        assert_eq!(scrubbed, "echo [REDACTED] | sudo -S id # x");
        assert!(!scrubbed.contains("ExampleSecret"));
    }
}
