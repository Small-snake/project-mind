//! An optional OpenAI-compatible embedding endpoint. Knowledge stays in Postgres.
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
    allow: Option<HashSet<Uuid>>,
    pub fingerprint: String,
    pub min_score: f64,
}
#[derive(Deserialize)]
struct ResponseBody {
    data: Vec<Entry>,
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
        let fingerprint = format!("{:x}", Sha256::digest(format!("chunks-v1\n{url}\n{model}")));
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
            fingerprint,
            min_score,
        }))
    }
    pub fn enabled(&self, pid: Uuid) -> bool {
        self.allow.as_ref().is_none_or(|ids| ids.contains(&pid))
    }
    async fn vectors(&self, input: &[String], seconds: u64) -> Option<Vec<String>> {
        let mut req = self
            .http
            .post(self.url.clone())
            .timeout(Duration::from_secs(seconds))
            .json(&json!({"model":self.model,"input":input,"encoding_format":"float"}));
        if !self.key.is_empty() {
            req = req.bearer_auth(&self.key)
        }
        let body = req
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json::<ResponseBody>()
            .await
            .ok()?;
        validate(body.data, input.len())
    }
    pub async fn query(&self, q: &str) -> Option<String> {
        self.vectors(&[q.to_owned()], 8).await?.pop()
    }
    pub async fn document(&self, text: &str) -> Option<Vec<String>> {
        let parts = chunks(text);
        let mut out = Vec::new();
        for batch in parts.chunks(8) {
            out.extend(self.vectors(batch, 45).await?);
        }
        Some(out)
    }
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

fn chunks(text: &str) -> Vec<String> {
    let chars: Vec<_> = text.chars().collect();
    let mut out = Vec::new();
    for start in (0..chars.len()).step_by(640) {
        let end = (start + 700).min(chars.len());
        let chunk: String = chars[start..end].iter().collect();
        if !chunk.trim().is_empty() {
            out.push(chunk)
        }
        if end == chars.len() {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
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
