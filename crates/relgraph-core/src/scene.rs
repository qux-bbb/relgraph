use std::collections::BTreeMap;

use crate::{
    graph::{EdgeKind, EdgeRef, GraphProjection, ProjectedEdge},
    ids::{FactId, PersonId},
    layout::NODE_RADIUS,
    viewport::{Point, Viewport},
};

pub const PARALLEL_EDGE_SPACING: f64 = 28.0;
pub const EDGE_HIT_TOLERANCE: f64 = 7.0;
const EDGE_START_GAP: f64 = 4.0;
const EDGE_END_GAP: f64 = 9.0;

#[derive(Debug, Clone, PartialEq)]
pub struct NodeGeometry {
    pub id: PersonId,
    pub center: Point,
    pub radius: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeGeometry {
    pub id: FactId,
    pub kind: EdgeKind,
    pub from: PersonId,
    pub to: PersonId,
    pub directed: bool,
    pub label: Option<String>,
    /// Cubic Bézier control points in world space: start, c1, c2, end.
    pub curve: [Point; 4],
    /// Optional orthogonal polyline used by the family-tree layout. When
    /// present it replaces `curve` for painting, hit-testing, and `point_at`.
    pub route: Option<Vec<Point>>,
    /// Midpoint of the curve, used as the anchor for a hovered/selected label.
    pub label_anchor: Point,
}

impl EdgeGeometry {
    pub fn edge_ref(&self) -> EdgeRef {
        EdgeRef {
            kind: self.kind,
            id: self.id,
        }
    }

    pub fn point_at(&self, t: f64) -> Point {
        let t = t.clamp(0.0, 1.0);
        if let Some(route) = &self.route {
            let Some(&first) = route.first() else {
                return self.label_anchor;
            };
            let total: f64 = route.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
            if total <= 1e-9 || route.len() < 2 {
                return first;
            }
            let mut remaining = t * total;
            for pair in route.windows(2) {
                let length = pair[0].distance(pair[1]);
                if remaining <= length && length > 1e-12 {
                    return pair[0] + (pair[1] - pair[0]) * (remaining / length);
                }
                remaining -= length;
            }
            return route[route.len() - 1];
        }
        let inverse = 1.0 - t;
        let a = inverse * inverse * inverse;
        let b = 3.0 * inverse * inverse * t;
        let c = 3.0 * inverse * t * t;
        let d = t * t * t;
        self.curve[0] * a + self.curve[1] * b + self.curve[2] * c + self.curve[3] * d
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    Node(PersonId),
    Edge(EdgeRef),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphGeometry {
    pub nodes: Vec<NodeGeometry>,
    pub edges: Vec<EdgeGeometry>,
}

impl GraphGeometry {
    pub fn build(projection: &GraphProjection, positions: &BTreeMap<PersonId, Point>) -> Self {
        Self::build_with_routes(projection, positions, false)
    }

    /// Build geometry for a specific layout. Family-tree parent facts use
    /// orthogonal branch routes; other layouts keep the curved edge geometry.
    pub fn build_in_layout(
        projection: &GraphProjection,
        positions: &BTreeMap<PersonId, Point>,
        layout_kind: crate::model::LayoutKind,
    ) -> Self {
        Self::build_with_routes(
            projection,
            positions,
            layout_kind == crate::model::LayoutKind::Family,
        )
    }

    fn build_with_routes(
        projection: &GraphProjection,
        positions: &BTreeMap<PersonId, Point>,
        family_routes: bool,
    ) -> Self {
        let mut nodes = Vec::with_capacity(projection.nodes.len());
        let mut node_by_id: BTreeMap<PersonId, NodeGeometry> = BTreeMap::new();
        for id in &projection.nodes {
            if let Some(center) = positions.get(id).copied().filter(|point| point.is_finite()) {
                let node = NodeGeometry {
                    id: *id,
                    center,
                    radius: NODE_RADIUS,
                };
                nodes.push(node.clone());
                node_by_id.insert(*id, node);
            }
        }

        // Facts between the same unordered pair receive separate offsets even
        // when they point in opposite directions or have different kinds.
        let mut groups: BTreeMap<(PersonId, PersonId), Vec<&ProjectedEdge>> = BTreeMap::new();
        for edge in &projection.edges {
            if !node_by_id.contains_key(&edge.from)
                || !node_by_id.contains_key(&edge.to)
                || edge.from == edge.to
            {
                continue;
            }
            let key = if edge.from <= edge.to {
                (edge.from, edge.to)
            } else {
                (edge.to, edge.from)
            };
            groups.entry(key).or_default().push(edge);
        }

        let mut edges = Vec::with_capacity(projection.edges.len());
        for group in groups.values_mut() {
            group.sort_by_key(|edge| (edge.kind, edge.id));
            let count = group.len();
            for (index, projected) in group.iter().enumerate() {
                let from = &node_by_id[&projected.from];
                let to = &node_by_id[&projected.to];
                let chord = to.center - from.center;
                let length = chord.length();
                if length < 1e-6 {
                    continue;
                }
                let unit = chord * (1.0 / length);
                let normal = unit.perp();
                let offset = if count == 1 {
                    if matches!(projected.kind, EdgeKind::Relation(_)) {
                        if edge_sign(projected.id) { 18.0 } else { -18.0 }
                    } else {
                        0.0
                    }
                } else {
                    (index as f64 - (count as f64 - 1.0) * 0.5) * PARALLEL_EDGE_SPACING
                };
                let end_gap = if projected.directed {
                    EDGE_END_GAP
                } else {
                    EDGE_START_GAP
                };
                let start = from.center + unit * (from.radius + EDGE_START_GAP);
                let end = to.center - unit * (to.radius + end_gap);
                let endpoint_shift = normal * (offset * 0.35).clamp(-from.radius * 0.55, from.radius * 0.55);
                let start = start + endpoint_shift;
                let end = end + endpoint_shift;
                let curve = [
                    start,
                    start + unit * (length * 0.33) + normal * offset,
                    end - unit * (length * 0.33) + normal * offset,
                    end,
                ];
                let label_anchor = cubic_point(&curve, 0.5);
                edges.push(EdgeGeometry {
                    id: projected.id,
                    kind: projected.kind,
                    from: projected.from,
                    to: projected.to,
                    directed: projected.directed,
                    label: projected.label.clone(),
                    curve,
                    route: None,
                    label_anchor,
                });
            }
        }

        let mut geometry = Self { nodes, edges };
        if family_routes {
            geometry.route_family_parent_edges();
        }
        geometry
    }

    fn route_family_parent_edges(&mut self) {
        let nodes_by_id: BTreeMap<PersonId, (Point, f64)> = self
            .nodes
            .iter()
            .map(|node| (node.id, (node.center, node.radius)))
            .collect();
        let node_index: BTreeMap<PersonId, usize> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (node.id, index))
            .collect();
        let count = self.nodes.len();
        let mut roots: Vec<usize> = (0..count).collect();
        fn find_root(roots: &mut [usize], mut index: usize) -> usize {
            while roots[index] != index {
                roots[index] = roots[roots[index]];
                index = roots[index];
            }
            index
        }
        for edge in &self.edges {
            if edge.kind != EdgeKind::Partner {
                continue;
            }
            let (Some(&left), Some(&right)) = (node_index.get(&edge.from), node_index.get(&edge.to)) else {
                continue;
            };
            let left_root = find_root(&mut roots, left);
            let right_root = find_root(&mut roots, right);
            if left_root != right_root {
                roots[right_root] = left_root;
            }
        }

        // A couple recorded as parents of the same child shares one trunk from
        // the midpoint between the partners. Both parent facts keep their own
        // geometry, so either can still be selected or removed.
        let mut parents_by_unit: BTreeMap<(PersonId, usize), Vec<PersonId>> = BTreeMap::new();
        for edge in &self.edges {
            if edge.kind != EdgeKind::Parent {
                continue;
            }
            let Some(&parent_index) = node_index.get(&edge.from) else {
                continue;
            };
            let root = find_root(&mut roots, parent_index);
            let parents = parents_by_unit.entry((edge.to, root)).or_default();
            if !parents.contains(&edge.from) {
                parents.push(edge.from);
            }
        }

        for edge in &mut self.edges {
            if edge.kind != EdgeKind::Parent {
                continue;
            }
            let Some(&parent_index) = node_index.get(&edge.from) else {
                continue;
            };
            let root = find_root(&mut roots, parent_index);
            let Some(&(target, target_radius)) = nodes_by_id.get(&edge.to) else {
                continue;
            };
            let parents = parents_by_unit
                .get(&(edge.to, root))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let mut origin = Point::default();
            let mut origin_count = 0usize;
            for parent in parents {
                if let Some(&(center, _)) = nodes_by_id.get(parent) {
                    origin = origin + center;
                    origin_count += 1;
                }
            }
            if origin_count == 0 {
                continue;
            }
            let start = origin * (1.0 / origin_count as f64);
            let dy = target.y - start.y;
            if dy.abs() < 1.0 {
                continue;
            }
            let direction = if dy > 0.0 { 1.0 } else { -1.0 };
            let end = Point::new(target.x, target.y - direction * (target_radius + EDGE_END_GAP));
            let bus_y = (start.y + end.y) * 0.5;
            let mut route = Vec::with_capacity(4);
            route.push(start);
            if (start.x - end.x).abs() > 1e-6 {
                route.push(Point::new(start.x, bus_y));
                route.push(Point::new(end.x, bus_y));
                edge.label_anchor = Point::new((start.x + end.x) * 0.5, bus_y);
            } else {
                edge.label_anchor = Point::new(start.x, (start.y + end.y) * 0.5);
            }
            route.push(end);
            edge.route = Some(route);
        }
    }

    pub fn find_node(&self, id: PersonId) -> Option<&NodeGeometry> {
        self.nodes.iter().find(|node| node.id == id)
    }

    pub fn find_edge(&self, edge_ref: EdgeRef) -> Option<&EdgeGeometry> {
        self.edges.iter().find(|edge| edge.edge_ref() == edge_ref)
    }

    /// Hit-test in screen space. Nodes take priority over edges; among edges
    /// the closest sampled curve wins. This is independent of paint order, so
    /// rendering can freely layer selection halos above normal edges.
    pub fn hit_test(&self, viewport: &Viewport, screen: Point, edge_tolerance: f64) -> Option<HitTarget> {
        let world = viewport.screen_to_world(screen);
        let mut nearest_node: Option<(f64, PersonId)> = None;
        let node_padding = 4.0 / viewport.scale.max(1e-9);
        for node in &self.nodes {
            let distance = world.distance(node.center);
            if distance <= node.radius + node_padding && nearest_node.is_none_or(|(best, _)| distance < best)
            {
                nearest_node = Some((distance, node.id));
            }
        }
        if let Some((_, id)) = nearest_node {
            return Some(HitTarget::Node(id));
        }

        let tolerance_world = edge_tolerance.max(0.0) / viewport.scale.max(1e-9);
        let mut nearest_edge: Option<(f64, EdgeRef)> = None;
        for edge in &self.edges {
            let distance = match &edge.route {
                Some(route) => distance_to_polyline(world, route),
                None => distance_to_curve(world, &edge.curve),
            };
            if distance <= tolerance_world && nearest_edge.is_none_or(|(best, _)| distance < best) {
                nearest_edge = Some((distance, edge.edge_ref()));
            }
        }
        nearest_edge.map(|(_, edge)| HitTarget::Edge(edge))
    }
}

fn edge_sign(id: FactId) -> bool {
    id.as_uuid().as_u128() & 1 == 0
}

fn cubic_point(curve: &[Point; 4], t: f64) -> Point {
    let inverse = 1.0 - t;
    curve[0] * (inverse * inverse * inverse)
        + curve[1] * (3.0 * inverse * inverse * t)
        + curve[2] * (3.0 * inverse * t * t)
        + curve[3] * (t * t * t)
}

fn distance_to_curve(point: Point, curve: &[Point; 4]) -> f64 {
    const SAMPLES: usize = 20;
    let mut previous = curve[0];
    let mut best = f64::INFINITY;
    for sample in 1..=SAMPLES {
        let next = cubic_point(curve, sample as f64 / SAMPLES as f64);
        best = best.min(distance_to_segment(point, previous, next));
        previous = next;
    }
    best
}

fn distance_to_polyline(point: Point, route: &[Point]) -> f64 {
    let mut best = f64::INFINITY;
    for pair in route.windows(2) {
        best = best.min(distance_to_segment(point, pair[0], pair[1]));
    }
    if best.is_finite() {
        return best;
    }
    route
        .first()
        .map_or(f64::INFINITY, |start| point.distance(*start))
}

fn distance_to_segment(point: Point, start: Point, end: Point) -> f64 {
    let segment = end - start;
    let length_sq = segment.dot(segment);
    if length_sq < 1e-12 {
        return point.distance(start);
    }
    let t = ((point - start).dot(segment) / length_sq).clamp(0.0, 1.0);
    point.distance(start + segment * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        graph::GraphFilter,
        library::{Command, Library, ParentInput, PartnerInput, PersonInput, RelationInput},
        model::{
            Gender, LayoutKind, LifeStatus, ParentNature, PartnerNature, Period, RelationCategory,
            RelationDirection,
        },
        viewport::Size2,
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

    fn fixture() -> (GraphProjection, BTreeMap<PersonId, Point>) {
        let mut library = Library::empty();
        for name in ["甲", "乙", "丙"] {
            library = library
                .apply(Command::CreatePerson(person(name)))
                .unwrap()
                .library;
        }
        let ids: Vec<PersonId> = library.people.keys().copied().collect();
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        library = library
            .apply(Command::CreateParent(ParentInput {
                parent: a,
                child: b,
                nature: ParentNature::Biological,
                note: String::new(),
            }))
            .unwrap()
            .library;
        library = library
            .apply(Command::CreateRelation(RelationInput {
                from: a,
                to: c,
                category: RelationCategory::Social,
                label: "朋友".into(),
                direction: RelationDirection::Symmetric,
                period: Period::default(),
                note: String::new(),
            }))
            .unwrap()
            .library;
        let projection = library.project(&GraphFilter::default(), None);
        let positions = BTreeMap::from([
            (a, Point::new(-160.0, 0.0)),
            (b, Point::new(160.0, 0.0)),
            (c, Point::new(0.0, 240.0)),
        ]);
        (projection, positions)
    }

    #[test]
    fn geometry_contains_nodes_and_trimmed_edges() {
        let (projection, positions) = fixture();
        let geometry = GraphGeometry::build(&projection, &positions);
        assert_eq!(geometry.nodes.len(), 3);
        assert_eq!(geometry.edges.len(), 2);
        for edge in &geometry.edges {
            let from = geometry.find_node(edge.from).unwrap();
            let to = geometry.find_node(edge.to).unwrap();
            assert!(edge.curve[0].distance(from.center) >= from.radius);
            assert!(edge.curve[3].distance(to.center) >= to.radius);
            assert!(edge.curve.iter().all(|point| point.is_finite()));
        }
    }

    #[test]
    fn family_layout_routes_parent_edges_orthogonally_and_hit_tests_the_branch() {
        let (projection, _) = fixture();
        let ids: Vec<PersonId> = projection.nodes.clone();
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        let positions = BTreeMap::from([
            (a, Point::new(-160.0, -110.0)),
            (b, Point::new(150.0, 130.0)),
            (c, Point::new(360.0, 260.0)),
        ]);
        let geometry = GraphGeometry::build_in_layout(&projection, &positions, LayoutKind::Family);
        let parent = geometry
            .edges
            .iter()
            .find(|edge| edge.kind == EdgeKind::Parent)
            .expect("parent edge");
        let relation = geometry
            .edges
            .iter()
            .find(|edge| matches!(edge.kind, EdgeKind::Relation(_)))
            .expect("relation edge");
        assert!(relation.route.is_none(), "non-family facts stay curved");
        let route = parent.route.as_ref().expect("family parent edge has a route");
        assert_eq!(route.len(), 4);
        let end_y = positions[&b].y - (NODE_RADIUS + EDGE_END_GAP);
        let bus_y = (positions[&a].y + end_y) * 0.5;
        assert_eq!(route[0], positions[&a]);
        assert_eq!(route[1], Point::new(positions[&a].x, bus_y));
        assert_eq!(route[2], Point::new(positions[&b].x, bus_y));
        assert_eq!(route[3], Point::new(positions[&b].x, end_y));
        assert_eq!(parent.point_at(0.0), route[0]);
        assert_eq!(parent.point_at(1.0), route[3]);
        let expected_anchor = Point::new((route[0].x + route[3].x) * 0.5, bus_y);
        assert_eq!(parent.label_anchor, expected_anchor);

        // The horizontal middle of the route is far from the original
        // straight Bezier, but clicking it must select the parent fact.
        let viewport = Viewport {
            scale: 1.0,
            offset: Point::new(400.0, 300.0),
        };
        let on_rail = viewport.world_to_screen(Point::new((positions[&a].x + positions[&b].x) * 0.5, bus_y));
        assert_eq!(
            geometry.hit_test(&viewport, on_rail, EDGE_HIT_TOLERANCE),
            Some(HitTarget::Edge(parent.edge_ref()))
        );
        let on_drop =
            viewport.world_to_screen(Point::new(positions[&b].x, bus_y + (end_y - bus_y).abs() * 0.5));
        assert_eq!(
            geometry.hit_test(&viewport, on_drop, EDGE_HIT_TOLERANCE),
            Some(HitTarget::Edge(parent.edge_ref()))
        );
        let force_geometry = GraphGeometry::build_in_layout(&projection, &positions, LayoutKind::Force);
        assert!(
            force_geometry.edges.iter().all(|edge| edge.route.is_none()),
            "only family-tree parent facts use orthogonal routes"
        );
    }

    #[test]
    fn family_routes_share_a_couple_trunk_from_the_midpoint() {
        let mut library = Library::empty();
        for name in ["父", "母", "子"] {
            library = library
                .apply(Command::CreatePerson(person(name)))
                .unwrap()
                .library;
        }
        let by_name = |library: &Library, name: &str| {
            library
                .people
                .values()
                .find(|person| person.name == name)
                .unwrap()
                .id
        };
        let father = by_name(&library, "父");
        let mother = by_name(&library, "母");
        let child = by_name(&library, "子");
        library = library
            .apply(Command::CreatePartner(PartnerInput {
                a: father,
                b: mother,
                nature: PartnerNature::Marriage,
                status: crate::model::PartnerStatus::Ongoing,
                period: Period::default(),
                note: String::new(),
            }))
            .unwrap()
            .library;
        for parent_id in [father, mother] {
            library = library
                .apply(Command::CreateParent(ParentInput {
                    parent: parent_id,
                    child,
                    nature: ParentNature::Biological,
                    note: String::new(),
                }))
                .unwrap()
                .library;
        }
        let projection = library.project(&GraphFilter::default(), None);
        let positions = BTreeMap::from([
            (father, Point::new(-86.0, -218.0)),
            (mother, Point::new(86.0, -218.0)),
            (child, Point::new(0.0, 0.0)),
        ]);
        let geometry = GraphGeometry::build_in_layout(&projection, &positions, LayoutKind::Family);
        let routes: Vec<&Vec<Point>> = geometry
            .edges
            .iter()
            .filter(|edge| edge.kind == EdgeKind::Parent)
            .map(|edge| edge.route.as_ref().expect("routed parent edge"))
            .collect();
        assert_eq!(routes.len(), 2);
        assert_eq!(
            routes[0], routes[1],
            "both parent facts share one trunk and branch rail"
        );
        let route = routes[0];
        assert_eq!(
            route.len(),
            2,
            "straight vertical trunk when child is under the couple midpoint"
        );
        assert_eq!(route[0], Point::new(0.0, -218.0));
        assert_eq!(route[1], Point::new(0.0, -(NODE_RADIUS + EDGE_END_GAP)));
        assert!(
            geometry
                .edges
                .iter()
                .filter(|edge| edge.kind == EdgeKind::Parent)
                .all(|edge| edge.label_anchor
                    == Point::new(0.0, (-218.0 - (NODE_RADIUS + EDGE_END_GAP)) * 0.5))
        );
    }

    #[test]
    fn hit_testing_finds_nodes_edges_and_empty_space() {
        let (projection, positions) = fixture();
        let geometry = GraphGeometry::build(&projection, &positions);
        let _fit_check = Viewport::fit(
            None,
            Size2 {
                width: 800.0,
                height: 600.0,
            },
            30.0,
        );
        // Override scale/offset so world == screen for easy points.
        let viewport = Viewport {
            scale: 1.0,
            offset: Point::new(400.0, 300.0),
        };
        let node_screen = viewport.world_to_screen(positions.values().next().copied().unwrap());
        assert!(matches!(
            geometry.hit_test(&viewport, node_screen, EDGE_HIT_TOLERANCE),
            Some(HitTarget::Node(_))
        ));

        let edge = &geometry.edges[0];
        let edge_screen = viewport.world_to_screen(edge.point_at(0.5));
        assert_eq!(
            geometry.hit_test(&viewport, edge_screen, EDGE_HIT_TOLERANCE),
            Some(HitTarget::Edge(edge.edge_ref()))
        );
        assert!(
            geometry
                .hit_test(&viewport, Point::new(790.0, 590.0), EDGE_HIT_TOLERANCE)
                .is_none()
        );
    }

    #[test]
    fn parallel_facts_are_offset_and_individually_hittable() {
        let mut library = Library::empty();
        for name in ["甲", "乙"] {
            library = library
                .apply(Command::CreatePerson(person(name)))
                .unwrap()
                .library;
        }
        let ids: Vec<PersonId> = library.people.keys().copied().collect();
        for label in ["朋友", "同事"] {
            library = library
                .apply(Command::CreateRelation(RelationInput {
                    from: ids[0],
                    to: ids[1],
                    category: RelationCategory::Social,
                    label: label.into(),
                    direction: RelationDirection::Symmetric,
                    period: Period::default(),
                    note: String::new(),
                }))
                .unwrap()
                .library;
        }
        let projection = library.project(&GraphFilter::default(), None);
        let positions = BTreeMap::from([
            (ids[0], Point::new(-200.0, 0.0)),
            (ids[1], Point::new(200.0, 0.0)),
        ]);
        let geometry = GraphGeometry::build(&projection, &positions);
        assert_eq!(geometry.edges.len(), 2);
        assert_ne!(geometry.edges[0].point_at(0.5), geometry.edges[1].point_at(0.5));
        let viewport = Viewport {
            scale: 1.0,
            offset: Point::new(500.0, 300.0),
        };
        for edge in &geometry.edges {
            let screen = viewport.world_to_screen(edge.point_at(0.5));
            let hit = geometry.hit_test(&viewport, screen, EDGE_HIT_TOLERANCE);
            assert_eq!(hit, Some(HitTarget::Edge(edge.edge_ref())));
        }
    }

    #[test]
    fn geometry_skips_nodes_without_positions() {
        let (projection, mut positions) = fixture();
        let removed = *positions.keys().next().unwrap();
        positions.remove(&removed);
        let geometry = GraphGeometry::build(&projection, &positions);
        assert_eq!(geometry.nodes.len(), 2);
        assert!(geometry.edges.is_empty(), "edges need both positioned endpoints");
    }
}
