use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    ids::{FactId, PersonId},
    library::Library,
    model::{RelationCategory, RelationDirection},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphFilter {
    pub show_parents: bool,
    pub show_partners: bool,
    pub show_family: bool,
    pub show_social: bool,
    pub show_work: bool,
    pub show_other: bool,
}

impl Default for GraphFilter {
    fn default() -> Self {
        Self {
            show_parents: true,
            show_partners: true,
            show_family: true,
            show_social: true,
            show_work: true,
            show_other: true,
        }
    }
}

impl GraphFilter {
    pub fn is_active(&self) -> bool {
        *self != Self::default()
    }

    pub fn allows_relation(&self, category: RelationCategory) -> bool {
        match category {
            RelationCategory::Family => self.show_family,
            RelationCategory::Social => self.show_social,
            RelationCategory::Work => self.show_work,
            RelationCategory::Other => self.show_other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Parent,
    Partner,
    Relation(RelationCategory),
}

impl EdgeKind {
    pub fn table_name(self) -> &'static str {
        match self {
            Self::Parent => "parent_link",
            Self::Partner => "partner_link",
            Self::Relation(_) => "relation_link",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EdgeRef {
    pub kind: EdgeKind,
    pub id: FactId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectedEdge {
    pub id: FactId,
    pub kind: EdgeKind,
    pub from: PersonId,
    pub to: PersonId,
    pub directed: bool,
    pub label: Option<String>,
}

impl ProjectedEdge {
    pub fn edge_ref(&self) -> EdgeRef {
        EdgeRef {
            kind: self.kind,
            id: self.id,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphProjection {
    pub nodes: Vec<PersonId>,
    pub edges: Vec<ProjectedEdge>,
    pub filter_active: bool,
    pub omitted_nodes: usize,
}

impl GraphProjection {
    pub fn visible_edges(&self) -> usize {
        self.edges.len()
    }
}

impl Library {
    /// Project facts into the visible graph.
    ///
    /// With no active filter every person is shown, including isolated ones.
    /// With a filter active, a person is shown when at least one incident fact
    /// is visible, plus `keep` (normally the current selection) so filtering
    /// never makes the selected person vanish.
    pub fn project(&self, filter: &GraphFilter, keep: Option<PersonId>) -> GraphProjection {
        let mut edges = Vec::new();
        let mut incident: BTreeSet<PersonId> = BTreeSet::new();

        if filter.show_parents {
            for fact in self.parent_facts.values() {
                edges.push(ProjectedEdge {
                    id: fact.id,
                    kind: EdgeKind::Parent,
                    from: fact.parent,
                    to: fact.child,
                    directed: true,
                    label: None,
                });
                incident.insert(fact.parent);
                incident.insert(fact.child);
            }
        }
        if filter.show_partners {
            for fact in self.partner_facts.values() {
                edges.push(ProjectedEdge {
                    id: fact.id,
                    kind: EdgeKind::Partner,
                    from: fact.a,
                    to: fact.b,
                    directed: false,
                    label: None,
                });
                incident.insert(fact.a);
                incident.insert(fact.b);
            }
        }
        for fact in self.relation_facts.values() {
            if !filter.allows_relation(fact.category) {
                continue;
            }
            edges.push(ProjectedEdge {
                id: fact.id,
                kind: EdgeKind::Relation(fact.category),
                from: fact.from,
                to: fact.to,
                directed: fact.direction == RelationDirection::Directed,
                label: Some(fact.label.clone()),
            });
            incident.insert(fact.from);
            incident.insert(fact.to);
        }

        let filter_active = filter.is_active();
        let nodes: Vec<PersonId> = if filter_active {
            self.people
                .keys()
                .copied()
                .filter(|id| incident.contains(id) || Some(*id) == keep)
                .collect()
        } else {
            self.people.keys().copied().collect()
        };
        let omitted_nodes = self.people.len().saturating_sub(nodes.len());
        GraphProjection {
            nodes,
            edges,
            filter_active,
            omitted_nodes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        library::{Command, ParentInput, PersonInput, RelationInput},
        model::{Gender, LifeStatus, ParentNature, Period},
    };

    fn person(name: &str) -> PersonInput {
        PersonInput {
            name: name.into(),
            aliases: vec![],
            gender: Gender::Unknown,
            life_status: LifeStatus::Unknown,
            birth_date: None,
            death_date: None,
            notes: String::new(),
        }
    }

    fn fixture() -> (Library, PersonId, PersonId, PersonId) {
        let mut lib = Library::empty();
        for name in ["甲", "乙", "丙", "孤立"] {
            lib = lib.apply(Command::CreatePerson(person(name))).unwrap().library;
        }
        let id = |name: &str| *lib.people.iter().find(|(_, p)| p.name == name).unwrap().0;
        let (a, b, c) = (id("甲"), id("乙"), id("丙"));
        lib = lib
            .apply(Command::CreateParent(ParentInput {
                parent: a,
                child: b,
                nature: ParentNature::Biological,
                note: String::new(),
            }))
            .unwrap()
            .library;
        lib = lib
            .apply(Command::CreateRelation(RelationInput {
                from: a,
                to: c,
                category: RelationCategory::Work,
                label: "同事".into(),
                direction: RelationDirection::Symmetric,
                period: Period::default(),
                note: String::new(),
            }))
            .unwrap()
            .library;
        (lib, a, b, c)
    }

    #[test]
    fn unfiltered_projection_keeps_isolated_people() {
        let (lib, a, b, _c) = fixture();
        let projection = lib.project(&GraphFilter::default(), None);
        assert_eq!(projection.nodes.len(), 4);
        assert_eq!(projection.edges.len(), 2);
        assert!(!projection.filter_active);
        assert_eq!(projection.omitted_nodes, 0);
        assert_eq!(projection.nodes.iter().filter(|id| **id == a).count(), 1);
        assert!(
            projection
                .edges
                .iter()
                .any(|e| e.kind == EdgeKind::Parent && e.from == a && e.to == b)
        );
    }

    #[test]
    fn filter_hides_unrelated_edges_and_people_but_keeps_selection() {
        let (lib, _a, _b, c) = fixture();
        let filter = GraphFilter {
            show_work: false,
            ..GraphFilter::default()
        };
        let projection = lib.project(&filter, Some(c));
        assert!(projection.filter_active);
        assert_eq!(projection.edges.len(), 1);
        assert!(projection.edges.iter().all(|edge| edge.kind == EdgeKind::Parent));
        // Only the two endpoints plus the explicitly kept isolated selection.
        assert_eq!(projection.nodes.len(), 3);
        assert!(projection.nodes.contains(&c));
        assert_eq!(projection.omitted_nodes, 1);

        let no_keep = lib.project(&filter, None);
        assert_eq!(no_keep.nodes.len(), 2);
        assert_eq!(no_keep.omitted_nodes, 2);
    }

    #[test]
    fn filtering_everything_with_no_selection_yields_empty_graph() {
        let (lib, _, _, _) = fixture();
        let filter = GraphFilter {
            show_parents: false,
            show_partners: false,
            show_family: false,
            show_social: false,
            show_work: false,
            show_other: false,
        };
        let projection = lib.project(&filter, None);
        assert!(projection.nodes.is_empty());
        assert!(projection.edges.is_empty());
        assert_eq!(projection.omitted_nodes, 4);
    }
}
