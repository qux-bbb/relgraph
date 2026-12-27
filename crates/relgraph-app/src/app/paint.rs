use super::*;
use crate::theme;
use gpui_kit::{PathBuilder, fill};

pub(super) struct GraphPaintData {
    pub geometry: GraphGeometry,
    pub viewport: Viewport,
    pub layout_kind: LayoutKind,
    pub selection: Selection,
    pub hover: Option<HitTarget>,
    pub layout_pending: bool,
}

fn screen(origin: gpui_kit::Point<Pixels>, local: WorldPoint) -> gpui_kit::Point<Pixels> {
    gpui_kit::point(origin.x + px(local.x as f32), origin.y + px(local.y as f32))
}

fn screen_curve(
    origin: gpui_kit::Point<Pixels>,
    viewport: Viewport,
    curve: &[WorldPoint; 4],
) -> [gpui_kit::Point<Pixels>; 4] {
    [
        screen(origin, viewport.world_to_screen(curve[0])),
        screen(origin, viewport.world_to_screen(curve[1])),
        screen(origin, viewport.world_to_screen(curve[2])),
        screen(origin, viewport.world_to_screen(curve[3])),
    ]
}

fn shift_curve(
    points: [gpui_kit::Point<Pixels>; 4],
    normal_x: f32,
    normal_y: f32,
) -> [gpui_kit::Point<Pixels>; 4] {
    points.map(|point| gpui_kit::point(point.x + px(normal_x), point.y + px(normal_y)))
}

fn stroke_curve(
    window: &mut Window,
    curve: [gpui_kit::Point<Pixels>; 4],
    width: f32,
    color: Rgba,
    dash: Option<&[f32]>,
) {
    let mut builder = PathBuilder::stroke(px(width));
    if let Some(pattern) = dash {
        let dashes: Vec<Pixels> = pattern.iter().map(|value| px(*value)).collect();
        builder = builder.dash_array(&dashes);
    }
    builder.move_to(curve[0]);
    builder.cubic_bezier_to(curve[3], curve[1], curve[2]);
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_arrow_tip(
    window: &mut Window,
    tip: gpui_kit::Point<Pixels>,
    previous: gpui_kit::Point<Pixels>,
    color: Rgba,
    length: f32,
    half_width: f32,
) {
    let dx = tip.x.as_f32() - previous.x.as_f32();
    let dy = tip.y.as_f32() - previous.y.as_f32();
    let segment_length = (dx * dx + dy * dy).sqrt();
    if segment_length < 1e-4 {
        return;
    }
    let ux = dx / segment_length;
    let uy = dy / segment_length;
    let tip_x = tip.x.as_f32();
    let tip_y = tip.y.as_f32();
    let base_x = tip_x - ux * length;
    let base_y = tip_y - uy * length;
    let normal_x = -uy;
    let normal_y = ux;
    let mut builder = PathBuilder::fill();
    builder.move_to(gpui_kit::point(px(tip_x), px(tip_y)));
    builder.line_to(gpui_kit::point(
        px(base_x + normal_x * half_width),
        px(base_y + normal_y * half_width),
    ));
    builder.line_to(gpui_kit::point(
        px(base_x - normal_x * half_width),
        px(base_y - normal_y * half_width),
    ));
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn stroke_polyline(
    window: &mut Window,
    points: &[gpui_kit::Point<Pixels>],
    width: f32,
    color: Rgba,
    dash: Option<&[f32]>,
) {
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
    if rest.is_empty() {
        return;
    }
    let mut builder = PathBuilder::stroke(px(width));
    if let Some(pattern) = dash {
        let dashes: Vec<Pixels> = pattern.iter().map(|value| px(*value)).collect();
        builder = builder.dash_array(&dashes);
    }
    builder.move_to(first);
    for &point in rest {
        builder.line_to(point);
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_disc(window: &mut Window, center: gpui_kit::Point<Pixels>, radius: f32, color: Rgba) {
    let bounds = Bounds::new(
        gpui_kit::point(center.x - px(radius), center.y - px(radius)),
        gpui_kit::size(px(radius * 2.0), px(radius * 2.0)),
    );
    window.paint_quad(fill(bounds, color).corner_radii(px(radius)));
}

pub(super) fn edge_color(kind: EdgeKind) -> u32 {
    match kind {
        EdgeKind::Parent => theme::PARENT_EDGE,
        EdgeKind::Partner => theme::PARTNER_EDGE,
        EdgeKind::Relation(RelationCategory::Family) => theme::RELATION_FAMILY_EDGE,
        EdgeKind::Relation(RelationCategory::Social) => theme::RELATION_SOCIAL_EDGE,
        EdgeKind::Relation(RelationCategory::Work) => theme::RELATION_WORK_EDGE,
        EdgeKind::Relation(RelationCategory::Other) => theme::RELATION_OTHER_EDGE,
    }
}

pub(super) fn edge_dash(kind: EdgeKind) -> Option<&'static [f32]> {
    match kind {
        EdgeKind::Parent | EdgeKind::Partner => None,
        EdgeKind::Relation(RelationCategory::Family) => Some(&[8.0, 4.5]),
        EdgeKind::Relation(RelationCategory::Social) => Some(&[2.5, 4.5]),
        EdgeKind::Relation(RelationCategory::Work) => Some(&[9.0, 4.0, 2.5, 4.0]),
        EdgeKind::Relation(RelationCategory::Other) => Some(&[4.0, 4.0]),
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_directed_arrow(
    window: &mut Window,
    kind: EdgeKind,
    relationship_network: bool,
    strong: bool,
    scale: f32,
    tip: gpui_kit::Point<Pixels>,
    previous: gpui_kit::Point<Pixels>,
    color: Rgba,
) {
    match kind {
        EdgeKind::Partner => {}
        EdgeKind::Parent => {
            // Parent arrows are direction hints, not the main visual. In the
            // relationship network they stay hidden in overview and appear
            // only for highlighted edges or after zooming in closer.
            if relationship_network && !strong && scale < 1.25 {
                return;
            }
            let (length, half_width) = if strong { (7.6, 3.9) } else { (6.4, 3.2) };
            paint_arrow_tip(window, tip, previous, color, length, half_width);
        }
        EdgeKind::Relation(_) => {
            let (length, half_width) = if strong { (8.5, 4.2) } else { (7.4, 3.6) };
            paint_arrow_tip(window, tip, previous, color, length, half_width);
        }
    }
}

pub(super) fn paint_graph(bounds: Bounds<Pixels>, data: &GraphPaintData, window: &mut Window, _cx: &mut App) {
    let origin = bounds.origin;
    let width = bounds.size.width.as_f32();
    let height = bounds.size.height.as_f32();
    let scale = data.viewport.scale;

    // Paper dot grid, anchored to world space through the current offset.
    let spacing = (31.0 * (scale as f32).sqrt()).clamp(21.0, 38.0);
    let start_x = (data.viewport.offset.x.rem_euclid(spacing as f64)) as f32;
    let start_y = (data.viewport.offset.y.rem_euclid(spacing as f64)) as f32;
    let mut y = start_y;
    while y < height {
        let mut x = start_x;
        while x < width {
            window.paint_quad(fill(
                Bounds::new(
                    gpui_kit::point(origin.x + px(x - 0.7), origin.y + px(y - 0.7)),
                    gpui_kit::size(px(1.4), px(1.4)),
                ),
                rgb(theme::GRAPH_DOT).opacity(0.8),
            ));
            x += spacing;
        }
        y += spacing;
    }

    let selected_node = match data.selection {
        Selection::Person(id) => Some(id),
        _ => None,
    };
    let selected_edge = match data.selection {
        Selection::Edge(edge) => Some(edge),
        _ => None,
    };
    let neighbors: BTreeSet<PersonId> = selected_node
        .map(|selected| {
            data.geometry
                .edges
                .iter()
                .filter_map(|edge| {
                    if edge.from == selected {
                        Some(edge.to)
                    } else if edge.to == selected {
                        Some(edge.from)
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    // Facts first, below the people.
    for edge in &data.geometry.edges {
        let edge_ref = edge.edge_ref();
        let is_hover_edge = matches!(data.hover, Some(HitTarget::Edge(hover)) if hover == edge_ref);
        let is_selected_edge = selected_edge == Some(edge_ref);
        let incident_to_selected =
            selected_node.is_some_and(|selected| edge.from == selected || edge.to == selected);
        let strong = is_hover_edge || is_selected_edge || incident_to_selected;
        let dim = match data.selection {
            Selection::Person(_) => !incident_to_selected,
            Selection::Edge(_) => !is_selected_edge,
            Selection::None => false,
        };
        let base_alpha = match edge.kind {
            EdgeKind::Parent => 0.74,
            EdgeKind::Partner => 0.86,
            EdgeKind::Relation(_) => 0.64,
        };
        let alpha = if dim {
            0.12
        } else if strong {
            1.0
        } else {
            base_alpha
        };
        let color = edge_color(edge.kind);
        let width = match edge.kind {
            EdgeKind::Parent => 1.9,
            EdgeKind::Partner => 1.8,
            EdgeKind::Relation(RelationCategory::Family) => 1.65,
            EdgeKind::Relation(_) => 1.5,
        } + if strong { 0.7 } else { 0.0 };
        let tint = rgb(color).opacity(alpha);
        let screen_points = screen_curve(origin, data.viewport, &edge.curve);
        let dash = edge_dash(edge.kind);
        let relationship_network = data.layout_kind == LayoutKind::Force;

        if edge.kind == EdgeKind::Partner {
            let dx = screen_points[3].x.as_f32() - screen_points[0].x.as_f32();
            let dy = screen_points[3].y.as_f32() - screen_points[0].y.as_f32();
            let length = (dx * dx + dy * dy).sqrt().max(1e-4);
            let nx = -dy / length * 2.7;
            let ny = dx / length * 2.7;
            stroke_curve(window, shift_curve(screen_points, nx, ny), width, tint, None);
            stroke_curve(window, shift_curve(screen_points, -nx, -ny), width, tint, None);
        } else if let Some(route) = &edge.route {
            let screen_path: Vec<gpui_kit::Point<Pixels>> = route
                .iter()
                .map(|&point| screen(origin, data.viewport.world_to_screen(point)))
                .collect();
            stroke_polyline(window, &screen_path, width, tint, dash);
            if edge.directed && screen_path.len() >= 2 {
                let tip = screen_path[screen_path.len() - 1];
                let previous = screen_path[screen_path.len() - 2];
                paint_directed_arrow(
                    window,
                    edge.kind,
                    relationship_network,
                    strong,
                    data.viewport.scale as f32,
                    tip,
                    previous,
                    tint,
                );
            }
        } else {
            stroke_curve(window, screen_points, width, tint, dash);
            if edge.directed {
                paint_directed_arrow(
                    window,
                    edge.kind,
                    relationship_network,
                    strong,
                    data.viewport.scale as f32,
                    screen_points[3],
                    screen_points[2],
                    tint,
                );
            }
        }
    }

    let mut node_order: Vec<usize> = (0..data.geometry.nodes.len()).collect();
    node_order.sort_by_key(|index| {
        let node = &data.geometry.nodes[*index];
        if selected_node == Some(node.id) {
            3
        } else if matches!(data.hover, Some(HitTarget::Node(id)) if id == node.id) {
            2
        } else if neighbors.contains(&node.id) {
            1
        } else {
            0
        }
    });

    for index in node_order {
        let node = &data.geometry.nodes[index];
        let is_selected = selected_node == Some(node.id);
        let is_hovered = matches!(data.hover, Some(HitTarget::Node(id)) if id == node.id);
        let is_neighbor = neighbors.contains(&node.id);
        let dim = match data.selection {
            Selection::Person(_) => !is_selected && !is_neighbor,
            Selection::Edge(edge) => data.geometry.find_edge(edge).is_none_or(|selected_geometry| {
                node.id != selected_geometry.from && node.id != selected_geometry.to
            }),
            Selection::None => false,
        };
        let alpha = if dim { 0.30 } else { 1.0 };
        let center = screen(origin, data.viewport.world_to_screen(node.center));
        let mut radius = (node.radius * scale).max(3.5) as f32;
        if is_selected {
            radius *= 1.08;
            paint_disc(window, center, radius + 10.0, rgb(theme::PRIMARY).opacity(0.08));
            paint_disc(window, center, radius + 4.0, rgb(theme::PRIMARY).opacity(0.28));
        } else if is_hovered {
            paint_disc(window, center, radius + 3.5, rgb(theme::PRIMARY).opacity(0.20));
        }
        let border = if is_selected {
            theme::PRIMARY_STRONG
        } else if is_neighbor {
            0x91b0a5
        } else {
            0xcfcabe
        };
        let border_alpha = if dim { 0.28 } else { 1.0 };
        paint_disc(window, center, radius, rgb(border).opacity(border_alpha));
        let inner = (radius - if radius > 8.0 { 1.4 } else { 0.8 }).max(1.0);
        let fill_color = if is_selected { theme::PRIMARY } else { theme::CARD };
        paint_disc(window, center, inner, rgb(fill_color).opacity(alpha));
        if is_selected {
            paint_disc(
                window,
                center,
                (radius - 5.0).max(1.0),
                rgb(theme::PRIMARY_STRONG).opacity(0.16),
            );
        }
    }

    let _ = data.layout_pending;
}
