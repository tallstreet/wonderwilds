//! Read-only, draft curriculum graph bundled with the learning engine.
//! The data remains pending review; loading it never activates content or grants mastery.
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillNode {
    pub id: String,
    pub subject: String,
    pub strand: String,
    pub objective: String,
    pub band: String,
    pub prerequisites: Vec<String>,
    pub allowed_representations: Vec<String>,
    pub review_status: String,
    pub learning_resources: Vec<wonderwilds_contracts::LearningResource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError {
    InvalidPack,
    DuplicateSkill,
    MissingPrerequisite,
    Cycle,
}

#[derive(Debug, Clone)]
pub struct CurriculumGraph {
    nodes: BTreeMap<String, SkillNode>,
}

#[derive(Deserialize)]
struct Pack {
    nodes: Vec<RawNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawNode {
    id: String,
    subject: String,
    #[serde(default)]
    strand: Option<String>,
    objective: String,
    band: String,
    prerequisites: Vec<String>,
    allowed_representations: Vec<String>,
    review_status: String,
    #[serde(default)]
    learning_resources: Vec<wonderwilds_contracts::LearningResource>,
}

fn default_strand(id: &str, subject: &str) -> &'static str {
    let mut parts = id.split('-');
    let prefix = parts.next().unwrap_or("");
    let year = parts.next().unwrap_or("");
    let third = parts.next().unwrap_or("");
    if subject == "english" && prefix == "E" {
        return match third {
            "OLC" => "Oral language",
            "DT" | "FL" | "HW" | "PA" | "PH" | "PR" | "SP" => "Foundational literacy",
            "LIT" | "RC" | "VOC" => "Understanding texts",
            "CW" => "Creating texts",
            _ => "General",
        };
    }
    if subject == "maths"
        && prefix == "M"
        && let Ok(num) = third.parse::<u16>()
    {
        return match (year, num) {
            ("K", 13) | ("K", 27..=44) | ("K", 90) => "Measurement and space",
            ("K", 45..=48) => "Statistics and probability",
            ("1", 26..=46) | ("1", 52) => "Measurement and space",
            ("1", 47..=50) => "Statistics and probability",
            ("2", 21..=42) | ("2", 53..=90) => "Measurement and space",
            ("2", 43..=49) => "Statistics and probability",
            ("3", 32..=47) => "Measurement and space",
            ("3", 48..=53) => "Statistics and probability",
            ("4", 27..=44) | ("4", 90) => "Measurement and space",
            ("4", 45..=51) => "Statistics and probability",
            ("5", 32..=51) => "Measurement and space",
            ("5", 52..=59) => "Statistics and probability",
            ("6", 30..=50) | ("6", 62..=64) | ("6", 90) => "Measurement and space",
            ("6", 51..=61) | ("6", 65) => "Statistics and probability",
            _ => "Number and algebra",
        };
    }
    "General"
}

impl CurriculumGraph {
    /// Load and validate the frozen Foundation and Years 1–6 draft packs.
    pub fn load() -> Result<Self, GraphError> {
        let foundation: Pack =
            serde_json::from_str(include_str!("../../../../content/curriculum/seed-v1.json"))
                .map_err(|_| GraphError::InvalidPack)?;
        let years: Pack = serde_json::from_str(include_str!(
            "../../../../content/curriculum/years/seed-years1to6-v1.json"
        ))
        .map_err(|_| GraphError::InvalidPack)?;

        Self::from_nodes(foundation.nodes.into_iter().chain(years.nodes))
    }

    /// Active NSW replacement. Old packs remain diagnostic fixtures only.
    pub fn active() -> Result<&'static Self, GraphError> {
        static GRAPH: std::sync::OnceLock<Result<CurriculumGraph, GraphError>> =
            std::sync::OnceLock::new();
        GRAPH
            .get_or_init(|| {
                let pack: Pack = serde_json::from_str(include_str!(
                    "../../../../content/curriculum/nsw/graph-v1.json"
                ))
                .map_err(|_| GraphError::InvalidPack)?;
                Self::from_nodes(pack.nodes)
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    fn from_nodes(raw_nodes: impl IntoIterator<Item = RawNode>) -> Result<Self, GraphError> {
        let mut nodes = BTreeMap::new();
        for raw in raw_nodes {
            let strand = raw
                .strand
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| default_strand(&raw.id, &raw.subject).to_owned());
            let node = SkillNode {
                id: raw.id,
                subject: raw.subject,
                strand,
                objective: raw.objective,
                band: raw.band,
                prerequisites: raw.prerequisites,
                allowed_representations: raw.allowed_representations,
                review_status: raw.review_status,
                learning_resources: raw.learning_resources,
            };
            if node.id.is_empty()
                || node.objective.is_empty()
                || node.subject.is_empty()
                || node.allowed_representations.is_empty()
                || nodes.insert(node.id.clone(), node).is_some()
            {
                return Err(GraphError::DuplicateSkill);
            }
        }
        for node in nodes.values() {
            if node.prerequisites.iter().any(|p| !nodes.contains_key(p)) {
                return Err(GraphError::MissingPrerequisite);
            }
        }
        let graph = Self { nodes };
        graph.topological_order()?;
        Ok(graph)
    }

    pub fn get(&self, skill_id: &str) -> Option<&SkillNode> {
        self.nodes.get(skill_id)
    }

    pub fn nodes(&self) -> impl Iterator<Item = &SkillNode> {
        self.nodes.values()
    }

    pub fn topological_order(&self) -> Result<Vec<&SkillNode>, GraphError> {
        let mut indegree: BTreeMap<&str, usize> = self
            .nodes
            .values()
            .map(|n| (n.id.as_str(), n.prerequisites.len()))
            .collect();
        let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for node in self.nodes.values() {
            for parent in &node.prerequisites {
                children
                    .entry(parent.as_str())
                    .or_default()
                    .push(node.id.as_str());
            }
        }
        let mut ready: BTreeSet<&str> = indegree
            .iter()
            .filter_map(|(id, count)| (*count == 0).then_some(*id))
            .collect();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(id) = ready.pop_first() {
            order.push(self.nodes.get(id).ok_or(GraphError::InvalidPack)?);
            for child in children.get(id).into_iter().flatten() {
                let count = indegree.get_mut(child).ok_or(GraphError::InvalidPack)?;
                *count -= 1;
                if *count == 0 {
                    ready.insert(child);
                }
            }
        }
        if order.len() != self.nodes.len() {
            return Err(GraphError::Cycle);
        }
        Ok(order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_packs_load_as_one_complete_acyclic_graph_without_approvals() {
        let graph = CurriculumGraph::load().unwrap();
        assert_eq!(graph.nodes().count(), 120);
        assert_eq!(graph.topological_order().unwrap().len(), 120);
        assert_eq!(graph.get("M01").unwrap().review_status, "pending");
        assert_eq!(graph.get("MY101").unwrap().prerequisites, ["M05"]);
    }

    #[test]
    fn active_nsw_graph_assigns_strands_to_every_skill() {
        let graph = CurriculumGraph::active().unwrap();
        let maths_strands: BTreeSet<&str> = graph
            .nodes()
            .filter(|n| n.subject == "maths")
            .map(|n| n.strand.as_str())
            .collect();
        let english_strands: BTreeSet<&str> = graph
            .nodes()
            .filter(|n| n.subject == "english")
            .map(|n| n.strand.as_str())
            .collect();
        assert_eq!(
            maths_strands,
            BTreeSet::from([
                "Measurement and space",
                "Number and algebra",
                "Statistics and probability",
            ])
        );
        assert_eq!(
            english_strands,
            BTreeSet::from([
                "Creating texts",
                "Foundational literacy",
                "Oral language",
                "Understanding texts",
            ])
        );
        assert_eq!(graph.get("M-K-001").unwrap().strand, "Number and algebra");
        assert_eq!(
            graph.get("M-K-032").unwrap().strand,
            "Measurement and space"
        );
        assert_eq!(
            graph.get("M-K-045").unwrap().strand,
            "Statistics and probability"
        );
        assert_eq!(graph.get("E-K-OLC-001").unwrap().strand, "Oral language");
        assert_eq!(
            graph.get("E-K-PR-001").unwrap().strand,
            "Foundational literacy"
        );
        assert_eq!(
            graph.get("E-K-VOC-001").unwrap().strand,
            "Understanding texts"
        );
        assert_eq!(graph.get("E-K-CW-001").unwrap().strand, "Creating texts");
    }
}
