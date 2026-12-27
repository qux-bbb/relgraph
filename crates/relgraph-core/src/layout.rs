use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{
    graph::{EdgeKind, GraphProjection},
    ids::PersonId,
    viewport::{Bounds2, Point},
};

pub const DEFAULT_LAYOUT_SEED: u64 = 0x5245_4c47_5241_5048;
pub const NODE_RADIUS: f64 = 29.0;
/// Relationship-network forces are tuned so family clusters stay compact:
/// partners sit close together, children settle below their parents, and
/// other relationships only bridge clusters without stretching the whole map.
const FORCE_REPULSION_RADIUS: f64 = 42.0;
const FORCE_INITIAL_ORBIT: f64 = 112.0;
const FORCE_PARTNER_REST: f64 = 138.0;
const FORCE_PARTNER_STIFFNESS: f64 = 0.34;
const FORCE_PARENT_DROP: f64 = 158.0;
const FORCE_PARENT_STIFFNESS: f64 = 0.24;
const FORCE_RELATION_STIFFNESS: f64 = 0.12;
const FORCE_NODE_CLEARANCE: f64 = 116.0;
const FORCE_GRAVITY: f64 = 0.016;
const FORCE_TEMPERATURE: f64 = 150.0;
const FAMILY_H_GAP: f64 = 232.0;
const FAMILY_V_GAP: f64 = 218.0;
/// Center-to-center distance between partners inside one family unit.
const FAMILY_PARTNER_GAP: f64 = 172.0;
/// Free horizontal gap between sibling family-unit subtrees.
const FAMILY_UNIT_GAP: f64 = 116.0;
const COMPONENT_GAP_X: f64 = 140.0;
const COMPONENT_GAP_Y: f64 = 150.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutEdge {
    pub from: PersonId,
    pub to: PersonId,
    pub kind: EdgeKind,
    pub weight: f64,
}

impl LayoutEdge {
    pub fn from_projected(edge: &crate::graph::ProjectedEdge) -> Self {
        let weight = match edge.kind {
            EdgeKind::Parent => 1.0,
            EdgeKind::Partner => 1.35,
            EdgeKind::Relation(_) => 0.6,
        };
        Self {
            from: edge.from,
            to: edge.to,
            kind: edge.kind,
            weight,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutInput {
    pub nodes: Vec<PersonId>,
    pub edges: Vec<LayoutEdge>,
    pub pinned: BTreeMap<PersonId, Point>,
    /// Positions from the previous layout are used as starting guesses for
    /// force layouts so small edits do not make the whole graph jump.
    pub previous: BTreeMap<PersonId, Point>,
    pub seed: u64,
}

impl LayoutInput {
    pub fn from_projection(
        projection: &GraphProjection,
        pinned: BTreeMap<PersonId, Point>,
        previous: BTreeMap<PersonId, Point>,
        seed: u64,
    ) -> Self {
        let mut nodes = projection.nodes.clone();
        nodes.sort();
        nodes.dedup();
        let mut edges: Vec<LayoutEdge> = projection.edges.iter().map(LayoutEdge::from_projected).collect();
        edges.sort_by_key(|edge| (edge.from, edge.to, edge.kind));
        Self {
            nodes,
            edges,
            pinned,
            previous,
            seed,
        }
    }
}

struct FamilyBlock {
    width: f64,
    height: f64,
    local: Vec<(usize, Point)>,
    first_node: PersonId,
}

/// Compute deterministic world-space positions for a graph.
///
/// The caller is expected to pass the visible projection's nodes and edges.
/// Grouping, pull, and generation constraints only use data in `input`, so
/// filtering never leaks hidden people into the layout.
pub fn layout(kind: crate::model::LayoutKind, input: &LayoutInput) -> BTreeMap<PersonId, Point> {
    match kind {
        crate::model::LayoutKind::Force => layout_force(input),
        crate::model::LayoutKind::Family => layout_family(input),
    }
}

/// World-space bounds including room for names, life metadata, and selection
/// halos so fit-to-content does not clip labels.
pub fn content_bounds(nodes: &[PersonId], positions: &BTreeMap<PersonId, Point>) -> Option<Bounds2> {
    let mut points = Vec::with_capacity(nodes.len() * 2);
    for node in nodes {
        if let Some(point) = positions.get(node).filter(|point| point.is_finite()) {
            points.push(Point::new(point.x - 76.0, point.y - 50.0));
            points.push(Point::new(point.x + 76.0, point.y + 92.0));
        }
    }
    Bounds2::from_points(points)
}

fn layout_force(input: &LayoutInput) -> BTreeMap<PersonId, Point> {
    let mut nodes = input.nodes.clone();
    nodes.sort();
    nodes.dedup();
    let n = nodes.len();
    if n == 0 {
        return BTreeMap::new();
    }
    let index_by_id: BTreeMap<PersonId, usize> = nodes.iter().enumerate().map(|(i, id)| (*id, i)).collect();

    let mut positions = vec![Point::default(); n];
    let mut pinned = vec![false; n];
    for (i, node) in nodes.iter().enumerate() {
        if let Some(point) = input.pinned.get(node).filter(|point| point.is_finite()) {
            positions[i] = *point;
            pinned[i] = true;
        } else if let Some(point) = input.previous.get(node).filter(|point| point.is_finite()) {
            positions[i] = *point;
        } else if n == 1 {
            positions[i] = Point::default();
        } else {
            let angle = std::f64::consts::TAU * (i as f64) / (n as f64);
            let jitter = 0.82 + 0.36 * hash_unit(input.seed, node.as_uuid().as_bytes());
            let radius = FORCE_INITIAL_ORBIT * (0.72 * (n as f64).sqrt() + 0.6) * jitter;
            positions[i] = Point::new(radius * angle.cos(), radius * angle.sin());
        }
    }

    // Several facts can describe the same pair (for example two parent
    // natures). They should not multiply the layout pull, so keep one force
    // per pair and structural kind, preferring the strongest weight.
    let mut unique: BTreeMap<(usize, usize, u8), (EdgeKind, f64)> = BTreeMap::new();
    for edge in &input.edges {
        let Some(&from) = index_by_id.get(&edge.from) else {
            continue;
        };
        let Some(&to) = index_by_id.get(&edge.to) else {
            continue;
        };
        if from == to {
            continue;
        }
        // Parent direction is semantic (parent above child); partner and
        // other relations are mirrored so reversed facts share one spring.
        let (key_from, key_to, group) = match edge.kind {
            EdgeKind::Parent => (from, to, 0),
            EdgeKind::Partner => (from.min(to), from.max(to), 1),
            EdgeKind::Relation(_) => (from.min(to), from.max(to), 2),
        };
        unique
            .entry((key_from, key_to, group))
            .and_modify(|(_, weight)| *weight = weight.max(edge.weight.max(0.0)))
            .or_insert((edge.kind, edge.weight.max(0.0)));
    }
    let forces: Vec<ForceEdge> = unique
        .into_iter()
        .map(|((from, to, _), (kind, weight))| ForceEdge {
            from,
            to,
            kind,
            weight,
        })
        .collect();

    let iterations = if n <= 16 {
        300
    } else if n <= 100 {
        260
    } else {
        200
    };
    let mut displacement = vec![Point::default(); n];
    let repulsion = FORCE_REPULSION_RADIUS * FORCE_REPULSION_RADIUS;
    for iteration in 0..iterations {
        displacement.fill(Point::default());

        // Short-range repulsion between every pair. It separates branches
        // without inflating the whole network the way a strong Coulomb force
        // combined with weak springs would.
        for i in 0..n {
            for j in (i + 1)..n {
                let mut delta = positions[i] - positions[j];
                let mut distance = delta.length();
                if distance < 0.01 {
                    let angle = std::f64::consts::TAU * hash_unit(input.seed ^ 0x9e37, &[i as u8, j as u8]);
                    delta = Point::new(angle.cos() * 0.05, angle.sin() * 0.05);
                    distance = 0.05;
                }
                let unit = delta * (1.0 / distance);
                let force = (repulsion / distance).min(FORCE_REPULSION_RADIUS * 12.0);
                displacement[i] = displacement[i] + unit * force;
                displacement[j] = displacement[j] - unit * force;
            }
        }

        // Structural and social springs. Parent links aim for a downward rest
        // vector, which keeps generations ordered and centers a child between
        // two parents while still allowing organic shapes for non-family ties.
        for edge in &forces {
            match edge.kind {
                EdgeKind::Parent => {
                    let rest = Point::new(0.0, FORCE_PARENT_DROP);
                    let error = (positions[edge.to] - positions[edge.from]) - rest;
                    let force = error * (FORCE_PARENT_STIFFNESS * edge.weight.clamp(0.2, 3.0));
                    displacement[edge.from] = displacement[edge.from] + force;
                    displacement[edge.to] = displacement[edge.to] - force;
                }
                EdgeKind::Partner => {
                    let delta = positions[edge.to] - positions[edge.from];
                    let distance = delta.length().max(0.01);
                    let unit = delta * (1.0 / distance);
                    let force = (distance - FORCE_PARTNER_REST)
                        * FORCE_PARTNER_STIFFNESS
                        * edge.weight.clamp(0.2, 3.0);
                    displacement[edge.from] = displacement[edge.from] + unit * force;
                    displacement[edge.to] = displacement[edge.to] - unit * force;
                }
                EdgeKind::Relation(category) => {
                    let rest = match category {
                        crate::model::RelationCategory::Family => 185.0,
                        crate::model::RelationCategory::Social => 230.0,
                        crate::model::RelationCategory::Work => 250.0,
                        crate::model::RelationCategory::Other => 215.0,
                    };
                    let stiffness = FORCE_RELATION_STIFFNESS * (edge.weight / 0.6).clamp(0.35, 1.8);
                    let delta = positions[edge.to] - positions[edge.from];
                    let distance = delta.length().max(0.01);
                    let unit = delta * (1.0 / distance);
                    let force = (distance - rest) * stiffness;
                    displacement[edge.from] = displacement[edge.from] + unit * force;
                    displacement[edge.to] = displacement[edge.to] - unit * force;
                }
            }
        }

        // Gentle gravity keeps disconnected components near the same center.
        for i in 0..n {
            displacement[i] = displacement[i] - positions[i] * FORCE_GRAVITY;
        }

        let progress = iteration as f64 / iterations.max(1) as f64;
        let temperature = FORCE_TEMPERATURE * ((1.0 - progress).powf(1.3) + 0.022);
        for i in 0..n {
            if pinned[i] {
                continue;
            }
            let length = displacement[i].length();
            if length > 1e-9 {
                let step = length.min(temperature);
                positions[i] = positions[i] + displacement[i] * (step / length);
            }
        }
        resolve_force_collisions(&mut positions, &pinned, input.seed, iteration, 1.0);
    }

    // A final relaxation removes any residual label/node collisions without
    // changing the overall arrangement of the converged layout.
    for pass in 0..18 {
        resolve_force_collisions(&mut positions, &pinned, input.seed, 0x4000 + pass, 0.5);
    }

    // Center the compact result around the world origin, unless a user pin
    // fixes the coordinate frame.
    if !pinned.iter().any(|is_pinned| *is_pinned) {
        let (min_x, max_x, min_y, max_y) = positions.iter().fold(
            (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY),
            |(min_x, max_x, min_y, max_y), point| {
                (
                    min_x.min(point.x),
                    max_x.max(point.x),
                    min_y.min(point.y),
                    max_y.max(point.y),
                )
            },
        );
        let center = Point::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5);
        for position in &mut positions {
            *position = *position - center;
        }
    }

    nodes
        .into_iter()
        .zip(positions)
        .map(|(id, point)| {
            let safe = if point.is_finite() {
                point
            } else {
                Point::default()
            };
            (id, safe)
        })
        .collect()
}

struct ForceEdge {
    from: usize,
    to: usize,
    kind: EdgeKind,
    weight: f64,
}

fn resolve_force_collisions(positions: &mut [Point], pinned: &[bool], seed: u64, round: usize, factor: f64) {
    for i in 0..positions.len() {
        for j in (i + 1)..positions.len() {
            if pinned[i] && pinned[j] {
                continue;
            }
            let mut delta = positions[i] - positions[j];
            let mut distance = delta.length();
            if distance >= FORCE_NODE_CLEARANCE {
                continue;
            }
            if distance < 0.01 {
                let angle =
                    std::f64::consts::TAU * hash_unit(seed ^ 0x51a7, &[i as u8, j as u8, round as u8]);
                delta = Point::new(angle.cos() * 0.05, angle.sin() * 0.05);
                distance = 0.05;
            }
            let unit = delta * (1.0 / distance);
            let overlap = (FORCE_NODE_CLEARANCE - distance) * factor;
            match (pinned[i], pinned[j]) {
                (false, false) => {
                    positions[i] = positions[i] + unit * (overlap * 0.5);
                    positions[j] = positions[j] - unit * (overlap * 0.5);
                }
                (false, true) => {
                    positions[i] = positions[i] + unit * overlap;
                }
                (true, false) => {
                    positions[j] = positions[j] - unit * overlap;
                }
                (true, true) => {}
            }
        }
    }
}

/// Tidy family-tree layout for ordinary pedigrees.
///
/// Partners form one horizontal family unit. Parent facts connect child units
/// to the single unit of their parents; when every child unit has at most one
/// parent unit the unit graph is a forest, so each parent unit is centered
/// above its children and grandchildren with no overlap. Non-family relation
/// edges never influence generations, grouping, or horizontal ordering.
///
/// More complex structures (for example a couple where both partners already
/// have parent units of their own) fall back to the layered family layout.
fn layout_family(input: &LayoutInput) -> BTreeMap<PersonId, Point> {
    layout_family_units(input).unwrap_or_else(|| layout_family_layered(input))
}

fn layout_family_units(input: &LayoutInput) -> Option<BTreeMap<PersonId, Point>> {
    let mut nodes = input.nodes.clone();
    nodes.sort();
    nodes.dedup();
    if nodes.is_empty() {
        return Some(BTreeMap::new());
    }
    let index_by_id: BTreeMap<PersonId, usize> = nodes.iter().enumerate().map(|(i, id)| (*id, i)).collect();

    let mut parent_edges: Vec<(usize, usize)> = Vec::new();
    let mut partner_edges: Vec<(usize, usize)> = Vec::new();
    for edge in &input.edges {
        let (Some(from), Some(to)) = (index_by_id.get(&edge.from), index_by_id.get(&edge.to)) else {
            continue;
        };
        if from == to {
            continue;
        }
        match edge.kind {
            EdgeKind::Parent => parent_edges.push((*from, *to)),
            EdgeKind::Partner => partner_edges.push((*from, *to)),
            EdgeKind::Relation(_) => {}
        }
    }

    let mut family_dsu = Dsu::new(nodes.len());
    for &(a, b) in parent_edges.iter().chain(partner_edges.iter()) {
        family_dsu.union(a, b);
    }
    let mut grouped: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..nodes.len() {
        grouped.entry(family_dsu.find(i)).or_default().push(i);
    }

    struct Unit {
        level: usize,
        members: Vec<usize>,
        half_extent: f64,
        x: f64,
    }
    let mut blocks = Vec::new();

    for mut comp in grouped.into_values() {
        comp.sort_unstable();
        let comp_set: BTreeSet<usize> = comp.iter().copied().collect();
        let mut levels = assign_levels(nodes.len(), &comp, &comp_set, &parent_edges, &partner_edges);
        let min_level = comp.iter().map(|index| levels[*index]).min()?;
        for index in &comp {
            levels[*index] -= min_level;
        }
        let layer_count = comp
            .iter()
            .map(|index| usize::try_from(levels[*index]).ok())
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .max()?
            + 1;

        let mut unit_dsu = Dsu::new(nodes.len());
        for &(a, b) in &partner_edges {
            if comp_set.contains(&a) && comp_set.contains(&b) {
                unit_dsu.union(a, b);
            }
        }
        let mut units: Vec<Unit> = Vec::new();
        let mut unit_by_key: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for &node in &comp {
            let level = usize::try_from(levels[node]).ok()?;
            let key = (level, unit_dsu.find(node));
            let unit_index = *unit_by_key.entry(key).or_insert_with(|| {
                let index = units.len();
                units.push(Unit {
                    level,
                    members: Vec::new(),
                    half_extent: 0.0,
                    x: 0.0,
                });
                index
            });
            units[unit_index].members.push(node);
        }

        let unit_count = units.len();
        let mut node_unit = vec![usize::MAX; nodes.len()];
        for (unit_index, unit) in units.iter_mut().enumerate() {
            unit.members.sort_unstable();
            for &node in &unit.members {
                node_unit[node] = unit_index;
            }
            unit.half_extent = unit.members.len().saturating_sub(1) as f64 * FAMILY_PARTNER_GAP * 0.5;
        }

        let mut parents_of: Vec<Vec<usize>> = vec![Vec::new(); unit_count];
        let mut children_of: Vec<Vec<usize>> = vec![Vec::new(); unit_count];
        for &(parent, child) in &parent_edges {
            if !comp_set.contains(&parent) || !comp_set.contains(&child) {
                continue;
            }
            let parent_unit = node_unit[parent];
            let child_unit = node_unit[child];
            if parent_unit == usize::MAX || child_unit == usize::MAX || parent_unit == child_unit {
                continue;
            }
            if !parents_of[child_unit].contains(&parent_unit) {
                parents_of[child_unit].push(parent_unit);
            }
            if !children_of[parent_unit].contains(&child_unit) {
                children_of[parent_unit].push(child_unit);
            }
        }
        for list in &mut parents_of {
            list.sort_unstable();
        }
        for list in &mut children_of {
            list.sort_by_key(|&unit| units[unit].members[0]);
        }

        // A couple with two separate parent units is a DAG rather than a
        // forest; leave it to the general layered fallback.
        let forest = units.iter().enumerate().all(|(unit_index, unit)| {
            parents_of[unit_index].len() <= 1
                && parents_of[unit_index]
                    .first()
                    .is_none_or(|&parent| units[parent].level < unit.level)
        });
        if !forest {
            return None;
        }

        let roots: Vec<usize> = (0..unit_count)
            .filter(|&unit| parents_of[unit].is_empty())
            .collect();
        let mut preorder: Vec<usize> = Vec::with_capacity(unit_count);
        let mut stack: Vec<usize> = roots.iter().rev().copied().collect();
        while let Some(unit) = stack.pop() {
            preorder.push(unit);
            for &child in children_of[unit].iter().rev() {
                stack.push(child);
            }
        }
        if preorder.len() != unit_count {
            return None;
        }

        let child_span = |children: &[usize], widths: &[f64]| -> f64 {
            let total: f64 = children.iter().map(|&child| widths[child]).sum();
            total + FAMILY_UNIT_GAP * children.len().saturating_sub(1) as f64
        };
        let mut subtree_width = vec![0.0; unit_count];
        for &unit in preorder.iter().rev() {
            let self_span = units[unit].half_extent * 2.0;
            let children_width = child_span(&children_of[unit], &subtree_width);
            subtree_width[unit] = self_span.max(children_width);
        }
        let roots_width = family_layout_roots_width(&roots, &subtree_width);
        let mut root_cursor = -roots_width * 0.5;
        for &root in &roots {
            units[root].x = root_cursor + subtree_width[root] * 0.5;
            root_cursor += subtree_width[root] + FAMILY_UNIT_GAP;
        }
        for &unit in &preorder {
            let children = &children_of[unit];
            if children.is_empty() {
                continue;
            }
            let width = child_span(children, &subtree_width);
            let mut cursor = units[unit].x - width * 0.5;
            for &child in children {
                units[child].x = cursor + subtree_width[child] * 0.5;
                cursor += subtree_width[child] + FAMILY_UNIT_GAP;
            }
        }

        let mut local: Vec<(usize, Point)> = Vec::with_capacity(comp.len());
        for unit in &units {
            let y = (unit.level as f64 - (layer_count as f64 - 1.0) * 0.5) * FAMILY_V_GAP;
            let count = unit.members.len() as f64;
            for (pos, &node) in unit.members.iter().enumerate() {
                let offset = (pos as f64 - (count - 1.0) * 0.5) * FAMILY_PARTNER_GAP;
                local.push((node, Point::new(unit.x + offset, y)));
            }
        }
        local.sort_by_key(|(node, _)| *node);
        let min_x = local
            .iter()
            .map(|(_, point)| point.x)
            .fold(f64::INFINITY, f64::min);
        let max_x = local
            .iter()
            .map(|(_, point)| point.x)
            .fold(f64::NEG_INFINITY, f64::max);
        let mid_x = (min_x + max_x) * 0.5;
        for (_, point) in &mut local {
            point.x -= mid_x;
        }
        blocks.push(FamilyBlock {
            width: (max_x - min_x) + FAMILY_H_GAP,
            height: layer_count as f64 * FAMILY_V_GAP,
            local,
            first_node: nodes[comp[0]],
        });
    }

    Some(pack_family_blocks(blocks, input, &nodes))
}

fn family_layout_roots_width(roots: &[usize], widths: &[f64]) -> f64 {
    roots.iter().map(|&root| widths[root]).sum::<f64>()
        + FAMILY_UNIT_GAP * roots.len().saturating_sub(1) as f64
}

fn pack_family_blocks(
    mut blocks: Vec<FamilyBlock>,
    input: &LayoutInput,
    nodes: &[PersonId],
) -> BTreeMap<PersonId, Point> {
    blocks.sort_by(|left, right| {
        right
            .height
            .partial_cmp(&left.height)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                right
                    .width
                    .partial_cmp(&left.width)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| left.first_node.cmp(&right.first_node))
    });
    let total_area: f64 = blocks.iter().map(|block| block.width * block.height).sum();
    let widest = blocks.iter().map(|block| block.width).fold(0.0_f64, f64::max);
    let target_width = (total_area.sqrt() * 1.65).max(widest).max(FAMILY_H_GAP * 3.0);

    struct Placed {
        row: usize,
        x: f64,
        y: f64,
        half_width: f64,
        height: f64,
        local: Vec<(usize, Point)>,
    }
    let mut rows: Vec<f64> = Vec::new();
    let mut placed: Vec<Placed> = Vec::new();
    let mut cursor_x = 0.0;
    let mut cursor_y = 0.0;
    let mut row_height: f64 = 0.0;
    for block in blocks {
        if cursor_x > 0.0 && cursor_x + block.width > target_width + 1e-6 {
            rows.push(cursor_x - COMPONENT_GAP_X);
            cursor_x = 0.0;
            cursor_y += row_height + COMPONENT_GAP_Y;
            row_height = 0.0;
        }
        let row = rows.len();
        placed.push(Placed {
            row,
            x: cursor_x,
            y: cursor_y,
            half_width: block.width * 0.5,
            height: block.height,
            local: block.local,
        });
        cursor_x += block.width + COMPONENT_GAP_X;
        row_height = row_height.max(block.height);
    }
    rows.push(cursor_x - COMPONENT_GAP_X);

    let total_height = cursor_y + row_height;
    let row_centers: Vec<f64> = rows.iter().map(|width| width * 0.5).collect();
    let mut result: BTreeMap<PersonId, Point> = BTreeMap::new();
    for placed in placed {
        let row_offset = -row_centers[placed.row];
        for (node_idx, point) in placed.local {
            result.insert(
                nodes[node_idx],
                Point::new(
                    point.x + placed.x + row_offset + placed.half_width,
                    point.y + placed.y + placed.height * 0.5 - total_height * 0.5,
                ),
            );
        }
    }

    for (person, point) in &input.pinned {
        if point.is_finite() && nodes.binary_search(person).is_ok() {
            result.insert(*person, *point);
        }
    }
    result
}

fn layout_family_layered(input: &LayoutInput) -> BTreeMap<PersonId, Point> {
    let mut nodes = input.nodes.clone();
    nodes.sort();
    nodes.dedup();
    if nodes.is_empty() {
        return BTreeMap::new();
    }
    let index_by_id: BTreeMap<PersonId, usize> = nodes.iter().enumerate().map(|(i, id)| (*id, i)).collect();

    let mut all_edges: Vec<(usize, usize, EdgeKind)> = Vec::new();
    let mut parent_edges: Vec<(usize, usize)> = Vec::new();
    let mut partner_edges: Vec<(usize, usize)> = Vec::new();
    for edge in &input.edges {
        let (Some(from), Some(to)) = (index_by_id.get(&edge.from), index_by_id.get(&edge.to)) else {
            continue;
        };
        if from == to {
            continue;
        }
        all_edges.push((*from, *to, edge.kind));
        match edge.kind {
            EdgeKind::Parent => parent_edges.push((*from, *to)),
            EdgeKind::Partner => partner_edges.push((*from, *to)),
            EdgeKind::Relation(_) => {}
        }
    }

    // Weak components keep unrelated families together and laid out separately.
    let mut dsu = Dsu::new(nodes.len());
    for &(from, to, _) in &all_edges {
        dsu.union(from, to);
    }
    let mut grouped: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..nodes.len() {
        grouped.entry(dsu.find(i)).or_default().push(i);
    }

    struct Block {
        width: f64,
        height: f64,
        local: Vec<(usize, Point)>,
        first_node: PersonId,
    }
    let mut blocks = Vec::new();
    for mut comp in grouped.into_values() {
        comp.sort_unstable();
        let comp_set: BTreeSet<usize> = comp.iter().copied().collect();
        let mut levels = assign_levels(nodes.len(), &comp, &comp_set, &parent_edges, &partner_edges);
        let min_level = comp.iter().map(|index| levels[*index]).min().unwrap_or(0);
        for index in &comp {
            levels[*index] -= min_level;
        }
        let layer_count = levels.iter().copied().max().unwrap_or(0) as f64 + 1.0;
        let height = layer_count * FAMILY_V_GAP;

        let layer_keys: BTreeSet<i32> = comp.iter().map(|index| levels[*index]).collect();
        let mut layers: Vec<Vec<usize>> = layer_keys
            .iter()
            .map(|level| {
                comp.iter()
                    .copied()
                    .filter(|index| levels[*index] == *level)
                    .collect()
            })
            .collect();
        let max_layer = layers.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let width = max_layer as f64 * FAMILY_H_GAP;

        // Barycenter sweeps are deterministic because every layer starts sorted
        // by node index and every comparison has an explicit tie-break.
        let mut in_layer: BTreeMap<usize, usize> = BTreeMap::new();
        for (layer_idx, layer) in layers.iter().enumerate() {
            for node in layer.iter() {
                in_layer.insert(*node, layer_idx);
            }
        }
        let adjacency = {
            let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
            for &(from, to, _) in &all_edges {
                adjacency[from].push(to);
                adjacency[to].push(from);
            }
            adjacency
        };
        for sweep in 0..6 {
            let downward = sweep % 2 == 0;
            if downward {
                for layer_idx in 1..layers.len() {
                    let anchors: BTreeMap<usize, f64> = layers[layer_idx - 1]
                        .iter()
                        .enumerate()
                        .map(|(pos, node)| (*node, pos as f64))
                        .collect();
                    reorder_by_barycenter(
                        &mut layers[layer_idx],
                        &adjacency,
                        &in_layer,
                        layer_idx - 1,
                        &anchors,
                    );
                }
            } else {
                for layer_idx in (0..layers.len().saturating_sub(1)).rev() {
                    let anchors: BTreeMap<usize, f64> = layers[layer_idx + 1]
                        .iter()
                        .enumerate()
                        .map(|(pos, node)| (*node, pos as f64))
                        .collect();
                    reorder_by_barycenter(
                        &mut layers[layer_idx],
                        &adjacency,
                        &in_layer,
                        layer_idx + 1,
                        &anchors,
                    );
                }
            }
        }

        let mut local = Vec::new();
        for (layer_idx, layer) in layers.iter().enumerate() {
            let level = *layer_keys
                .iter()
                .nth(layer_idx)
                .expect("layers were built from the same set of level keys");
            let count = layer.len() as f64;
            for (pos, node) in layer.iter().enumerate() {
                let x = (pos as f64 - (count - 1.0) * 0.5) * FAMILY_H_GAP;
                // Center the generation span on zero so a one-layer graph (or
                // a singleton) is naturally placed at the world origin.
                let y = (level as f64 - (layer_count - 1.0) * 0.5) * FAMILY_V_GAP;
                local.push((*node, Point::new(x, y)));
            }
        }
        local.sort_by_key(|(node, _)| *node);
        let first_node = nodes[*comp.first().expect("component is not empty")];
        blocks.push(Block {
            width,
            height,
            local,
            first_node,
        });
    }

    // Pack component blocks into rows using a deterministic shelf algorithm.
    blocks.sort_by(|left, right| {
        right
            .height
            .partial_cmp(&left.height)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                right
                    .width
                    .partial_cmp(&left.width)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| left.first_node.cmp(&right.first_node))
    });
    let total_area: f64 = blocks.iter().map(|block| block.width * block.height).sum();
    let widest = blocks.iter().map(|block| block.width).fold(0.0_f64, f64::max);
    let target_width = (total_area.sqrt() * 1.65).max(widest).max(FAMILY_H_GAP * 3.0);

    struct Placed {
        row: usize,
        x: f64,
        y: f64,
        center_shift_x: f64,
        center_shift_y: f64,
        local: Vec<(usize, Point)>,
    }
    let mut rows: Vec<(f64, f64)> = Vec::new(); // (width, height)
    let mut placed: Vec<Placed> = Vec::new();
    let mut cursor_x = 0.0;
    let mut cursor_y = 0.0;
    let mut row_height: f64 = 0.0;
    for block in blocks {
        if cursor_x > 0.0 && cursor_x + block.width > target_width + 1e-6 {
            rows.push((cursor_x - COMPONENT_GAP_X, row_height));
            cursor_x = 0.0;
            cursor_y += row_height + COMPONENT_GAP_Y;
            row_height = 0.0;
        }
        let row = rows.len();
        placed.push(Placed {
            row,
            x: cursor_x,
            y: cursor_y,
            center_shift_x: block.width * 0.5,
            center_shift_y: block.height * 0.5,
            local: block.local,
        });
        cursor_x += block.width + COMPONENT_GAP_X;
        row_height = row_height.max(block.height);
    }
    rows.push((cursor_x - COMPONENT_GAP_X, row_height));

    let total_height = cursor_y + row_height;
    let mut result: BTreeMap<PersonId, Point> = BTreeMap::new();
    let row_centers: Vec<f64> = rows.iter().map(|(width, _)| width * 0.5).collect();
    for placed in placed {
        let row_offset = -row_centers[placed.row];
        for (node_idx, point) in placed.local {
            let world = Point::new(
                point.x + placed.x + row_offset + placed.center_shift_x,
                point.y + placed.y + placed.center_shift_y - total_height * 0.5,
            );
            result.insert(nodes[node_idx], world);
        }
    }

    // Pins always win in the coordinate space the user dropped them in.
    for (person, point) in &input.pinned {
        if index_by_id.contains_key(person) && point.is_finite() {
            result.insert(*person, *point);
        }
    }
    result
}

fn assign_levels(
    node_count: usize,
    comp: &[usize],
    comp_set: &BTreeSet<usize>,
    parent_edges: &[(usize, usize)],
    partner_edges: &[(usize, usize)],
) -> Vec<i32> {
    let mut levels = vec![0i32; node_count];
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    let mut indegree = vec![0usize; node_count];
    for &(parent, child) in parent_edges {
        if comp_set.contains(&parent) && comp_set.contains(&child) {
            outgoing[parent].push(child);
            indegree[child] += 1;
        }
    }
    let mut queue: VecDeque<usize> = comp
        .iter()
        .copied()
        .filter(|index| indegree[*index] == 0)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut topo = Vec::with_capacity(comp.len());
    while let Some(node) = queue.pop_front() {
        topo.push(node);
        for &child in &outgoing[node] {
            levels[child] = levels[child].max(levels[node] + 1);
            indegree[child] = indegree[child].saturating_sub(1);
            if indegree[child] == 0 {
                queue.push_back(child);
            }
        }
    }
    // A parent cycle is rejected by the domain layer before layout. If a
    // caller constructs an invalid projection directly, cycle members keep
    // finite baseline levels and the remaining nodes still receive a layout.

    // Partner components are pulled to their highest member, then parent
    // constraints are restored. A handful of passes is enough for normal
    // families; unusual cross-generational graphs remain deterministic and
    // bounded even if not every partner can be made colinear.
    let mut partner_dsu = Dsu::new(node_count);
    for &(a, b) in partner_edges {
        if comp_set.contains(&a) && comp_set.contains(&b) {
            partner_dsu.union(a, b);
        }
    }
    let mut partner_groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &node in comp {
        partner_groups
            .entry(partner_dsu.find(node))
            .or_default()
            .push(node);
    }
    for _ in 0..6 {
        let mut changed = false;
        for group in partner_groups.values() {
            if group.len() <= 1 {
                continue;
            }
            let target = group.iter().map(|node| levels[*node]).max().unwrap_or(0);
            for node in group {
                if levels[*node] < target {
                    levels[*node] = target;
                    changed = true;
                }
            }
        }
        for &node in &topo {
            for &child in &outgoing[node] {
                if levels[child] < levels[node] + 1 {
                    levels[child] = levels[node] + 1;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let min = comp.iter().map(|index| levels[*index]).min().unwrap_or(0);
    for &node in comp {
        levels[node] -= min;
    }
    levels
}

fn reorder_by_barycenter(
    layer: &mut [usize],
    adjacency: &[Vec<usize>],
    in_layer: &BTreeMap<usize, usize>,
    anchor_layer: usize,
    anchors: &BTreeMap<usize, f64>,
) {
    let old_positions: BTreeMap<usize, f64> = layer
        .iter()
        .enumerate()
        .map(|(position, node)| (*node, position as f64))
        .collect();
    let mut keyed: Vec<(f64, f64, usize)> = layer
        .iter()
        .map(|node| {
            let mut sum = 0.0;
            let mut count = 0usize;
            for neighbor in &adjacency[*node] {
                if in_layer.get(neighbor) == Some(&anchor_layer)
                    && let Some(anchor) = anchors.get(neighbor)
                {
                    sum += *anchor;
                    count += 1;
                }
            }
            let fallback = old_positions.get(node).copied().unwrap_or(0.0);
            let barycenter = if count == 0 { fallback } else { sum / count as f64 };
            (barycenter, fallback, *node)
        })
        .collect();
    keyed.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
            .then_with(|| a.2.cmp(&b.2))
    });
    for (slot, (_, _, node)) in layer.iter_mut().zip(keyed) {
        *slot = node;
    }
}

fn hash_unit(seed: u64, bytes: &[u8]) -> f64 {
    let mut hash = 0xcbf29ce484222325u64 ^ seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash ^= hash >> 33;
    hash = hash.wrapping_mul(0xff51afd7ed558ccd);
    hash ^= hash >> 33;
    (hash >> 11) as f64 / (1u64 << 53) as f64
}

struct Dsu {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl Dsu {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
            rank: vec![0; len],
        }
    }

    fn find(&mut self, mut node: usize) -> usize {
        while self.parent[node] != node {
            self.parent[node] = self.parent[self.parent[node]];
            node = self.parent[node];
        }
        node
    }

    fn union(&mut self, a: usize, b: usize) {
        let mut root_a = self.find(a);
        let mut root_b = self.find(b);
        if root_a == root_b {
            return;
        }
        if self.rank[root_a] < self.rank[root_b] {
            std::mem::swap(&mut root_a, &mut root_b);
        }
        self.parent[root_b] = root_a;
        if self.rank[root_a] == self.rank[root_b] {
            self.rank[root_a] += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ids::PersonId, model::LayoutKind};

    fn ids(names: &[&str]) -> Vec<PersonId> {
        names
            .iter()
            .enumerate()
            .map(|(i, _)| PersonId::from(uuid::Uuid::from_u128(i as u128 + 100)))
            .collect()
    }

    fn parent(edges: &mut Vec<LayoutEdge>, from: PersonId, to: PersonId) {
        edges.push(LayoutEdge {
            from,
            to,
            kind: EdgeKind::Parent,
            weight: 1.0,
        });
    }

    fn partner(edges: &mut Vec<LayoutEdge>, a: PersonId, b: PersonId) {
        let (from, to) = if a <= b { (a, b) } else { (b, a) };
        edges.push(LayoutEdge {
            from,
            to,
            kind: EdgeKind::Partner,
            weight: 1.35,
        });
    }

    #[test]
    fn empty_and_single_node_graphs_are_safe() {
        let empty = LayoutInput::default();
        assert!(layout(LayoutKind::Family, &empty).is_empty());
        assert!(layout(LayoutKind::Force, &empty).is_empty());

        let node = PersonId::new();
        let input = LayoutInput {
            nodes: vec![node],
            ..LayoutInput::default()
        };
        let family = layout(LayoutKind::Family, &input);
        let force = layout(LayoutKind::Force, &input);
        assert_eq!(family.len(), 1);
        assert_eq!(force.len(), 1);
        assert_eq!(family[&node], Point::new(0.0, 0.0));
        assert!(force[&node].is_finite());
    }

    #[test]
    fn force_layout_is_deterministic_and_finite() {
        let people = ids(&["甲", "乙", "丙", "丁", "戊"]);
        let mut edges = Vec::new();
        parent(&mut edges, people[0], people[2]);
        partner(&mut edges, people[0], people[1]);
        parent(&mut edges, people[1], people[2]);
        edges.push(LayoutEdge {
            from: people[2],
            to: people[3],
            kind: EdgeKind::Relation(crate::model::RelationCategory::Social),
            weight: 0.6,
        });
        let input = LayoutInput {
            nodes: people.clone(),
            edges,
            pinned: BTreeMap::new(),
            previous: BTreeMap::new(),
            seed: 42,
        };
        let first = layout(LayoutKind::Force, &input);
        let second = layout(LayoutKind::Force, &input);
        assert_eq!(first, second);
        assert_eq!(first.len(), people.len());
        assert!(first.values().all(|point| point.is_finite()));
        let all_distinct = first
            .values()
            .enumerate()
            .all(|(i, a)| first.values().skip(i + 1).all(|b| a.distance(*b) > 20.0));
        assert!(all_distinct, "force layout must separate nodes: {first:?}");

        let mut changed_seed = input.clone();
        changed_seed.seed = 43;
        let different = layout(LayoutKind::Force, &changed_seed);
        assert_ne!(first, different);
    }

    #[test]
    fn force_layout_keeps_pins_and_uses_previous_positions() {
        let people = ids(&["甲", "乙", "丙"]);
        let pin_point = Point::new(333.0, -77.0);
        let previous = BTreeMap::from([
            (people[1], Point::new(-180.0, 90.0)),
            (people[2], Point::new(220.0, 40.0)),
        ]);
        let input = LayoutInput {
            nodes: people.clone(),
            edges: vec![LayoutEdge {
                from: people[0],
                to: people[1],
                kind: EdgeKind::Parent,
                weight: 1.0,
            }],
            pinned: BTreeMap::from([(people[0], pin_point)]),
            previous,
            seed: DEFAULT_LAYOUT_SEED,
        };
        let positions = layout(LayoutKind::Force, &input);
        assert_eq!(positions[&people[0]], pin_point);
        assert!(positions[&people[1]].is_finite());
    }

    #[test]
    fn family_layout_places_parents_above_children_and_aligns_partners() {
        // 祖辈 -> 父母 -> 子女, with one partner from outside the lineage.
        let p = ids(&["祖", "父", "母", "子", "女", "舅"]);
        let mut edges = Vec::new();
        parent(&mut edges, p[0], p[1]);
        partner(&mut edges, p[1], p[2]);
        parent(&mut edges, p[1], p[3]);
        partner(&mut edges, p[1], p[2]);
        parent(&mut edges, p[2], p[3]);
        parent(&mut edges, p[1], p[4]);
        parent(&mut edges, p[2], p[4]);
        partner(&mut edges, p[0], p[5]);
        let input = LayoutInput {
            nodes: p.clone(),
            edges,
            pinned: BTreeMap::new(),
            previous: BTreeMap::new(),
            seed: DEFAULT_LAYOUT_SEED,
        };
        let positions = layout(LayoutKind::Family, &input);
        assert_eq!(positions.len(), p.len());
        assert!(
            positions[&p[0]].y < positions[&p[1]].y,
            "parent must be above child"
        );
        assert!(positions[&p[1]].y < positions[&p[3]].y);
        assert!(positions[&p[2]].y < positions[&p[3]].y);
        assert!(
            (positions[&p[1]].y - positions[&p[2]].y).abs() < 1e-6,
            "partners align"
        );
        assert!(positions.values().all(|point| point.is_finite()));
        assert_eq!(positions, layout(LayoutKind::Family, &input));
    }

    #[test]
    fn family_layout_aligns_an_outside_partner_with_the_higher_generation() {
        // 祖 -> 父, 父 is partnered with 母 (no recorded parents). Partner
        // alignment must lift 母 to 父's generation and push children below.
        let p = ids(&["祖", "父", "母", "子"]);
        let mut edges = Vec::new();
        parent(&mut edges, p[0], p[1]);
        partner(&mut edges, p[1], p[2]);
        parent(&mut edges, p[1], p[3]);
        parent(&mut edges, p[2], p[3]);
        let input = LayoutInput {
            nodes: p.clone(),
            edges,
            pinned: BTreeMap::new(),
            previous: BTreeMap::new(),
            seed: 0,
        };
        let positions = layout(LayoutKind::Family, &input);
        assert!((positions[&p[1]].y - positions[&p[2]].y).abs() < 1e-6);
        assert!(positions[&p[0]].y < positions[&p[1]].y);
        assert!(positions[&p[1]].y < positions[&p[3]].y);
        assert!(positions[&p[2]].y < positions[&p[3]].y);
    }

    #[test]
    fn family_layout_separates_components_and_honors_pins() {
        let p = ids(&["甲父", "甲子", "乙", "乙偶", "孤立"]);
        let mut edges = Vec::new();
        parent(&mut edges, p[0], p[1]);
        partner(&mut edges, p[2], p[3]);
        let pin = Point::new(505.0, -303.0);
        let input = LayoutInput {
            nodes: p.clone(),
            edges,
            pinned: BTreeMap::from([(p[4], pin)]),
            previous: BTreeMap::new(),
            seed: 1,
        };
        let positions = layout(LayoutKind::Family, &input);
        assert_eq!(positions[&p[4]], pin);
        // Nodes outside the pinned singleton still get distinct positions.
        let rest: Vec<Point> = p[..4].iter().map(|id| positions[id]).collect();
        for (i, a) in rest.iter().enumerate() {
            for b in rest.iter().skip(i + 1) {
                assert!(a.distance(*b) > 40.0, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn family_layout_centers_children_and_partners_as_tidy_tree() {
        let p = ids(&["祖父", "祖母", "父", "母", "姑", "姑父", "孙一", "孙二", "表妹"]);
        let mut edges = Vec::new();
        partner(&mut edges, p[0], p[1]);
        partner(&mut edges, p[2], p[3]);
        partner(&mut edges, p[4], p[5]);
        for (parent_idx, child_idx) in [
            (0, 2),
            (1, 2),
            (0, 4),
            (1, 4),
            (2, 6),
            (3, 6),
            (2, 7),
            (3, 7),
            (4, 8),
            (5, 8),
        ] {
            parent(&mut edges, p[parent_idx], p[child_idx]);
        }
        let input = LayoutInput {
            nodes: p.clone(),
            edges,
            pinned: BTreeMap::new(),
            previous: BTreeMap::new(),
            seed: 7,
        };
        let positions = layout(LayoutKind::Family, &input);
        let at = |index: usize| positions[&p[index]];
        let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let top_y = -FAMILY_V_GAP;
        let middle_y = 0.0;
        let bottom_y = FAMILY_V_GAP;
        for &i in &[0usize, 1] {
            assert!(close(at(i).y, top_y));
        }
        for &i in &[2usize, 3, 4, 5] {
            assert!(close(at(i).y, middle_y));
        }
        for &i in &[6usize, 7, 8] {
            assert!(close(at(i).y, bottom_y));
        }

        // Partners share a family unit at a fixed horizontal distance.
        let top_center = (at(0).x + at(1).x) * 0.5;
        let left_center = (at(2).x + at(3).x) * 0.5;
        let right_center = (at(4).x + at(5).x) * 0.5;
        assert!(close(top_center, 0.0));
        assert!(close((at(0).x - at(1).x).abs(), FAMILY_PARTNER_GAP));
        assert!(close((at(2).x - at(3).x).abs(), FAMILY_PARTNER_GAP));
        assert!(close((at(4).x - at(5).x).abs(), FAMILY_PARTNER_GAP));
        assert!(at(2).x < at(3).x);
        assert!(at(3).x < at(4).x);
        assert!(close(left_center + right_center, 0.0));
        assert!(close(
            left_center.abs(),
            FAMILY_PARTNER_GAP * 0.5 + FAMILY_UNIT_GAP * 0.5
        ));
        assert!(close(top_center, (left_center + right_center) * 0.5));

        // Two children sit side by side and centered beneath their own
        // parents; the only child of the other couple sits centered beneath
        // that couple rather than drifting due to uneven cousin counts.
        let left_children_center = (at(6).x + at(7).x) * 0.5;
        assert!(close(left_children_center, left_center));
        assert!(close((at(6).x - at(7).x).abs(), FAMILY_UNIT_GAP));
        assert!(at(6).x < at(7).x);
        assert!(close(at(8).x, right_center));
        assert!(at(6).x > at(2).x && at(7).x < at(3).x);

        let distinct: BTreeSet<(u64, u64)> = positions
            .values()
            .map(|point| (point.x.to_bits(), point.y.to_bits()))
            .collect();
        assert_eq!(distinct.len(), p.len());
    }

    #[test]
    fn family_layout_ignores_non_family_edges_for_ordering() {
        let p = ids(&["父", "母", "儿子", "女儿", "朋友"]);
        let mut edges = Vec::new();
        partner(&mut edges, p[0], p[1]);
        parent(&mut edges, p[0], p[2]);
        parent(&mut edges, p[1], p[2]);
        parent(&mut edges, p[0], p[3]);
        parent(&mut edges, p[1], p[3]);
        let base_input = LayoutInput {
            nodes: p.clone(),
            edges: edges.clone(),
            pinned: BTreeMap::new(),
            previous: BTreeMap::new(),
            seed: 0,
        };
        let base = layout(LayoutKind::Family, &base_input);
        for (from, to) in [(p[2], p[4]), (p[3], p[4]), (p[0], p[4])] {
            let mut with_relation = edges.clone();
            with_relation.push(LayoutEdge {
                from,
                to,
                kind: EdgeKind::Relation(crate::model::RelationCategory::Social),
                weight: 0.6,
            });
            let input = LayoutInput {
                nodes: p.clone(),
                edges: with_relation,
                pinned: BTreeMap::new(),
                previous: BTreeMap::new(),
                seed: 0,
            };
            assert_eq!(
                layout(LayoutKind::Family, &input),
                base,
                "a non-family relation must not move family-tree nodes"
            );
        }
        // The friend remains a separate component with a finite, distinct position.
        assert!(base[&p[4]].is_finite());
        assert_ne!(base[&p[4]], base[&p[2]]);
    }

    #[test]
    fn family_layout_handles_couples_with_two_parent_families_via_fallback() {
        let p = ids(&["父", "母", "父父", "父母", "母父", "母母", "孩子"]);
        let mut edges = Vec::new();
        partner(&mut edges, p[0], p[1]);
        partner(&mut edges, p[2], p[3]);
        partner(&mut edges, p[4], p[5]);
        parent(&mut edges, p[2], p[0]);
        parent(&mut edges, p[3], p[0]);
        parent(&mut edges, p[4], p[1]);
        parent(&mut edges, p[5], p[1]);
        parent(&mut edges, p[0], p[6]);
        parent(&mut edges, p[1], p[6]);
        let input = LayoutInput {
            nodes: p.clone(),
            edges,
            pinned: BTreeMap::new(),
            previous: BTreeMap::new(),
            seed: 11,
        };
        let positions = layout(LayoutKind::Family, &input);
        assert_eq!(positions.len(), p.len());
        assert!(positions.values().all(|point| point.is_finite()));
        let at = |index: usize| positions[&p[index]];
        assert!((at(0).y - at(1).y).abs() < 1e-6);
        assert!(at(2).y < at(0).y);
        assert!(at(4).y < at(1).y);
        assert!(at(0).y < at(6).y);
        for (i, a) in p.iter().enumerate() {
            for b in p.iter().skip(i + 1) {
                assert!(positions[a].distance(positions[b]) > 40.0, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn content_bounds_include_label_room() {
        let p = ids(&["甲"]);
        let positions = BTreeMap::from([(p[0], Point::new(10.0, 20.0))]);
        let bounds = content_bounds(&p, &positions).unwrap();
        assert!(bounds.min.x < -60.0);
        assert!(bounds.max.y > 100.0);
        assert!(content_bounds(&[], &positions).is_none());
    }

    #[test]
    fn force_layout_keeps_family_clusters_ordered_and_separated() {
        // Grandparents → two adult children (each with a partner), grandchildren
        // below, plus a lighter social/work bridge for one outsider.
        let p = ids(&[
            "祖父", "祖母", "父亲", "母亲", "姑姑", "姑父", "孩子", "女儿", "朋友",
        ]);
        let mut edges = Vec::new();
        parent(&mut edges, p[0], p[2]);
        parent(&mut edges, p[1], p[2]);
        parent(&mut edges, p[0], p[4]);
        parent(&mut edges, p[1], p[4]);
        parent(&mut edges, p[2], p[6]);
        parent(&mut edges, p[3], p[6]);
        parent(&mut edges, p[2], p[7]);
        parent(&mut edges, p[3], p[7]);
        partner(&mut edges, p[0], p[1]);
        partner(&mut edges, p[2], p[3]);
        partner(&mut edges, p[4], p[5]);
        edges.push(LayoutEdge {
            from: p[6],
            to: p[8],
            kind: EdgeKind::Relation(crate::model::RelationCategory::Social),
            weight: 0.6,
        });
        edges.push(LayoutEdge {
            from: p[4],
            to: p[8],
            kind: EdgeKind::Relation(crate::model::RelationCategory::Work),
            weight: 0.6,
        });
        let input = LayoutInput {
            nodes: p.clone(),
            edges,
            pinned: BTreeMap::new(),
            previous: BTreeMap::new(),
            seed: DEFAULT_LAYOUT_SEED,
        };
        let positions = layout(LayoutKind::Force, &input);
        let at = |index: usize| positions[&p[index]];
        let min_distance = p
            .iter()
            .enumerate()
            .flat_map(|(i, a)| p.iter().skip(i + 1).map(move |b| (a, b)))
            .map(|(a, b)| positions[a].distance(positions[b]))
            .fold(f64::INFINITY, f64::min);
        let min_x = p.iter().map(|id| positions[id].x).fold(f64::INFINITY, f64::min);
        let max_x = p
            .iter()
            .map(|id| positions[id].x)
            .fold(f64::NEG_INFINITY, f64::max);
        let min_y = p.iter().map(|id| positions[id].y).fold(f64::INFINITY, f64::min);
        let max_y = p
            .iter()
            .map(|id| positions[id].y)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(min_distance >= 110.0, "minimum node distance {min_distance:.1}");
        for (parent_idx, child_idx) in [(0, 2), (1, 2), (0, 4), (1, 4), (2, 6), (3, 6), (2, 7), (3, 7)] {
            assert!(
                at(child_idx).y - at(parent_idx).y > 70.0,
                "child {child_idx} should sit below parent {parent_idx}: {:?} -> {:?}",
                at(parent_idx),
                at(child_idx)
            );
        }
        for (a, b) in [(0, 1), (2, 3), (4, 5)] {
            assert!(
                at(a).distance(at(b)) < 260.0,
                "partners {a}/{b} drifted apart: {:.1}",
                at(a).distance(at(b))
            );
        }
        assert!(max_x - min_x < 1250.0, "layout too wide: {:.1}", max_x - min_x);
        assert!(max_y - min_y < 950.0, "layout too tall: {:.1}", max_y - min_y);
    }
}
