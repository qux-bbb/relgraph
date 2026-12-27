use std::collections::{BTreeMap, BTreeSet, VecDeque};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    date::PartialDate,
    ids::{FactId, PersonId},
    model::{
        Gender, LayoutKind, LifeStatus, ParentFact, ParentNature, PartnerFact, PartnerNature, PartnerStatus,
        Period, Person, Pin, PinKey, RelationCategory, RelationDirection, RelationFact,
    },
    viewport::Point,
};

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DomainError {
    #[error("{0}")]
    Validation(String),
    #[error("找不到人物：{0}")]
    PersonNotFound(PersonId),
    #[error("找不到关系记录：{0}")]
    FactNotFound(FactId),
    #[error("亲子关系形成循环，请检查父母与子女的方向")]
    ParentCycle,
    #[error("发现重复的事实记录：{0}")]
    DuplicateFact(String),
}

impl DomainError {
    fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonInput {
    pub name: String,
    pub aliases: Vec<String>,
    pub gender: Gender,
    pub life_status: LifeStatus,
    pub birth_date: Option<PartialDate>,
    pub death_date: Option<PartialDate>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParentInput {
    pub parent: PersonId,
    pub child: PersonId,
    pub nature: ParentNature,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartnerInput {
    pub a: PersonId,
    pub b: PersonId,
    pub nature: PartnerNature,
    pub status: PartnerStatus,
    pub period: Period,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelationInput {
    pub from: PersonId,
    pub to: PersonId,
    pub category: RelationCategory,
    pub label: String,
    pub direction: RelationDirection,
    pub period: Period,
    pub note: String,
}

/// One endpoint of a relationship being created. Existing people are
/// referenced by id; a `New` endpoint becomes a person in the same atomic
/// library command as the fact that connects it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersonRef {
    Existing(PersonId),
    New(PersonInput),
}

/// A relationship command that can create either endpoint on the fly.
/// Both endpoints may be existing, one may be new, or both may be new.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewRelationship {
    Parent {
        parent: PersonRef,
        child: PersonRef,
        nature: ParentNature,
        note: String,
    },
    Partner {
        a: PersonRef,
        b: PersonRef,
        nature: PartnerNature,
        status: PartnerStatus,
        period: Period,
        note: String,
    },
    Relation {
        from: PersonRef,
        to: PersonRef,
        category: RelationCategory,
        label: String,
        direction: RelationDirection,
        period: Period,
        note: String,
    },
    /// Create a child together with one or two parents. A parent whose fact
    /// is already recorded may be passed with `record_fact = false` as
    /// context for the second parent and the optional partner fact.
    Parents {
        first: Box<NewParentLink>,
        second: Option<Box<NewParentLink>>,
        child: PersonRef,
        partner: Option<Box<NewParentsPartner>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewParentLink {
    pub parent: PersonRef,
    pub record_fact: bool,
    pub nature: ParentNature,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewParentsPartner {
    pub nature: PartnerNature,
    pub status: PartnerStatus,
    pub period: Period,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Command {
    CreatePerson(PersonInput),
    UpdatePerson {
        id: PersonId,
        input: PersonInput,
    },
    DeletePerson {
        id: PersonId,
    },
    CreateParent(ParentInput),
    UpdateParent {
        id: FactId,
        input: ParentInput,
    },
    DeleteParent {
        id: FactId,
    },
    CreatePartner(PartnerInput),
    UpdatePartner {
        id: FactId,
        input: PartnerInput,
    },
    DeletePartner {
        id: FactId,
    },
    CreateRelation(RelationInput),
    CreateRelationship {
        relationship: NewRelationship,
    },
    UpdateRelation {
        id: FactId,
        input: RelationInput,
    },
    DeleteRelation {
        id: FactId,
    },
    SetPin {
        layout: LayoutKind,
        person: PersonId,
        x: f64,
        y: f64,
    },
    ClearPin {
        layout: LayoutKind,
        person: PersonId,
    },
    ClearLayoutPins {
        layout: LayoutKind,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChangeSet {
    pub upsert_people: Vec<Person>,
    pub delete_people: Vec<PersonId>,
    pub upsert_parents: Vec<ParentFact>,
    pub delete_parents: Vec<FactId>,
    pub upsert_partners: Vec<PartnerFact>,
    pub delete_partners: Vec<FactId>,
    pub upsert_relations: Vec<RelationFact>,
    pub delete_relations: Vec<FactId>,
    pub upsert_pins: Vec<Pin>,
    pub delete_pins: Vec<PinKey>,
}

impl ChangeSet {
    pub fn is_empty(&self) -> bool {
        self.upsert_people.is_empty()
            && self.delete_people.is_empty()
            && self.upsert_parents.is_empty()
            && self.delete_parents.is_empty()
            && self.upsert_partners.is_empty()
            && self.delete_partners.is_empty()
            && self.upsert_relations.is_empty()
            && self.delete_relations.is_empty()
            && self.upsert_pins.is_empty()
            && self.delete_pins.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub library: Library,
    pub changes: ChangeSet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sibling {
    pub person: PersonId,
    pub shared_parents: Vec<PersonId>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteImpact {
    pub parents: usize,
    pub partners: usize,
    pub relations: usize,
    pub pins: usize,
}

impl DeleteImpact {
    pub fn total(self) -> usize {
        self.parents + self.partners + self.relations + self.pins
    }
}

/// The complete in-memory state of one relationship library.
///
/// The maps are keyed by stable UUIDs and iterated in UUID order so graph
/// projections, exports, and tests are deterministic. `revision` is optimistic
/// concurrency metadata used by the storage layer, not relationship content.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    pub revision: u64,
    pub people: BTreeMap<PersonId, Person>,
    pub parent_facts: BTreeMap<FactId, ParentFact>,
    pub partner_facts: BTreeMap<FactId, PartnerFact>,
    pub relation_facts: BTreeMap<FactId, RelationFact>,
    pub pins: BTreeMap<PinKey, Pin>,
}

impl Default for Library {
    fn default() -> Self {
        Self::empty()
    }
}

impl Library {
    pub fn empty() -> Self {
        Self {
            revision: 0,
            people: BTreeMap::new(),
            parent_facts: BTreeMap::new(),
            partner_facts: BTreeMap::new(),
            relation_facts: BTreeMap::new(),
            pins: BTreeMap::new(),
        }
    }

    pub fn with_revision(mut self, revision: u64) -> Self {
        self.revision = revision;
        self
    }

    pub fn person(&self, id: PersonId) -> Option<&Person> {
        self.people.get(&id)
    }

    pub fn fact_count(&self) -> usize {
        self.parent_facts.len() + self.partner_facts.len() + self.relation_facts.len()
    }

    pub fn impact_of_delete_person(&self, id: PersonId) -> DeleteImpact {
        DeleteImpact {
            parents: self
                .parent_facts
                .values()
                .filter(|fact| fact.parent == id || fact.child == id)
                .count(),
            partners: self
                .partner_facts
                .values()
                .filter(|fact| fact.a == id || fact.b == id)
                .count(),
            relations: self
                .relation_facts
                .values()
                .filter(|fact| fact.from == id || fact.to == id)
                .count(),
            pins: self.pins.keys().filter(|key| key.person == id).count(),
        }
    }

    pub fn pinned_points(&self, layout: LayoutKind) -> BTreeMap<PersonId, Point> {
        self.pins
            .values()
            .filter(|pin| pin.layout == layout)
            .map(|pin| (pin.person, pin.point()))
            .collect()
    }

    /// Derive siblings from shared parents. These facts are never stored.
    pub fn siblings_of(&self, person: PersonId) -> Vec<Sibling> {
        let parents: BTreeSet<PersonId> = self
            .parent_facts
            .values()
            .filter(|fact| fact.child == person)
            .map(|fact| fact.parent)
            .collect();
        if parents.is_empty() {
            return Vec::new();
        }
        let mut siblings: BTreeMap<PersonId, BTreeSet<PersonId>> = BTreeMap::new();
        for fact in self.parent_facts.values() {
            if fact.child != person && parents.contains(&fact.parent) {
                siblings.entry(fact.child).or_default().insert(fact.parent);
            }
        }
        let mut result: Vec<Sibling> = siblings
            .into_iter()
            .filter(|(id, _)| self.people.contains_key(id))
            .map(|(person, shared)| Sibling {
                person,
                shared_parents: shared.into_iter().collect(),
            })
            .collect();
        result.sort_by(|left, right| {
            let left_name = self
                .people
                .get(&left.person)
                .map(|p| p.name.as_str())
                .unwrap_or("");
            let right_name = self
                .people
                .get(&right.person)
                .map(|p| p.name.as_str())
                .unwrap_or("");
            left_name.cmp(right_name).then(left.person.cmp(&right.person))
        });
        result
    }

    /// Validate all structural and content invariants. Used before commits and
    /// after importing untrusted data.
    pub fn validate(&self) -> Result<(), DomainError> {
        for (id, person) in &self.people {
            if *id != person.id {
                return Err(DomainError::validation("人物记录的键与人物 ID 不一致"));
            }
            person.validate().map_err(DomainError::Validation)?;
        }

        let mut seen = BTreeSet::new();
        for (id, fact) in &self.parent_facts {
            if *id != fact.id {
                return Err(DomainError::validation("亲子记录的键与事实 ID 不一致"));
            }
            if !self.people.contains_key(&fact.parent) {
                return Err(DomainError::validation(format!(
                    "亲子关系引用了不存在的父母：{}",
                    fact.parent
                )));
            }
            if !self.people.contains_key(&fact.child) {
                return Err(DomainError::validation(format!(
                    "亲子关系引用了不存在的子女：{}",
                    fact.child
                )));
            }
            fact.validate().map_err(DomainError::Validation)?;
            if !seen.insert(("parent", fact.dedupe_key())) {
                return Err(DomainError::DuplicateFact(format!("亲子关系 {}", fact.id)));
            }
        }
        self.ensure_acyclic()?;

        let mut seen = BTreeSet::new();
        for (id, fact) in &self.partner_facts {
            if *id != fact.id {
                return Err(DomainError::validation("伴侣记录的键与事实 ID 不一致"));
            }
            if !self.people.contains_key(&fact.a) {
                return Err(DomainError::validation(format!(
                    "伴侣关系引用了不存在的人物：{}",
                    fact.a
                )));
            }
            if !self.people.contains_key(&fact.b) {
                return Err(DomainError::validation(format!(
                    "伴侣关系引用了不存在的人物：{}",
                    fact.b
                )));
            }
            fact.validate().map_err(DomainError::Validation)?;
            if !seen.insert(("partner", fact.dedupe_key())) {
                return Err(DomainError::DuplicateFact(format!("伴侣关系 {}", fact.id)));
            }
        }

        let mut seen = BTreeSet::new();
        for (id, fact) in &self.relation_facts {
            if *id != fact.id {
                return Err(DomainError::validation("人际关系的键与事实 ID 不一致"));
            }
            if !self.people.contains_key(&fact.from) {
                return Err(DomainError::validation(format!(
                    "人际关系引用了不存在的人物：{}",
                    fact.from
                )));
            }
            if !self.people.contains_key(&fact.to) {
                return Err(DomainError::validation(format!(
                    "人际关系引用了不存在的人物：{}",
                    fact.to
                )));
            }
            fact.validate().map_err(DomainError::Validation)?;
            if !seen.insert(("relation", fact.dedupe_key())) {
                return Err(DomainError::DuplicateFact(format!("人际关系 {}", fact.id)));
            }
        }

        for (key, pin) in &self.pins {
            if *key != pin.key() {
                return Err(DomainError::validation("手工位置的键与位置记录不一致"));
            }
            if !self.people.contains_key(&pin.person) {
                return Err(DomainError::validation(format!(
                    "手工位置引用了不存在的人物：{}",
                    pin.person
                )));
            }
            pin.validate().map_err(DomainError::Validation)?;
        }
        Ok(())
    }

    fn ensure_acyclic(&self) -> Result<(), DomainError> {
        let mut indegree: BTreeMap<PersonId, usize> = self.people.keys().map(|id| (*id, 0)).collect();
        let mut outgoing: BTreeMap<PersonId, Vec<PersonId>> = BTreeMap::new();
        for fact in self.parent_facts.values() {
            *indegree.entry(fact.child).or_default() += 1;
            outgoing.entry(fact.parent).or_default().push(fact.child);
        }
        let mut queue: VecDeque<PersonId> = indegree
            .iter()
            .filter(|(_, count)| **count == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut visited = 0usize;
        while let Some(person) = queue.pop_front() {
            visited += 1;
            if let Some(children) = outgoing.get(&person) {
                for child in children {
                    if let Some(count) = indegree.get_mut(child) {
                        *count = count.saturating_sub(1);
                        if *count == 0 {
                            queue.push_back(*child);
                        }
                    }
                }
            }
        }
        // Isolated people and all acyclic parent edges are visited. Parallel
        // facts are counted and decremented individually, so they do not affect
        // acyclicity.
        if visited < self.people.len() {
            return Err(DomainError::ParentCycle);
        }
        Ok(())
    }

    /// Apply a command to a copy. The original library is never mutated; the
    /// caller swaps in `Applied::library` only after storage commits.
    pub fn apply(&self, command: Command) -> Result<Applied, DomainError> {
        let mut next = self.clone();
        let mut changes = ChangeSet::default();
        let now = Utc::now();

        match command {
            Command::CreatePerson(input) => {
                let mut id = PersonId::new();
                while next.people.contains_key(&id) {
                    id = PersonId::new();
                }
                let person = prepare_person(id, input, now, now)?;
                next.people.insert(id, person.clone());
                changes.upsert_people.push(person);
            }
            Command::UpdatePerson { id, input } => {
                let old = next.people.get(&id).ok_or(DomainError::PersonNotFound(id))?;
                let person = prepare_person(id, input, old.created_at, now)?;
                next.people.insert(id, person.clone());
                changes.upsert_people.push(person);
            }
            Command::DeletePerson { id } => {
                next.people.remove(&id).ok_or(DomainError::PersonNotFound(id))?;
                let parent_ids: Vec<FactId> = next
                    .parent_facts
                    .values()
                    .filter(|fact| fact.parent == id || fact.child == id)
                    .map(|fact| fact.id)
                    .collect();
                for fact_id in parent_ids {
                    next.parent_facts.remove(&fact_id);
                    changes.delete_parents.push(fact_id);
                }
                let partner_ids: Vec<FactId> = next
                    .partner_facts
                    .values()
                    .filter(|fact| fact.a == id || fact.b == id)
                    .map(|fact| fact.id)
                    .collect();
                for fact_id in partner_ids {
                    next.partner_facts.remove(&fact_id);
                    changes.delete_partners.push(fact_id);
                }
                let relation_ids: Vec<FactId> = next
                    .relation_facts
                    .values()
                    .filter(|fact| fact.from == id || fact.to == id)
                    .map(|fact| fact.id)
                    .collect();
                for fact_id in relation_ids {
                    next.relation_facts.remove(&fact_id);
                    changes.delete_relations.push(fact_id);
                }
                let pin_keys: Vec<PinKey> =
                    next.pins.keys().filter(|key| key.person == id).copied().collect();
                for key in pin_keys {
                    next.pins.remove(&key);
                    changes.delete_pins.push(key);
                }
                changes.delete_people.push(id);
            }
            Command::CreateParent(input) => {
                let mut id = FactId::new();
                while next.parent_facts.contains_key(&id) {
                    id = FactId::new();
                }
                let fact = prepare_parent(id, input, now, now)?;
                next.parent_facts.insert(id, fact.clone());
                changes.upsert_parents.push(fact);
            }
            Command::UpdateParent { id, input } => {
                let old = next.parent_facts.get(&id).ok_or(DomainError::FactNotFound(id))?;
                let fact = prepare_parent(id, input, old.created_at, now)?;
                next.parent_facts.insert(id, fact.clone());
                changes.upsert_parents.push(fact);
            }
            Command::DeleteParent { id } => {
                next.parent_facts
                    .remove(&id)
                    .ok_or(DomainError::FactNotFound(id))?;
                changes.delete_parents.push(id);
            }
            Command::CreatePartner(input) => {
                let mut id = FactId::new();
                while next.partner_facts.contains_key(&id) {
                    id = FactId::new();
                }
                let fact = prepare_partner(id, input, now, now)?;
                next.partner_facts.insert(id, fact.clone());
                changes.upsert_partners.push(fact);
            }
            Command::UpdatePartner { id, input } => {
                let old = next.partner_facts.get(&id).ok_or(DomainError::FactNotFound(id))?;
                let fact = prepare_partner(id, input, old.created_at, now)?;
                next.partner_facts.insert(id, fact.clone());
                changes.upsert_partners.push(fact);
            }
            Command::DeletePartner { id } => {
                next.partner_facts
                    .remove(&id)
                    .ok_or(DomainError::FactNotFound(id))?;
                changes.delete_partners.push(id);
            }
            Command::CreateRelation(input) => {
                let mut id = FactId::new();
                while next.relation_facts.contains_key(&id) {
                    id = FactId::new();
                }
                let fact = prepare_relation(id, input, now, now)?;
                next.relation_facts.insert(id, fact.clone());
                changes.upsert_relations.push(fact);
            }
            Command::CreateRelationship { relationship } => match relationship {
                NewRelationship::Parent {
                    parent,
                    child,
                    nature,
                    note,
                } => {
                    let parent = resolve_person_ref(&mut next, &mut changes, parent, now)?;
                    let child = resolve_person_ref(&mut next, &mut changes, child, now)?;
                    let mut id = FactId::new();
                    while next.parent_facts.contains_key(&id) {
                        id = FactId::new();
                    }
                    let fact = prepare_parent(
                        id,
                        ParentInput {
                            parent,
                            child,
                            nature,
                            note,
                        },
                        now,
                        now,
                    )?;
                    next.parent_facts.insert(id, fact.clone());
                    changes.upsert_parents.push(fact);
                }
                NewRelationship::Partner {
                    a,
                    b,
                    nature,
                    status,
                    period,
                    note,
                } => {
                    let a = resolve_person_ref(&mut next, &mut changes, a, now)?;
                    let b = resolve_person_ref(&mut next, &mut changes, b, now)?;
                    let mut id = FactId::new();
                    while next.partner_facts.contains_key(&id) {
                        id = FactId::new();
                    }
                    let fact = prepare_partner(
                        id,
                        PartnerInput {
                            a,
                            b,
                            nature,
                            status,
                            period,
                            note,
                        },
                        now,
                        now,
                    )?;
                    next.partner_facts.insert(id, fact.clone());
                    changes.upsert_partners.push(fact);
                }
                NewRelationship::Relation {
                    from,
                    to,
                    category,
                    label,
                    direction,
                    period,
                    note,
                } => {
                    let from = resolve_person_ref(&mut next, &mut changes, from, now)?;
                    let to = resolve_person_ref(&mut next, &mut changes, to, now)?;
                    let mut id = FactId::new();
                    while next.relation_facts.contains_key(&id) {
                        id = FactId::new();
                    }
                    let fact = prepare_relation(
                        id,
                        RelationInput {
                            from,
                            to,
                            category,
                            label,
                            direction,
                            period,
                            note,
                        },
                        now,
                        now,
                    )?;
                    next.relation_facts.insert(id, fact.clone());
                    changes.upsert_relations.push(fact);
                }
                NewRelationship::Parents {
                    first,
                    second,
                    child,
                    partner,
                } => {
                    if partner.is_some() && second.is_none() {
                        return Err(DomainError::validation("同时记录伴侣关系时需要填写两位父母"));
                    }
                    if !first.record_fact
                        && second.as_ref().is_none_or(|entry| !entry.record_fact)
                        && partner.is_none()
                    {
                        return Err(DomainError::validation("没有可保存的父母或伴侣关系"));
                    }
                    if !first.record_fact && matches!(&first.parent, PersonRef::New(_)) {
                        return Err(DomainError::validation("未新增亲子事实的父母只能引用已有人物"));
                    }
                    if let Some(entry) = &second
                        && !entry.record_fact
                        && matches!(&entry.parent, PersonRef::New(_))
                    {
                        return Err(DomainError::validation("未新增亲子事实的父母只能引用已有人物"));
                    }
                    let first_id = resolve_person_ref(&mut next, &mut changes, first.parent, now)?;
                    let second_info = match second {
                        Some(entry) => {
                            let id = resolve_person_ref(&mut next, &mut changes, entry.parent, now)?;
                            Some((id, entry.record_fact, entry.nature, entry.note))
                        }
                        None => None,
                    };
                    let child_id = resolve_person_ref(&mut next, &mut changes, child, now)?;
                    if let Some((second_id, ..)) = &second_info
                        && *second_id == first_id
                    {
                        return Err(DomainError::validation("父母一和父母二不能是同一个人"));
                    }
                    if child_id == first_id
                        || second_info
                            .as_ref()
                            .is_some_and(|(second_id, ..)| *second_id == child_id)
                    {
                        return Err(DomainError::validation("父母与子女不能是同一个人"));
                    }
                    if first.record_fact {
                        add_parent_fact(
                            &mut next,
                            &mut changes,
                            first_id,
                            child_id,
                            first.nature,
                            first.note,
                            now,
                        )?;
                    }
                    if let Some((second_id, true, nature, note)) = second_info.as_ref() {
                        add_parent_fact(
                            &mut next,
                            &mut changes,
                            *second_id,
                            child_id,
                            *nature,
                            note.clone(),
                            now,
                        )?;
                    }
                    if let Some(partner) = partner {
                        let second_id = second_info
                            .as_ref()
                            .map(|(id, ..)| *id)
                            .ok_or_else(|| DomainError::validation("同时记录伴侣关系时需要填写两位父母"))?;
                        let mut id = FactId::new();
                        while next.partner_facts.contains_key(&id) {
                            id = FactId::new();
                        }
                        let fact = prepare_partner(
                            id,
                            PartnerInput {
                                a: first_id,
                                b: second_id,
                                nature: partner.nature,
                                status: partner.status,
                                period: partner.period,
                                note: partner.note,
                            },
                            now,
                            now,
                        )?;
                        next.partner_facts.insert(id, fact.clone());
                        changes.upsert_partners.push(fact);
                    }
                }
            },
            Command::UpdateRelation { id, input } => {
                let old = next
                    .relation_facts
                    .get(&id)
                    .ok_or(DomainError::FactNotFound(id))?;
                let fact = prepare_relation(id, input, old.created_at, now)?;
                next.relation_facts.insert(id, fact.clone());
                changes.upsert_relations.push(fact);
            }
            Command::DeleteRelation { id } => {
                next.relation_facts
                    .remove(&id)
                    .ok_or(DomainError::FactNotFound(id))?;
                changes.delete_relations.push(id);
            }
            Command::SetPin { layout, person, x, y } => {
                if !next.people.contains_key(&person) {
                    return Err(DomainError::PersonNotFound(person));
                }
                let pin = Pin { layout, person, x, y };
                pin.validate().map_err(DomainError::Validation)?;
                next.pins.insert(pin.key(), pin);
                changes.upsert_pins.push(pin);
            }
            Command::ClearPin { layout, person } => {
                let key = PinKey { layout, person };
                if next.pins.remove(&key).is_some() {
                    changes.delete_pins.push(key);
                }
            }
            Command::ClearLayoutPins { layout } => {
                let keys: Vec<PinKey> = next
                    .pins
                    .keys()
                    .filter(|key| key.layout == layout)
                    .copied()
                    .collect();
                for key in keys {
                    next.pins.remove(&key);
                    changes.delete_pins.push(key);
                }
            }
        }

        if changes.is_empty() {
            return Ok(Applied {
                library: self.clone(),
                changes,
            });
        }
        next.validate()?;
        next.revision = self.revision.checked_add(1).unwrap_or(self.revision);
        Ok(Applied {
            library: next,
            changes,
        })
    }
}

fn resolve_person_ref(
    next: &mut Library,
    changes: &mut ChangeSet,
    person: PersonRef,
    now: DateTime<Utc>,
) -> Result<PersonId, DomainError> {
    match person {
        PersonRef::Existing(id) => {
            if !next.people.contains_key(&id) {
                return Err(DomainError::PersonNotFound(id));
            }
            Ok(id)
        }
        PersonRef::New(input) => {
            let mut id = PersonId::new();
            while next.people.contains_key(&id) {
                id = PersonId::new();
            }
            let person = prepare_person(id, input, now, now)?;
            next.people.insert(id, person.clone());
            changes.upsert_people.push(person);
            Ok(id)
        }
    }
}

fn add_parent_fact(
    next: &mut Library,
    changes: &mut ChangeSet,
    parent: PersonId,
    child: PersonId,
    nature: ParentNature,
    note: String,
    now: DateTime<Utc>,
) -> Result<(), DomainError> {
    let mut id = FactId::new();
    while next.parent_facts.contains_key(&id) {
        id = FactId::new();
    }
    let fact = prepare_parent(
        id,
        ParentInput {
            parent,
            child,
            nature,
            note,
        },
        now,
        now,
    )?;
    next.parent_facts.insert(id, fact.clone());
    changes.upsert_parents.push(fact);
    Ok(())
}

fn prepare_person(
    id: PersonId,
    input: PersonInput,
    created_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<Person, DomainError> {
    let name = input.name.trim().to_owned();
    let notes = input.notes.trim().to_owned();
    let mut aliases = Vec::new();
    let mut seen = BTreeSet::new();
    for alias in input.aliases {
        let alias = alias.trim().to_owned();
        if !alias.is_empty() && seen.insert(alias.clone()) {
            aliases.push(alias);
        }
    }
    let person = Person {
        id,
        name,
        aliases,
        gender: input.gender,
        life_status: input.life_status,
        birth_date: input.birth_date,
        death_date: input.death_date,
        notes,
        created_at,
        updated_at: now,
    };
    person.validate().map_err(DomainError::Validation)?;
    Ok(person)
}

fn prepare_parent(
    id: FactId,
    input: ParentInput,
    created_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<ParentFact, DomainError> {
    let fact = ParentFact {
        id,
        parent: input.parent,
        child: input.child,
        nature: input.nature,
        note: input.note.trim().to_owned(),
        created_at,
        updated_at: now,
    };
    fact.validate().map_err(DomainError::Validation)?;
    Ok(fact)
}

fn prepare_partner(
    id: FactId,
    input: PartnerInput,
    created_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<PartnerFact, DomainError> {
    let (a, b) = if input.a <= input.b {
        (input.a, input.b)
    } else {
        (input.b, input.a)
    };
    let fact = PartnerFact {
        id,
        a,
        b,
        nature: input.nature,
        status: input.status,
        period: input.period,
        note: input.note.trim().to_owned(),
        created_at,
        updated_at: now,
    };
    fact.validate().map_err(DomainError::Validation)?;
    Ok(fact)
}

fn prepare_relation(
    id: FactId,
    input: RelationInput,
    created_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Result<RelationFact, DomainError> {
    let (from, to) = if input.direction == RelationDirection::Symmetric && input.from > input.to {
        (input.to, input.from)
    } else {
        (input.from, input.to)
    };
    let fact = RelationFact {
        id,
        from,
        to,
        category: input.category,
        label: input.label.trim().to_owned(),
        direction: input.direction,
        period: input.period,
        note: input.note.trim().to_owned(),
        created_at,
        updated_at: now,
    };
    fact.validate().map_err(DomainError::Validation)?;
    Ok(fact)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ParentNature, PartnerNature, PartnerStatus, RelationCategory, RelationDirection};

    fn person(name: &str) -> PersonInput {
        PersonInput {
            name: name.to_owned(),
            aliases: Vec::new(),
            gender: Gender::Unknown,
            life_status: LifeStatus::Unknown,
            birth_date: None,
            death_date: None,
            notes: String::new(),
        }
    }

    fn add(lib: &Library, input: PersonInput) -> Applied {
        lib.apply(Command::CreatePerson(input)).unwrap()
    }

    fn parent(lib: &Library, parent: PersonId, child: PersonId) -> Result<Applied, DomainError> {
        lib.apply(Command::CreateParent(ParentInput {
            parent,
            child,
            nature: ParentNature::Biological,
            note: String::new(),
        }))
    }

    #[test]
    fn person_crud_persists_fields_and_cleans_aliases() {
        let mut lib = Library::empty();
        let applied = add(
            &lib,
            PersonInput {
                name: "  张三  ".into(),
                aliases: vec![" 三儿 ".into(), "".into(), "三儿".into(), "阿三".into()],
                gender: Gender::Male,
                life_status: LifeStatus::Living,
                birth_date: Some("1987".parse().unwrap()),
                death_date: None,
                notes: "  建筑师  ".into(),
            },
        );
        lib = applied.library;
        assert_eq!(lib.revision, 1);
        let (id, p) = lib.people.iter().next().unwrap();
        assert_eq!(p.name, "张三");
        assert_eq!(p.aliases, vec!["三儿", "阿三"]);
        assert_eq!(p.notes, "建筑师");
        let updated = lib
            .apply(Command::UpdatePerson {
                id: *id,
                input: PersonInput {
                    name: "张三丰".into(),
                    ..person("x")
                },
            })
            .unwrap();
        assert_eq!(updated.library.people[id].name, "张三丰");
        assert_eq!(updated.library.people[id].created_at, lib.people[id].created_at);
        let deleted = updated.library.apply(Command::DeletePerson { id: *id }).unwrap();
        assert!(deleted.library.people.is_empty());
    }

    #[test]
    fn rejects_self_edges_duplicates_and_invalid_dates() {
        let lib = add(&Library::empty(), person("甲")).library;
        let id = *lib.people.keys().next().unwrap();
        assert!(matches!(parent(&lib, id, id), Err(DomainError::Validation(_))));
        assert!(matches!(
            lib.apply(Command::CreateRelation(RelationInput {
                from: id,
                to: id,
                category: RelationCategory::Other,
                label: "朋友".into(),
                direction: RelationDirection::Symmetric,
                period: Period::default(),
                note: String::new(),
            })),
            Err(DomainError::Validation(_))
        ));
        let mut bad = person("乙");
        bad.life_status = LifeStatus::Living;
        bad.death_date = Some("2000".parse().unwrap());
        assert!(matches!(
            lib.apply(Command::CreatePerson(bad)),
            Err(DomainError::Validation(_))
        ));
    }

    #[test]
    fn parent_cycle_is_rejected_and_crud_keeps_acyclic_state() {
        let mut lib = Library::empty();
        let mut ids = Vec::new();
        for n in ["甲", "乙", "丙"] {
            let a = add(&lib, person(n));
            ids.push(
                *a.library
                    .people
                    .keys()
                    .find(|id| !lib.people.contains_key(id))
                    .unwrap(),
            );
            lib = a.library;
        }
        lib = parent(&lib, ids[0], ids[1]).unwrap().library;
        lib = parent(&lib, ids[1], ids[2]).unwrap().library;
        assert!(matches!(
            parent(&lib, ids[2], ids[0]),
            Err(DomainError::ParentCycle)
        ));
        let fact_id = lib.parent_facts.keys().next().copied().unwrap();
        let updated = lib
            .apply(Command::UpdateParent {
                id: fact_id,
                input: ParentInput {
                    parent: ids[0],
                    child: ids[1],
                    nature: ParentNature::Adoptive,
                    note: String::new(),
                },
            })
            .unwrap();
        assert_eq!(
            updated.library.parent_facts[&fact_id].nature,
            ParentNature::Adoptive
        );
        // Same endpoints with a different nature are a distinct fact.
        assert!(parent(&updated.library, ids[0], ids[1]).is_ok());
    }

    #[test]
    fn duplicate_facts_are_rejected_but_notes_and_periods_can_differ() {
        let mut lib = Library::empty();
        for name in ["甲", "乙", "丙"] {
            lib = add(&lib, person(name)).library;
        }
        let by_name = |lib: &Library, name: &str| *lib.people.iter().find(|(_, p)| p.name == name).unwrap().0;
        let (a, b) = (by_name(&lib, "甲"), by_name(&lib, "乙"));
        let first = lib
            .apply(Command::CreateRelation(RelationInput {
                from: a,
                to: b,
                category: RelationCategory::Social,
                label: "朋友".into(),
                direction: RelationDirection::Symmetric,
                period: Period::default(),
                note: "旧备注".into(),
            }))
            .unwrap();
        assert!(
            first
                .library
                .apply(Command::CreateRelation(RelationInput {
                    from: b,
                    to: a,
                    category: RelationCategory::Social,
                    label: " 朋友 ".into(),
                    direction: RelationDirection::Symmetric,
                    period: Period::default(),
                    note: "新备注".into(),
                }))
                .is_err()
        );
        // A different period makes it a different fact.
        assert!(
            first
                .library
                .apply(Command::CreateRelation(RelationInput {
                    from: b,
                    to: a,
                    category: RelationCategory::Social,
                    label: "朋友".into(),
                    direction: RelationDirection::Symmetric,
                    period: Period {
                        start: Some("2020".parse().unwrap()),
                        end: None
                    },
                    note: String::new(),
                }))
                .is_ok()
        );
    }

    #[test]
    fn siblings_are_derived_from_any_shared_parent() {
        let mut lib = Library::empty();
        for n in ["父", "母", "甲", "乙", "丙"] {
            lib = add(&lib, person(n)).library;
        }
        let id = |name: &str| *lib.people.iter().find(|(_, p)| p.name == name).unwrap().0;
        let (father, mother, a, b, c) = (id("父"), id("母"), id("甲"), id("乙"), id("丙"));
        lib = parent(&lib, father, a).unwrap().library;
        lib = parent(&lib, mother, a).unwrap().library;
        lib = parent(&lib, father, b).unwrap().library;
        lib = parent(&lib, mother, b).unwrap().library;
        lib = parent(&lib, father, c).unwrap().library;
        assert_eq!(lib.siblings_of(a).len(), 2);
        let b_sibs = lib.siblings_of(b);
        let b_sib = b_sibs.iter().find(|sibling| sibling.person == a).unwrap();
        assert_eq!(
            b_sib.shared_parents.iter().copied().collect::<BTreeSet<_>>(),
            [father, mother].into_iter().collect::<BTreeSet<_>>()
        );
        let c_sib = lib.siblings_of(c).into_iter().find(|s| s.person == a).unwrap();
        assert_eq!(c_sib.shared_parents, vec![father]);
        // The derived edge is not in the stored fact maps.
        assert_eq!(lib.parent_facts.len(), 5);
    }

    #[test]
    fn deleting_a_person_cascades_facts_and_pins_in_one_changeset() {
        let mut lib = Library::empty();
        for n in ["甲", "乙", "丙"] {
            lib = add(&lib, person(n)).library;
        }
        let id = |name: &str| *lib.people.iter().find(|(_, p)| p.name == name).unwrap().0;
        let (a, b, c) = (id("甲"), id("乙"), id("丙"));
        lib = parent(&lib, a, c).unwrap().library;
        lib = lib
            .apply(Command::CreatePartner(PartnerInput {
                a,
                b,
                nature: PartnerNature::Marriage,
                status: PartnerStatus::Ongoing,
                period: Period::default(),
                note: String::new(),
            }))
            .unwrap()
            .library;
        lib = lib
            .apply(Command::CreateRelation(RelationInput {
                from: b,
                to: c,
                category: RelationCategory::Social,
                label: "朋友".into(),
                direction: RelationDirection::Directed,
                period: Period::default(),
                note: String::new(),
            }))
            .unwrap()
            .library;
        lib = lib
            .apply(Command::SetPin {
                layout: LayoutKind::Family,
                person: a,
                x: 10.0,
                y: 20.0,
            })
            .unwrap()
            .library;
        let impact = lib.impact_of_delete_person(a);
        assert_eq!(
            impact,
            DeleteImpact {
                parents: 1,
                partners: 1,
                relations: 0,
                pins: 1
            }
        );
        let applied = lib.apply(Command::DeletePerson { id: a }).unwrap();
        assert!(!applied.library.people.contains_key(&a));
        assert_eq!(applied.changes.delete_people, vec![a]);
        assert_eq!(applied.changes.delete_parents.len(), 1);
        assert_eq!(applied.changes.delete_partners.len(), 1);
        assert_eq!(applied.changes.delete_pins.len(), 1);
        assert!(applied.library.validate().is_ok());
        assert_eq!(applied.library.relation_facts.len(), 1);
    }

    #[test]
    fn pins_are_per_layout_and_clear_commands_are_idempotent() {
        let mut lib = add(&Library::empty(), person("甲")).library;
        let id = *lib.people.keys().next().unwrap();
        let before = lib.clone();
        let noop = lib
            .apply(Command::ClearPin {
                layout: LayoutKind::Force,
                person: id,
            })
            .unwrap();
        assert_eq!(noop.library.revision, before.revision);
        assert!(noop.changes.is_empty());
        lib = lib
            .apply(Command::SetPin {
                layout: LayoutKind::Family,
                person: id,
                x: 5.0,
                y: -2.0,
            })
            .unwrap()
            .library;
        lib = lib
            .apply(Command::SetPin {
                layout: LayoutKind::Force,
                person: id,
                x: 9.0,
                y: 4.0,
            })
            .unwrap()
            .library;
        assert_eq!(lib.pins.len(), 2);
        let cleared = lib
            .apply(Command::ClearLayoutPins {
                layout: LayoutKind::Family,
            })
            .unwrap();
        assert_eq!(cleared.library.pins.len(), 1);
        assert_eq!(
            cleared.library.pins.keys().next().unwrap().layout,
            LayoutKind::Force
        );
        assert!(
            lib.apply(Command::SetPin {
                layout: LayoutKind::Force,
                person: id,
                x: f64::NAN,
                y: 0.0
            })
            .is_err()
        );
    }

    #[test]
    fn create_relationship_commits_one_or_two_new_people_with_the_fact() {
        let lib = add(&Library::empty(), person("现有")).library;
        let existing = *lib.people.keys().next().unwrap();
        let applied = lib
            .apply(Command::CreateRelationship {
                relationship: NewRelationship::Partner {
                    a: PersonRef::Existing(existing),
                    b: PersonRef::New(PersonInput {
                        name: " 新伴侣 ".into(),
                        aliases: vec![" 新娘 ".into(), "".into(), "伴侣".into()],
                        gender: Gender::Female,
                        life_status: LifeStatus::Living,
                        birth_date: Some("1990-05".parse().unwrap()),
                        death_date: None,
                        notes: "  伴侣备注  ".into(),
                    }),
                    nature: PartnerNature::Marriage,
                    status: PartnerStatus::Ongoing,
                    period: Period {
                        start: None,
                        end: None,
                    },
                    note: "  备注  ".into(),
                },
            })
            .unwrap();
        assert_eq!(applied.library.revision, 2);
        assert_eq!(applied.library.people.len(), 2);
        assert_eq!(applied.changes.upsert_people.len(), 1);
        assert_eq!(applied.changes.upsert_partners.len(), 1);
        let new_id = applied
            .library
            .people
            .keys()
            .copied()
            .find(|id| *id != existing)
            .unwrap();
        assert_eq!(applied.library.people[&new_id].name, "新伴侣");
        let stored = &applied.library.people[&new_id];
        assert_eq!(stored.aliases, vec!["新娘", "伴侣"]);
        assert_eq!(stored.gender, Gender::Female);
        assert_eq!(stored.life_status, LifeStatus::Living);
        assert_eq!(
            stored.birth_date.map(|date| date.to_string()).as_deref(),
            Some("1990-05")
        );
        assert_eq!(stored.death_date, None);
        assert_eq!(stored.notes, "伴侣备注");
        let fact = applied.library.partner_facts.values().next().unwrap();
        assert_eq!((fact.a, fact.b), (existing, new_id));
        assert_eq!(fact.note, "备注");
        assert!(applied.library.validate().is_ok());

        let both_new = applied
            .library
            .apply(Command::CreateRelationship {
                relationship: NewRelationship::Parent {
                    parent: PersonRef::New(person("新父母")),
                    child: PersonRef::New(person("新子女")),
                    nature: ParentNature::Adoptive,
                    note: String::new(),
                },
            })
            .unwrap();
        assert_eq!(both_new.library.revision, 3);
        assert_eq!(both_new.library.people.len(), 4);
        assert_eq!(both_new.changes.upsert_people.len(), 2);
        assert_eq!(both_new.changes.upsert_parents.len(), 1);
        let parent_fact = both_new.library.parent_facts.values().next().unwrap();
        assert_ne!(parent_fact.parent, parent_fact.child);
        assert_eq!(both_new.library.people[&parent_fact.parent].name, "新父母");
        assert_eq!(both_new.library.people[&parent_fact.child].name, "新子女");
        assert!(both_new.library.validate().is_ok());
    }

    #[test]
    fn create_relationship_rolls_back_new_people_when_relation_is_invalid() {
        let lib = add(&Library::empty(), person("现有")).library;
        let existing = *lib.people.keys().next().unwrap();
        let before = lib.clone();
        let err = lib
            .apply(Command::CreateRelationship {
                relationship: NewRelationship::Relation {
                    from: PersonRef::Existing(existing),
                    to: PersonRef::New(person("将被回滚")),
                    category: RelationCategory::Social,
                    label: "   ".into(),
                    direction: RelationDirection::Symmetric,
                    period: Period {
                        start: None,
                        end: None,
                    },
                    note: String::new(),
                },
            })
            .unwrap_err();
        assert!(matches!(err, DomainError::Validation(_)));
        assert_eq!(lib, before);

        let missing = PersonId::new();
        let err = lib
            .apply(Command::CreateRelationship {
                relationship: NewRelationship::Parent {
                    parent: PersonRef::New(person("不应留下")),
                    child: PersonRef::Existing(missing),
                    nature: ParentNature::Biological,
                    note: String::new(),
                },
            })
            .unwrap_err();
        assert!(matches!(err, DomainError::PersonNotFound(id) if id == missing));
        assert_eq!(lib, before);
    }

    #[test]
    fn parents_group_commits_two_parents_optional_partner_and_new_people_together() {
        let applied = Library::empty()
            .apply(Command::CreateRelationship {
                relationship: NewRelationship::Parents {
                    first: Box::new(NewParentLink {
                        parent: PersonRef::New(person("父亲")),
                        record_fact: true,
                        nature: ParentNature::Biological,
                        note: "  父方备注  ".into(),
                    }),
                    second: Some(Box::new(NewParentLink {
                        parent: PersonRef::New(person("母亲")),
                        record_fact: true,
                        nature: ParentNature::Adoptive,
                        note: "母方备注".into(),
                    })),
                    child: PersonRef::New(person("孩子")),
                    partner: Some(Box::new(NewParentsPartner {
                        nature: PartnerNature::Marriage,
                        status: PartnerStatus::Ongoing,
                        period: Period {
                            start: None,
                            end: None,
                        },
                        note: "共同养育".into(),
                    })),
                },
            })
            .unwrap();
        assert_eq!(applied.library.revision, 1);
        assert_eq!(applied.library.people.len(), 3);
        assert_eq!(applied.library.parent_facts.len(), 2);
        assert_eq!(applied.library.partner_facts.len(), 1);
        assert_eq!(applied.changes.upsert_people.len(), 3);
        assert_eq!(applied.changes.upsert_parents.len(), 2);
        assert_eq!(applied.changes.upsert_partners.len(), 1);
        let by_name = |name: &str| {
            applied
                .library
                .people
                .values()
                .find(|person| person.name == name)
                .unwrap()
        };
        let father = by_name("父亲");
        let mother = by_name("母亲");
        let child = by_name("孩子");
        let father_fact = applied
            .library
            .parent_facts
            .values()
            .find(|fact| fact.parent == father.id)
            .unwrap();
        assert_eq!(father_fact.child, child.id);
        assert_eq!(father_fact.nature, ParentNature::Biological);
        assert_eq!(father_fact.note, "父方备注");
        let mother_fact = applied
            .library
            .parent_facts
            .values()
            .find(|fact| fact.parent == mother.id)
            .unwrap();
        assert_eq!(mother_fact.child, child.id);
        assert_eq!(mother_fact.nature, ParentNature::Adoptive);
        assert_eq!(mother_fact.note, "母方备注");
        let partner = applied.library.partner_facts.values().next().unwrap();
        assert_eq!(
            (partner.a, partner.b),
            (father.id.min(mother.id), father.id.max(mother.id))
        );
        assert_eq!(partner.nature, PartnerNature::Marriage);
        assert_eq!(partner.status, PartnerStatus::Ongoing);
        assert_eq!(partner.note, "共同养育");
        assert!(applied.library.validate().is_ok());
    }

    #[test]
    fn completing_a_second_parent_keeps_the_existing_first_parent_fact_once() {
        let mut lib = add(&Library::empty(), person("母亲")).library;
        let mother = *lib.people.keys().next().unwrap();
        lib = add(&lib, person("大儿子")).library;
        let child = *lib.people.keys().find(|id| **id != mother).unwrap();
        lib = lib
            .apply(Command::CreateParent(ParentInput {
                parent: mother,
                child,
                nature: ParentNature::Biological,
                note: "原先的单亲记录".into(),
            }))
            .unwrap()
            .library;
        let before = lib.clone();
        let applied = lib
            .apply(Command::CreateRelationship {
                relationship: NewRelationship::Parents {
                    first: Box::new(NewParentLink {
                        parent: PersonRef::Existing(mother),
                        record_fact: false,
                        nature: ParentNature::Biological,
                        note: String::new(),
                    }),
                    second: Some(Box::new(NewParentLink {
                        parent: PersonRef::New(person("父亲")),
                        record_fact: true,
                        nature: ParentNature::Biological,
                        note: "补录父亲".into(),
                    })),
                    child: PersonRef::Existing(child),
                    partner: Some(Box::new(NewParentsPartner {
                        nature: PartnerNature::Marriage,
                        status: PartnerStatus::Ongoing,
                        period: Period {
                            start: None,
                            end: None,
                        },
                        note: String::new(),
                    })),
                },
            })
            .unwrap();
        assert_eq!(applied.library.revision, before.revision + 1);
        assert_eq!(applied.library.people.len(), 3);
        assert_eq!(applied.library.parent_facts.len(), 2);
        assert_eq!(applied.library.partner_facts.len(), 1);
        assert_eq!(applied.changes.upsert_people.len(), 1);
        assert_eq!(applied.changes.upsert_parents.len(), 1);
        assert_eq!(applied.changes.upsert_partners.len(), 1);
        let mother_fact = applied
            .library
            .parent_facts
            .values()
            .find(|fact| fact.parent == mother)
            .unwrap();
        assert_eq!(mother_fact.child, child);
        assert_eq!(mother_fact.note, "原先的单亲记录");
        let father = applied
            .library
            .people
            .values()
            .find(|person| person.name == "父亲")
            .unwrap();
        let father_fact = applied
            .library
            .parent_facts
            .values()
            .find(|fact| fact.parent == father.id)
            .unwrap();
        assert_eq!(father_fact.child, child);
        assert_eq!(father_fact.note, "补录父亲");
        let partner = applied.library.partner_facts.values().next().unwrap();
        assert_eq!(
            (partner.a, partner.b),
            (father.id.min(mother), father.id.max(mother))
        );
        assert!(applied.library.validate().is_ok());
    }

    #[test]
    fn parents_group_rolls_back_new_parents_on_invalid_child_or_missing_partner() {
        let lib = add(&Library::empty(), person("现有")).library;
        let existing = *lib.people.keys().next().unwrap();
        let before = lib.clone();
        let err = lib
            .apply(Command::CreateRelationship {
                relationship: NewRelationship::Parents {
                    first: Box::new(NewParentLink {
                        parent: PersonRef::Existing(existing),
                        record_fact: true,
                        nature: ParentNature::Biological,
                        note: String::new(),
                    }),
                    second: Some(Box::new(NewParentLink {
                        parent: PersonRef::New(person("不应留下")),
                        record_fact: true,
                        nature: ParentNature::Biological,
                        note: String::new(),
                    })),
                    child: PersonRef::Existing(existing),
                    partner: Some(Box::new(NewParentsPartner {
                        nature: PartnerNature::Marriage,
                        status: PartnerStatus::Ongoing,
                        period: Period {
                            start: None,
                            end: None,
                        },
                        note: String::new(),
                    })),
                },
            })
            .unwrap_err();
        assert!(matches!(err, DomainError::Validation(_)));
        assert_eq!(lib, before);
        assert_eq!(lib.people.len(), 1);

        let err = lib
            .apply(Command::CreateRelationship {
                relationship: NewRelationship::Parents {
                    first: Box::new(NewParentLink {
                        parent: PersonRef::Existing(existing),
                        record_fact: true,
                        nature: ParentNature::Biological,
                        note: String::new(),
                    }),
                    second: None,
                    child: PersonRef::New(person("孩子")),
                    partner: Some(Box::new(NewParentsPartner {
                        nature: PartnerNature::Marriage,
                        status: PartnerStatus::Ongoing,
                        period: Period {
                            start: None,
                            end: None,
                        },
                        note: String::new(),
                    })),
                },
            })
            .unwrap_err();
        assert!(matches!(err, DomainError::Validation(_)));
        assert_eq!(lib, before);
    }
}
