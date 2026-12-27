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
    #[serde(skip_deserializing)]
    url: String,
}

#[derive(Serialize, Deserialize)]
pub struct Version {
    id: Uuid,
    title: String,
    body: String,
    state: String,
    author: String,
    created_at: String,
    evidence: Vec<Record>,
}

#[derive(Serialize, Deserialize)]
pub struct Matches {
    records: Vec<Record>,
    versions: Vec<Version>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Reply {
    Search(Matches),
    History(Vec<Version>),
    Record(Record),
}

impl Reply {
    pub fn link_evidence(&mut self, web: &str) -> Result<()> {
        let (versions, records): (&mut [Version], &mut [Record]) = match self {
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
            Self::Search(m) => (&m.versions, &m.records),
            Self::History(v) => (v, &[]),
            Self::Record(r) => return write!(f, "{r}"),
        };
        if versions.is_empty() && records.is_empty() {
            return writeln!(f, "没有找到相关记录。");
        }
        for v in versions {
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
