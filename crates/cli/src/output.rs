use super::{Search, SearchMode};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display, Formatter};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
pub struct Record {
    id: Uuid,
    text: String,
    author: String,
    created_at: String,
    source: String,
    category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    excerpt_start: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    excerpt_end: Option<usize>,
    #[serde(skip_deserializing)]
    url: String,
}

#[derive(Serialize, Deserialize)]
pub struct Version {
    id: Uuid,
    title: String,
    body: String,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict: Option<bool>,
    author: String,
    created_at: String,
    evidence: Vec<Record>,
}

#[derive(Serialize, Deserialize)]
pub struct Matches {
    records: Vec<Record>,
    versions: Vec<Version>,
    #[serde(skip_serializing_if = "Option::is_none")]
    search_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    semantic_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    more: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_enabled: Option<bool>,
    #[serde(skip)]
    fallback: bool,
    #[serde(skip)]
    next_offset: Option<u32>,
}

impl Matches {
    pub fn set_context(&mut self, search: &Search) {
        self.fallback = self.search_mode.as_deref() == Some("keyword")
            && !search.q.trim().is_empty()
            && match search.mode {
                Some(SearchMode::Keyword) => false,
                Some(_) => true,
                None => self.semantic_status.as_deref() == Some("unavailable"),
            };
        if self.more == Some(true) {
            self.next_offset = search.offset.unwrap_or_default().checked_add(50);
        }
    }

    fn summary(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(mode) = &self.search_mode {
            write!(f, "检索模式 {mode}")?;
            if self.fallback {
                write!(f, "（已回退到关键词检索）")?;
            }
            writeln!(f)?;
        }
        if let Some(status) = &self.semantic_status {
            let detail = match status.as_str() {
                "indexing" => "（索引构建中，语义结果可能不完整）",
                "disabled" => "（未启用）",
                "unavailable" => "（暂时不可用）",
                "ready" => "（已就绪）",
                _ => "",
            };
            writeln!(f, "语义检索 {status}{detail}")?;
        }
        if let Some(offset) = self.next_offset {
            writeln!(
                f,
                "还有更多结果，下一页请使用 offset={offset}（CLI 参数 --offset {offset}）。"
            )?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub struct Answer {
    answer: String,
    evidence: Vec<Record>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Reply {
    Answer(Answer),
    Search(Matches),
    History(Vec<Version>),
    Record(Record),
}

impl Reply {
    pub fn link_evidence(&mut self, web: &str) -> Result<()> {
        let (versions, records): (&mut [Version], &mut [Record]) = match self {
            Self::Answer(a) => {
                ensure!(
                    !a.evidence.is_empty() && !a.answer.trim().is_empty(),
                    "Answer lacks original evidence"
                );
                (&mut [], &mut a.evidence)
            }
            Self::Search(m) => (&mut m.versions, &mut m.records),
            Self::History(v) => (v, &mut []),
            Self::Record(r) => (&mut [], std::slice::from_mut(r)),
        };
        ensure!(
            versions.iter().all(|v| !v.evidence.is_empty()),
            "Rule lacks original evidence"
        );
        for r in records
            .iter_mut()
            .chain(versions.iter_mut().flat_map(|v| &mut v.evidence))
        {
            r.url = format!("{web}/{}", r.id);
        }
        Ok(())
    }
}

impl Display for Record {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(category) = &self.category {
            writeln!(f, "分类 · {category}")?;
        }
        if let (Some(start), Some(end)) = (self.excerpt_start, self.excerpt_end)
            && start < end
            && end <= self.text.chars().count()
        {
            let quote: String = self.text.chars().skip(start).take(end - start).collect();
            return writeln!(
                f,
                "[原文节选 {}] {} · {} · {}\n{}\n{}\n",
                self.id, self.author, self.created_at, self.source, quote, self.url
            );
        }
        writeln!(
            f,
            "[原文 {}] {} · {} · {}\n{}\n{}\n",
            self.id, self.author, self.created_at, self.source, self.text, self.url
        )
    }
}
impl Display for Reply {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (versions, records): (&[Version], &[Record]) = match self {
            Self::Answer(a) => {
                writeln!(f, "AI 参考回答（请核对原话）\n{}\n", a.answer)?;
                (&[], &a.evidence)
            }
            Self::Search(m) => {
                m.summary(f)?;
                (&m.versions, &m.records)
            }
            Self::History(v) => (v, &[]),
            Self::Record(r) => return write!(f, "{r}"),
        };
        if versions.is_empty() && records.is_empty() {
            return writeln!(f, "没有找到相关记录。");
        }
        for v in versions {
            if v.conflict == Some(true) {
                writeln!(f, "同标题规则内容有差异，请核对")?;
            }
            writeln!(
                f,
                "[{}] {} · {} · {}\n{}",
                v.state, v.title, v.author, v.created_at, v.body
            )?;
            for r in &v.evidence {
                write!(f, "{r}")?;
            }
        }
        for r in records {
            write!(f, "{r}")?;
        }
        Ok(())
    }
}
