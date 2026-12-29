//! Local Ollama and OpenAI-compatible embeddings. Knowledge stays in Postgres.
use super::*;
use reqwest::{Client, Url};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, env, sync::Arc, time::Duration};

pub type Provider = Option<Arc<Embedder>>;
pub struct Embedder {
    http: Client,
    url: Url,
    model: String,
    key: String,
    ollama_threads: Option<u16>,
    allow: Option<HashSet<Uuid>>,
    pub fingerprint: String,
    pub min_score: f64,
}
#[derive(Deserialize)]
struct ResponseBody {
    data: Vec<Entry>,
}
#[derive(Deserialize)]
struct OllamaResponse {
    embeddings: Vec<Vec<f32>>,
}
#[derive(Deserialize)]
struct Entry {
    index: usize,
    embedding: Vec<f32>,
}

impl Embedder {
    pub fn configure() -> Provider {
        let setting = |name| env::var(name).unwrap_or_default();
        let url = setting("PMIND_EMBED_URL");
        if url.is_empty() {
            return None;
        }
        let url = Url::parse(&url).expect("invalid PMIND_EMBED_URL");
        let local = matches!(
            url.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]" | "ollama" | "host.docker.internal")
        );
        assert!(
            url.scheme() == "https" || (local && url.scheme() == "http"),
            "use HTTPS for remote embeddings"
        );
        assert!(
            url.username().is_empty()
                && url.password().is_none()
                && url.fragment().is_none()
                && url.query().is_none(),
            "no credentials or parameters in URL"
        );
        let model = setting("PMIND_EMBED_MODEL");
        assert!(!model.trim().is_empty(), "set PMIND_EMBED_MODEL");
        let projects = setting("PMIND_EMBED_PROJECTS");
        let allow = match projects.trim() {
            "" => {
                eprintln!("No embedding projects enabled. Serving keyword search.");
                return None;
            }
            "*" if local => None,
            _ => Some(
                projects
                    .split(',')
                    .map(|id| {
                        id.trim()
                            .parse()
                            .expect("list project UUIDs explicitly for remote models")
                    })
                    .collect(),
            ),
        };
        let min_score = env::var("PMIND_EMBED_MIN_SCORE")
            .unwrap_or_else(|_| "0.45".into())
            .parse()
            .expect("invalid minimum similarity");
        assert!(
            (0.0..=1.0).contains(&min_score),
            "similarity must be between 0 and 1"
        );
        let ollama_threads = (local && url.path() == "/api/embed").then(|| {
            let n = env::var("PMIND_OLLAMA_THREADS")
                .unwrap_or_else(|_| "4".into())
                .parse::<u16>()
                .expect("invalid PMIND_OLLAMA_THREADS");
            assert!(n > 0, "PMIND_OLLAMA_THREADS must be positive");
            n
        });
        let fingerprint = fingerprint(&url, &model);
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        Some(Arc::new(Self {
            http,
            url,
            model,
            key: setting("PMIND_EMBED_KEY"),
            allow,
            ollama_threads,
            fingerprint,
            min_score,
        }))
    }
    pub fn enabled(&self, pid: Uuid) -> bool {
        self.allow.as_ref().is_none_or(|ids| ids.contains(&pid))
    }
    async fn vectors(&self, input: &[String], seconds: u64) -> Option<Vec<String>> {
        let payload = match self.ollama_threads {
            Some(n) => json!({"model": self.model, "input": input, "options": {"num_thread": n}}),
            None => json!({"model": self.model, "input": input, "encoding_format": "float"}),
        };
        let mut req = self
            .http
            .post(self.url.clone())
            .timeout(Duration::from_secs(seconds))
            .json(&payload);
        if !self.key.is_empty() {
            req = req.bearer_auth(&self.key)
        }
        let res = req.send().await.ok()?.error_for_status().ok()?;
        let data = if self.ollama_threads.is_some() {
            res.json::<OllamaResponse>()
                .await
                .ok()?
                .embeddings
                .into_iter()
                .enumerate()
                .map(|(index, embedding)| Entry { index, embedding })
                .collect()
        } else {
            res.json::<ResponseBody>().await.ok()?.data
        };
        validate(data, input.len())
    }
    pub async fn query(&self, q: &str) -> Option<String> {
        self.vectors(&[q.to_owned()], 8).await?.pop()
    }
    pub async fn documents(&self, texts: &[String]) -> Vec<Option<Vec<String>>> {
        if texts.len() > 1
            && texts.iter().all(|t| single_chunk(t))
            && let Some(vectors) = self.vectors(texts, 45).await
        {
            return vectors.into_iter().map(|v| Some(vec![v])).collect();
        }
        // Invalid batches must not strand unrelated documents behind one bad input.
        let mut results = Vec::with_capacity(texts.len());
        for text in texts {
            results.push(self.document(text).await);
        }
        results
    }
    async fn document(&self, text: &str) -> Option<Vec<String>> {
        let parts = chunks(text);
        let mut out = Vec::new();
        for batch in parts.chunks(8) {
            out.extend(self.vectors(batch, 45).await?);
        }
        Some(out)
    }
}

// The bundled Ollama exposes both routes for the same model. Reuse existing
// v0.2.0 vectors on upgrade. Other endpoint or model changes still reindex.
fn fingerprint(url: &Url, model: &str) -> String {
    let endpoint = match url.as_str() {
        "http://ollama:11434/api/embed" => "http://ollama:11434/v1/embeddings",
        other => other,
    };
    format!(
        "{:x}",
        Sha256::digest(format!("chunks-v1\n{endpoint}\n{model}"))
    )
}

// Serialize finite numeric components only, then bind as SQL parameters.
fn validate(mut data: Vec<Entry>, n: usize) -> Option<Vec<String>> {
    if data.len() != n {
        return None;
    }
    data.sort_by_key(|e| e.index);
    let dim = data.first()?.embedding.len();
    if !(1..=16000).contains(&dim) {
        return None;
    }
    data.into_iter()
        .enumerate()
        .map(|(i, e)| {
            if i != e.index
                || e.embedding.len() != dim
                || e.embedding.iter().any(|v| !v.is_finite())
                || e.embedding.iter().all(|v| *v == 0.0)
            {
                return None;
            }
            serde_json::to_string(&e.embedding).ok()
        })
        .collect()
}

const WINDOW: usize = 700;
pub fn single_chunk(text: &str) -> bool {
    text.chars().nth(WINDOW).is_none() && !text.trim().is_empty()
}

// Chunk indices count only nonblank windows. Share the mapping with the
// excerpt renderer so leading whitespace never shifts a semantic citation.
pub fn chunk_ranges(chars: &[char]) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    (0..chars.len())
        .step_by(640)
        .take_while(|&start| start == 0 || start + 60 < chars.len())
        .map(|start| start..(start + WINDOW).min(chars.len()))
        .filter(|range| chars[range.clone()].iter().any(|c| !c.is_whitespace()))
}
fn chunks(text: &str) -> Vec<String> {
    let chars: Vec<_> = text.chars().collect();
    chunk_ranges(&chars)
        .map(|range| chars[range].iter().collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_upgrade_reuses_only_the_same_model() {
        let old = Url::parse("http://ollama:11434/v1/embeddings").unwrap();
        let local = Url::parse("http://ollama:11434/api/embed").unwrap();
        let remote = Url::parse("https://example.org/v1/embeddings").unwrap();
        let original = fingerprint(&old, "qwen");
        assert_eq!(original, fingerprint(&local, "qwen"));
        assert_ne!(original, fingerprint(&local, "other"));
        assert_ne!(original, fingerprint(&remote, "qwen"));
    }
    #[test]
    fn chunk_unicode_and_overlap() {
        let s = "🔴".repeat(701);
        let c = chunks(&s);
        assert_eq!(c, vec!["🔴".repeat(700), "🔴".repeat(61)]);
    }
    #[test]
    fn check_embedding_order_and_shape() {
        let entry = |index, x| Entry {
            index,
            embedding: vec![x],
        };
        assert_eq!(
            validate(vec![entry(1, 2.), entry(0, 1.)], 2).unwrap(),
            ["[1.0]", "[2.0]"]
        );
        assert!(validate(vec![entry(1, 1.)], 1).is_none());
        assert!(validate(vec![entry(0, 0.)], 1).is_none());
        assert!(validate(vec![entry(0, f32::NAN)], 1).is_none());
        assert!(validate(vec![], 1).is_none());
    }
}
