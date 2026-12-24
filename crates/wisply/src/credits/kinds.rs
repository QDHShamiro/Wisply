//! The providers `wisply credits` knows: the environment variable each one reads, what its keys look like, which host
//! it is, and a price per million tokens for the estimate.

pub struct Kind {
    pub id: &'static str,
    pub label: &'static str,
    /// the environment variable the provider's tools and Wisply's own jobs read the key from
    pub env: &'static str,
    /// how a key of this provider starts (a provider can have more than one kind of key)
    pub prefixes: &'static [&'static str],
    /// prefixes that look similar but belong to another provider
    pub not: &'static [&'static str],
    pub host: &'static str,
    /// dollars per million tokens (input, output) when the user has not set a price
    pub price: (f64, f64),
    /// what runs on the key
    pub runs: &'static str,
}

pub const KINDS: [Kind; 5] = [
    Kind {
        id: "claude",
        label: "Claude",
        env: "ANTHROPIC_API_KEY",
        prefixes: &["sk-ant-api", "sk-ant-usr-", "sk-ant-svc-"],
        not: &["sk-ant-oat", "sk-ant-admin"],
        host: "api.anthropic.com",
        price: (0.0, 0.0),
        runs: "Claude sessions that Wisply starts",
    },
    Kind {
        id: "openai",
        label: "OpenAI",
        env: "OPENAI_API_KEY",
        prefixes: &["sk-"],
        not: &["sk-ant-", "sk-or-"],
        host: "api.openai.com",
        price: (2.0, 10.0),
        runs: "Codex runs that Wisply starts",
    },
    Kind {
        id: "gemini",
        label: "Gemini",
        env: "GEMINI_API_KEY",
        prefixes: &["AIza"],
        not: &[],
        host: "generativelanguage.googleapis.com",
        price: (0.30, 2.50),
        runs: "Wisply's own AI jobs",
    },
    Kind {
        id: "groq",
        label: "Groq",
        env: "GROQ_API_KEY",
        prefixes: &["gsk_"],
        not: &[],
        host: "api.groq.com",
        price: (0.15, 0.75),
        runs: "Wisply's own AI jobs",
    },
    Kind {
        id: "openrouter",
        label: "OpenRouter",
        env: "OPENROUTER_API_KEY",
        prefixes: &["sk-or-"],
        not: &[],
        host: "openrouter.ai",
        price: (1.0, 5.0),
        runs: "Wisply's own AI jobs",
    },
];

pub const KEY_MIN: usize = 20;
pub const KEY_MAX: usize = 400;

pub fn find(word: &str) -> Option<&'static Kind> {
    let w = word.trim().to_ascii_lowercase();
    let id = match w.as_str() {
        "anthropic" => "claude",
        "codex" | "chatgpt" => "openai",
        "google" => "gemini",
        other => other,
    };
    KINDS.iter().find(|k| k.id == id)
}

pub fn by_env(env: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.env == env)
}

pub fn by_url(url: &str) -> Option<&'static Kind> {
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("");
    KINDS.iter().find(|k| host == k.host)
}

pub fn claude() -> &'static Kind {
    &KINDS[0]
}

pub fn openai() -> &'static Kind {
    &KINDS[1]
}

impl Kind {
    pub fn valid(&self, key: &str) -> Result<(), String> {
        if self.not.iter().any(|p| key.starts_with(p)) {
            return Err(if self.id == "claude" {
                "that is a login or admin token, not a Console API key".into()
            } else {
                format!("that is not a {} key", self.label)
            });
        }
        if !self.prefixes.iter().any(|p| key.starts_with(p)) {
            return Err(format!("a {} key starts with {}", self.label, self.prefixes.join(" or ")));
        }
        if key.len() < KEY_MIN || key.len() > KEY_MAX || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!("that does not look like one whole {} key", self.label));
        }
        Ok(())
    }

    /// File name of the stored key.
    pub fn key_file(&self) -> String {
        format!("credits.{}.key", self.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_aliases_envs_and_hosts_find_the_provider() {
        assert_eq!(find("Codex").unwrap().id, "openai");
        assert_eq!(find("anthropic").unwrap().id, "claude");
        assert_eq!(find("google").unwrap().id, "gemini");
        assert!(find("bogus").is_none());
        assert_eq!(by_env("GROQ_API_KEY").unwrap().id, "groq");
        assert_eq!(by_url("https://api.groq.com/openai/v1/chat/completions").unwrap().id, "groq");
        assert_eq!(
            by_url("https://generativelanguage.googleapis.com/v1beta/openai/chat/completions").unwrap().id,
            "gemini"
        );
        assert!(by_url("http://127.0.0.1:8080/v1/chat/completions").is_none());
    }

    #[test]
    fn a_key_of_another_provider_is_refused() {
        let claude = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789";
        let openai = "sk-proj-abcdefghijklmnopqrstuvwxyz0123456789";
        let router = "sk-or-v1-abcdefghijklmnopqrstuvwxyz0123456789";
        assert!(KINDS[0].valid(claude).is_ok());
        assert!(
            KINDS[0].valid("sk-ant-usr-abcdefghijklmnopqrstuvwxyz0123456789").is_ok(),
            "the Console's personal keys"
        );
        assert!(KINDS[0].valid("sk-ant-svc-abcdefghijklmnopqrstuvwxyz0123456789").is_ok());
        assert!(KINDS[0].valid("sk-ant-admin01-abcdefghijklmnopqrstuvwxyz0123456789").is_err());
        assert!(KINDS[1].valid("sk-ant-usr-abcdefghijklmnopqrstuvwxyz0123456789").is_err());
        assert!(KINDS[0].valid("sk-ant-oat01-abcdefghijklmnopqrstuvwxyz0123456789").is_err());
        assert!(KINDS[1].valid(openai).is_ok());
        assert!(KINDS[1].valid(claude).is_err());
        assert!(KINDS[1].valid(router).is_err());
        assert!(KINDS[4].valid(router).is_ok());
        assert!(KINDS[2].valid("AIzaSyabcdefghijklmnopqrstuvwxyz012345").is_ok());
        assert!(KINDS[3].valid("gsk_abcdefghijklmnopqrstuvwxyz0123").is_ok());
        assert!(KINDS[3].valid("gsk_short").is_err());
        assert!(KINDS[3].valid("gsk_abcdefghijklmnopqrstu vwxyz0123").is_err());
    }
}
