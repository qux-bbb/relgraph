use super::paint::GraphPaintData;
use super::*;
use crate::theme;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::component::{Disableable, Sizable};
use gpui_kit::prelude::FluentBuilder;

fn txt(content: impl Into<SharedString>, size: f32, color: u32, weight: FontWeight) -> Div {
    div()
        .text_size(px(size))
        .line_height(relative(1.35))
        .text_color(rgb(color))
        .font_weight(weight)
        .child(content.into())
}

fn eyebrow(content: impl Into<SharedString>) -> Div {
    txt(content, 10.5, theme::MUTED, FontWeight::SEMIBOLD)
}

fn tag(content: impl Into<SharedString>, bg: u32, fg: u32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(22.))
        .px(px(8.))
        .rounded(px(7.))
        .bg(rgb(bg))
        .child(txt(content, 11., fg, FontWeight::MEDIUM))
}

fn avatar(initial: &str, palette: (u32, u32), size: f32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(rgb(palette.0))
        .child(txt(initial.to_string(), size * 0.42, palette.1, FontWeight::BOLD))
}

fn initial_of(name: &str) -> String {
    name.trim()
        .chars()
        .next()
        .map(|ch| ch.to_string())
        .unwrap_or_else(|| "？".to_owned())
}

fn custom_variant(cx: &App, bg: u32, fg: u32, hover: u32, hover_fg: u32) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(rgb(bg).into())
        .foreground(rgb(fg).into())
        .hover(rgb(hover).into())
        .hover_foreground(rgb(hover_fg).into())
        .active(rgb(hover).into())
}

fn filled_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Button {
    Button::new(id)
        .label(label)
        .custom(custom_variant(
            cx,
            theme::PRIMARY,
            0xffffff,
            theme::PRIMARY_STRONG,
            0xffffff,
        ))
        .bg(rgb(theme::PRIMARY))
        .text_color(rgb(0xffffff))
        .border_1()
        .border_color(rgb(theme::PRIMARY))
        .rounded(px(10.))
}

fn outline_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Button {
    Button::new(id)
        .label(label)
        .custom(custom_variant(
            cx,
            theme::PRIMARY,
            theme::INK,
            theme::PRIMARY_SOFT,
            theme::PRIMARY_STRONG,
        ))
        .bg(rgb(theme::CARD))
        .text_color(rgb(theme::INK))
        .border_1()
        .border_color(rgb(theme::BORDER))
        .rounded(px(10.))
}

fn ghost_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .label(label)
        .ghost()
        .text_color(rgb(theme::INK_SOFT))
        .rounded(px(9.))
}

fn danger_button(id: impl Into<ElementId>, label: impl Into<SharedString>, cx: &App) -> Button {
    Button::new(id)
        .label(label)
        .custom(custom_variant(cx, theme::DANGER, 0xffffff, 0x7f382d, 0xffffff))
        .bg(rgb(theme::DANGER))
        .text_color(rgb(0xffffff))
        .border_1()
        .border_color(rgb(theme::DANGER))
        .rounded(px(10.))
}

fn section_heading(title: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(div().w(px(3.)).h(px(13.)).rounded(px(2.)).bg(rgb(theme::PRIMARY)))
        .child(txt(title, 13., theme::INK, FontWeight::SEMIBOLD))
}

fn field_label(label: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .child(txt(label, 11.5, theme::INK_SOFT, FontWeight::SEMIBOLD))
}

fn muted(text_value: impl Into<SharedString>) -> Div {
    txt(text_value, 12., theme::MUTED, FontWeight::NORMAL)
}

fn period_text(period: &relgraph_core::Period) -> String {
    match (period.start, period.end) {
        (Some(start), Some(end)) => format!("{start} 至 {end}"),
        (Some(start), None) => format!("{start} 起"),
        (None, Some(end)) => format!("至 {end}"),
        (None, None) => "时间未记录".to_owned(),
    }
}

fn person_lifespan(person: &relgraph_core::Person) -> String {
    match (person.birth_date, person.death_date) {
        (Some(birth), Some(death)) => format!("{birth} – {death}"),
        (Some(birth), None) => format!("{birth} 年生"),
        (None, Some(death)) => format!("卒于 {death}"),
        (None, None) => {
            if person.life_status == relgraph_core::LifeStatus::Unknown {
                "生卒未记录".to_owned()
            } else {
                person.life_status.label_zh().to_owned()
            }
        }
    }
}

fn short_path(path: &std::path::Path) -> String {
    let display = path.to_string_lossy();
    let chars: Vec<char> = display.chars().collect();
    if chars.len() <= 46 {
        display.into_owned()
    } else {
        let head: String = chars.iter().take(18).collect();
        let tail: String = chars.iter().skip(chars.len() - 24).collect();
        format!("{head}…{tail}")
    }
}

impl Render for RelGraphApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.graph_size = Self::graph_area_size_for_window(window);
        let content = if self.library.is_some() {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .child(self.render_topbar(cx))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h(px(0.))
                        .w_full()
                        .child(self.render_left_panel(window, cx))
                        .child(self.render_graph(cx))
                        .child(self.render_right_panel(window, cx)),
                )
                .child(self.render_statusbar(cx))
        } else {
            self.render_welcome(cx)
        };

        let mut root = div()
            .id("relgraph-root")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(rgb(theme::PAPER))
            .font_family(theme::FONT_FAMILY)
            .text_size(px(13.))
            .text_color(rgb(theme::INK))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_move(cx.listener(Self::on_root_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_root_mouse_up))
            .child(content);
        if let Some(toast) = self.render_toast(cx) {
            root = root.child(toast);
        }
        if let Some(modal) = self.render_modal(cx) {
            root = root.child(modal);
        }
        root
    }
}

impl RelGraphApp {
    fn render_welcome(&self, cx: &mut Context<Self>) -> Div {
        let recents = self.settings.recent.clone();
        let loading = self.has_pending_open();
        let recent_rows: Vec<AnyElement> = if recents.is_empty() {
            vec![
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(txt("还没有打开过资料库", 13., theme::INK, FontWeight::SEMIBOLD))
                    .child(muted("新建的资料库会保存在本机。下次从这里一键回到你的图谱。"))
                    .into_any_element(),
            ]
        } else {
            recents
                .iter()
                .enumerate()
                .map(|(index, recent)| {
                    let path = recent.path.clone();
                    div()
                        .id(SharedString::from(format!("recent-{index}")))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .w_full()
                        .px(px(12.))
                        .py(px(10.))
                        .rounded(px(11.))
                        .bg(rgb(theme::PANEL))
                        .border_1()
                        .border_color(rgb(theme::BORDER_SOFT))
                        .cursor_pointer()
                        .hover(|style| {
                            style
                                .bg(rgb(theme::PRIMARY_SOFT))
                                .border_color(rgb(theme::PRIMARY_LINE))
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            if !this.has_pending_open() {
                                this.open_library_path(path.clone(), cx);
                            }
                        }))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(36.))
                                .rounded(px(10.))
                                .bg(rgb(theme::PRIMARY_SOFT))
                                .child(txt("▤", 16., theme::PRIMARY, FontWeight::SEMIBOLD)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.))
                                .gap(px(2.))
                                .child(txt(recent.title.clone(), 13.5, theme::INK, FontWeight::SEMIBOLD))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgb(theme::MUTED))
                                        .truncate()
                                        .child(short_path(&recent.path)),
                                ),
                        )
                        .child(txt("打开 →", 11.5, theme::PRIMARY, FontWeight::SEMIBOLD))
                        .into_any_element()
                })
                .collect()
        };

        let mut page = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(theme::PAPER));

        // Brand strip.
        page = page.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .h(px(64.))
                .px(px(34.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(11.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(34.))
                                .rounded(px(10.))
                                .bg(rgb(theme::PRIMARY))
                                .child(txt("RG", 13., 0xffffff, FontWeight::BOLD)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(txt("RelGraph", 17., theme::INK, FontWeight::BOLD))
                                .child(muted("家族与人际关系图谱")),
                        ),
                )
                .child(tag("本地 · 离线 · 单机", theme::CHIP_BG, theme::MUTED)),
        );

        let hero_left = div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .child(tag("RELATIONSHIP GRAPH", theme::PRIMARY_SOFT, theme::PRIMARY_STRONG))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(txt("把重要的人，和你们之间的", 34., theme::INK, FontWeight::BOLD))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(12.))
                            .child(txt("关系", 34., theme::PRIMARY, FontWeight::BOLD))
                            .child(txt("留在本地。", 34., theme::INK, FontWeight::BOLD)),
                    ),
            )
            .child(
                div()
                    .max_w(px(470.))
                    .child(txt(
                        "RelGraph 是一个专注的桌面图谱工具：记录人物、亲子、伴侣和其他关系，再用清晰的家族树或关系网看见它们。所有资料保存在你自己的电脑上，不需要账号，也不依赖网络。",
                        14.,
                        theme::INK_SOFT,
                        FontWeight::NORMAL,
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .pt(px(4.))
                    .child(
                        filled_button("welcome-new-library", "＋ 新建资料库", cx)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                if !this.has_pending_open() {
                                    let _ = this.request(ProtectedAction::OpenNewLibrary, window, cx);
                                }
                            })),
                    )
                    .child(
                        outline_button("welcome-open-library", "打开已有资料库", cx)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                if !this.has_pending_open() {
                                    let _ = this.request(ProtectedAction::OpenLibrary, window, cx);
                                }
                            })),
                    )
                    .child(
                        outline_button("welcome-open-sample", "打开内置示例", cx)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                if !this.has_pending_open() {
                                    let _ = this.request(ProtectedAction::OpenSample, window, cx);
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(26.))
                    .pt(px(14.))
                    .child(welcome_feature("01", "人物档案", "姓名、别名、生卒与备注"))
                    .child(welcome_feature("02", "关系事实", "亲子、伴侣与其他关系"))
                    .child(welcome_feature("03", "JSON 备份", "随时导出，跨机器保留")),
            );

        let recents_card = div()
            .w(px(390.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(20.))
            .rounded(px(18.))
            .bg(rgb(theme::CARD))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(txt("最近打开", 14., theme::INK, FontWeight::SEMIBOLD))
                    .child(eyebrow("RECENT")),
            )
            .children(recent_rows);

        page = page.child(
            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .items_center()
                .justify_center()
                .px(px(44.))
                .pb(px(26.))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap(px(46.))
                        .w_full()
                        .max_w(px(1180.))
                        .child(hero_left)
                        .child(recents_card),
                ),
        );

        page = page.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(34.))
                .h(px(46.))
                .border_t_1()
                .border_color(rgb(theme::BORDER_SOFT))
                .child(muted(
                    "资料库保存在本机目录中；第一次使用可以打开内置示例，几秒钟就能看到完整图谱。",
                ))
                .child(muted("RelGraph 0.1.0")),
        );

        if loading {
            let importing = self.pending.values().any(|op| matches!(op, PendingOp::Import));
            let preparing_sample = self
                .pending
                .values()
                .any(|op| matches!(op, PendingOp::Sample { .. }));
            let label = if importing {
                "正在导入并校验备份…"
            } else if preparing_sample {
                "正在准备示例资料库…"
            } else {
                "正在打开资料库…"
            };
            page = page.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hsla(45.0 / 360.0, 0.25, 0.96, 0.72))
                    .child(
                        div()
                            .px(px(20.))
                            .py(px(13.))
                            .rounded(px(12.))
                            .bg(rgb(theme::CARD))
                            .border_1()
                            .border_color(rgb(theme::BORDER))
                            .child(txt(label, 13., theme::INK, FontWeight::SEMIBOLD)),
                    ),
            );
        }
        page
    }

    fn render_topbar(&self, cx: &mut Context<Self>) -> Div {
        let Some(loaded) = &self.library else {
            return div();
        };
        let title = loaded.title.clone();
        let saving = self.has_pending_apply();
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(14.))
            .h(px(TOPBAR_HEIGHT))
            .px(px(20.))
            .bg(rgb(theme::CARD))
            .border_b_1()
            .border_color(rgb(theme::BORDER))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.))
                    .w(px(228.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .rounded(px(9.))
                            .bg(rgb(theme::PRIMARY))
                            .child(txt("RG", 12., 0xffffff, FontWeight::BOLD)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(txt("RelGraph", 16., theme::INK, FontWeight::BOLD))
                            .child(txt("你的本地关系图谱", 9.5, theme::MUTED, FontWeight::NORMAL)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .min_w(px(0.))
                    .child(
                        outline_button("library-menu-button", "▤ 资料库菜单 ▾", cx).on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.open_library_modal(window, cx);
                            },
                        )),
                    )
                    .child(
                        div()
                            .id("current-library")
                            .flex()
                            .flex_col()
                            .min_w(px(0.))
                            .child(txt("当前资料库", 9.5, theme::MUTED, FontWeight::NORMAL))
                            .child(div().max_w(px(230.)).truncate().child(txt(
                                title,
                                12.5,
                                theme::INK,
                                FontWeight::SEMIBOLD,
                            ))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .w(px(210.))
                            .h(px(36.))
                            .child(Input::new(&self.search_input).w_full().cleanable(true)),
                    )
                    .child(
                        filled_button("toolbar-new-person", "＋ 新增人物", cx).on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                let _ = this.request(ProtectedAction::BeginNewPerson, window, cx);
                            },
                        )),
                    )
                    .child(
                        outline_button("toolbar-new-relation", "＋ 新增关系", cx).on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                let _ = this.request(ProtectedAction::BeginNewRelation, window, cx);
                            },
                        )),
                    ),
            )
            .child(if saving {
                div().flex().items_center().gap(px(6.)).child(txt(
                    "保存中…",
                    11.,
                    theme::AMBER,
                    FontWeight::MEDIUM,
                ))
            } else {
                div().w(px(0.))
            })
    }

    fn render_left_panel(&self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(loaded) = &self.library else {
            return div();
        };
        let library = &loaded.library;
        let people = self.search_people(library);
        let total = library.people.len();
        let shown = people.len();
        let limit = 200.min(shown);
        let mut rows: Vec<AnyElement> = Vec::new();
        for id in people.iter().take(limit) {
            let Some(person) = library.people.get(id) else {
                continue;
            };
            let person_id = *id;
            let selected = self.selection == Selection::Person(person_id);
            let palette = theme::avatar_palette(person_id);
            let meta = format!("{} · {}", person.gender.label_zh(), person_lifespan(person));
            let mut row = div()
                .id(SharedString::from(format!("person-row-{person_id}")))
                .flex()
                .items_center()
                .gap(px(10.))
                .w_full()
                .h(px(56.))
                .px(px(8.))
                .rounded(px(11.))
                .cursor_pointer()
                .bg(if selected {
                    rgb(theme::PRIMARY_SOFT)
                } else {
                    rgb(theme::PANEL)
                })
                .hover(|style| style.bg(rgb(0xf0f4f1)))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    let _ = this.request(ProtectedAction::SelectPerson(person_id), window, cx);
                }))
                .child(avatar(&initial_of(&person.name), palette, 34.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(div().min_w(px(0.)).truncate().child(txt(
                                    person.name.clone(),
                                    13.,
                                    theme::INK,
                                    FontWeight::SEMIBOLD,
                                )))
                                .when(
                                    person.life_status == relgraph_core::LifeStatus::Deceased,
                                    |this| this.child(tag("已故", theme::CHIP_BG, theme::MUTED)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(theme::MUTED))
                                .truncate()
                                .child(meta),
                        ),
                )
                .child(txt("›", 17., theme::FAINT, FontWeight::NORMAL));
            if selected {
                row = row.border_1().border_color(rgb(theme::PRIMARY_LINE));
            }
            rows.push(row.into_any_element());
        }

        let mut filter_chips: Vec<AnyElement> = Vec::new();
        let filter_options = [
            ("filter-parents", "亲子", self.filter.show_parents),
            ("filter-partners", "伴侣", self.filter.show_partners),
            ("filter-family", "亲属", self.filter.show_family),
            ("filter-social", "社交", self.filter.show_social),
            ("filter-work", "工作", self.filter.show_work),
            ("filter-other", "其他", self.filter.show_other),
        ];
        for (id, label, checked) in filter_options {
            let filter = self.filter;
            let chip = div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(28.))
                .px(px(9.))
                .rounded(px(8.))
                .cursor_pointer()
                .bg(if checked {
                    rgb(theme::PRIMARY_SOFT)
                } else {
                    rgb(theme::PANEL)
                })
                .border_1()
                .border_color(rgb(if checked {
                    theme::PRIMARY_LINE
                } else {
                    theme::BORDER
                }))
                .hover(|style| style.border_color(rgb(theme::PRIMARY_LINE)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    let mut next = filter;
                    match id {
                        "filter-parents" => next.show_parents = !next.show_parents,
                        "filter-partners" => next.show_partners = !next.show_partners,
                        "filter-family" => next.show_family = !next.show_family,
                        "filter-social" => next.show_social = !next.show_social,
                        "filter-work" => next.show_work = !next.show_work,
                        _ => next.show_other = !next.show_other,
                    }
                    this.set_filter(next, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(13.))
                        .rounded(px(4.))
                        .bg(if checked {
                            rgb(theme::PRIMARY)
                        } else {
                            rgb(theme::CARD)
                        })
                        .border_1()
                        .border_color(rgb(if checked { theme::PRIMARY } else { theme::BORDER }))
                        .child(if checked {
                            txt("✓", 9., 0xffffff, FontWeight::BOLD)
                        } else {
                            div()
                        }),
                )
                .child(txt(
                    label,
                    11.5,
                    if checked {
                        theme::PRIMARY_STRONG
                    } else {
                        theme::MUTED
                    },
                    FontWeight::MEDIUM,
                ));
            filter_chips.push(chip.into_any_element());
        }

        let list_area: AnyElement = if shown == 0 {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .flex_1()
                .px(px(24.))
                .text_center()
                .child(tag("没有匹配", theme::CHIP_BG, theme::MUTED))
                .child(txt("没有符合条件的人物", 13., theme::INK, FontWeight::SEMIBOLD))
                .child(muted(if self.search_query.is_empty() {
                    "试着新增一位人物，开始搭建你的关系图谱。"
                } else {
                    "试试更换关键词，或清空搜索框再看一看。"
                }))
                .into_any_element()
        } else {
            let mut list = div()
                .id("people-list")
                .flex()
                .flex_col()
                .gap(px(3.))
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .track_scroll(&self.people_scroll)
                .px(px(8.))
                .children(rows);
            if shown > limit {
                list = list.child(div().px(px(10.)).py(px(8.)).child(muted(format!(
                    "另有 {} 人未显示，请用搜索缩小范围。",
                    shown - limit
                ))));
            }
            list.into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LEFT_PANEL_WIDTH))
            .h_full()
            .bg(rgb(theme::PANEL))
            .border_r_1()
            .border_color(rgb(theme::BORDER))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .px(px(18.))
                    .pt(px(18.))
                    .pb(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(txt("人物", 15., theme::INK, FontWeight::BOLD))
                            .child(muted(if self.search_query.is_empty() {
                                format!("共 {total} 人 · 按姓名排序")
                            } else {
                                format!("找到 {shown} 人（共 {total} 人）")
                            })),
                    )
                    .child(tag(
                        format!("{shown}"),
                        theme::PRIMARY_SOFT,
                        theme::PRIMARY_STRONG,
                    )),
            )
            .child(list_area)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .gap(px(9.))
                    .px(px(14.))
                    .pt(px(12.))
                    .pb(px(14.))
                    .border_t_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(eyebrow("显示哪些关系"))
                            .when(self.filter.is_active(), |this| {
                                this.child(
                                    div()
                                        .id("filter-reset")
                                        .cursor_pointer()
                                        .rounded(px(6.))
                                        .px(px(5.))
                                        .hover(|style| style.bg(rgb(theme::CHIP_BG)))
                                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                            this.reset_filter(cx);
                                        }))
                                        .child(txt("全部显示", 11., theme::PRIMARY, FontWeight::SEMIBOLD)),
                                )
                            }),
                    )
                    .child(div().flex().flex_wrap().gap(px(6.)).children(filter_chips)),
            )
    }

    fn render_statusbar(&self, _cx: &mut Context<Self>) -> Div {
        let (state_color, state_text) = if self.worker_failed {
            (theme::DANGER, "本地存储连接异常")
        } else if self.has_pending_apply() {
            (theme::AMBER, "正在保存…")
        } else {
            (theme::PRIMARY, "已保存到本地")
        };
        let (people, facts) = self
            .library()
            .map(|library| {
                (
                    library.people.len(),
                    library.parent_facts.len() + library.partner_facts.len() + library.relation_facts.len(),
                )
            })
            .unwrap_or((0, 0));
        let path = self
            .library
            .as_ref()
            .map(|loaded| format!("{}  ·  {}", short_path(&loaded.path), loaded.title))
            .unwrap_or_default();
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .h(px(STATUSBAR_HEIGHT))
            .px(px(16.))
            .bg(rgb(theme::STATUS_BG))
            .border_t_1()
            .border_color(rgb(theme::BORDER_SOFT))
            .text_size(px(10.5))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(state_color)))
                    .child(txt(state_text, 10.5, theme::INK_SOFT, FontWeight::NORMAL))
                    .child(txt("·", 10.5, theme::FAINT, FontWeight::NORMAL))
                    .child(muted("修改在保存完成前不会写入资料库"))
                    .child(txt("·", 10.5, theme::FAINT, FontWeight::NORMAL))
                    .child(muted("Ctrl+F 搜索 · Ctrl+N 新增人物")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_none()
                    .gap(px(10.))
                    .child(txt(
                        format!("人物 {people} · 关系 {facts}"),
                        10.5,
                        theme::INK_SOFT,
                        FontWeight::MEDIUM,
                    ))
                    .child(txt("·", 10.5, theme::FAINT, FontWeight::NORMAL))
                    .child(muted(path)),
            )
    }

    fn render_toast(&self, _cx: &mut Context<Self>) -> Option<AnyElement> {
        let toast = self.toast.as_ref()?;
        let (bg, border, fg) = if toast.is_error {
            (theme::DANGER_SOFT, 0xead3cc, theme::DANGER)
        } else {
            (theme::SUCCESS_SOFT, theme::PRIMARY_LINE, theme::PRIMARY_STRONG)
        };
        let offset_right = if self.library.is_some() {
            RIGHT_PANEL_WIDTH + 18.0
        } else {
            24.0
        };
        let offset_bottom = if self.library.is_some() {
            STATUSBAR_HEIGHT + 54.0
        } else {
            62.0
        };
        Some(
            div()
                .id("toast")
                .absolute()
                .right(px(offset_right))
                .bottom(px(offset_bottom))
                .max_w(px(480.))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(13.))
                .py(px(9.))
                .rounded(px(11.))
                .bg(rgb(bg))
                .border_1()
                .border_color(rgb(border))
                .child(txt(toast.message.clone(), 12., fg, FontWeight::MEDIUM))
                .into_any_element(),
        )
    }
}

fn info_line(label: &'static str, value: String) -> Div {
    let empty = value.trim().is_empty();
    div()
        .flex()
        .items_start()
        .gap(px(10.))
        .child(
            div()
                .w(px(54.))
                .flex_none()
                .child(txt(label, 11.5, theme::MUTED, FontWeight::NORMAL)),
        )
        .child(div().flex_1().min_w(px(0.)).child(txt(
            if empty { "未填写".to_owned() } else { value },
            12.5,
            if empty { theme::FAINT } else { theme::INK },
            FontWeight::NORMAL,
        )))
}

fn group_heading(title: &'static str, count: usize) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(txt(title, 11.5, theme::INK_SOFT, FontWeight::SEMIBOLD))
        .child(tag(format!("{count}"), theme::CHIP_BG, theme::MUTED))
}

fn right_shell(header: Div, body: Div, scroll: &ScrollHandle) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .child(header)
        .child(
            div()
                .id("right-panel-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .track_scroll(scroll)
                .child(div().flex().flex_col().gap(px(16.)).p(px(20.)).child(body)),
        )
}

fn detail_header(title: &'static str, subtitle: &'static str, actions: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .h(px(54.))
        .px(px(20.))
        .border_b_1()
        .border_color(rgb(theme::BORDER_SOFT))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.))
                .gap(px(1.))
                .child(eyebrow(subtitle))
                .child(txt(title, 14., theme::INK, FontWeight::SEMIBOLD)),
        )
        .child(actions)
}

impl RelGraphApp {
    fn render_right_panel(&self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(loaded) = &self.library else {
            return div();
        };
        let inner = if self.form.is_some() {
            self.render_form_panel(cx)
        } else {
            match self.selection {
                Selection::Person(id) => match loaded.library.person(id) {
                    Some(person) => self.render_person_detail(person, &loaded.library, cx),
                    None => self.render_right_empty(&loaded.library, cx),
                },
                Selection::Edge(edge) => self.render_edge_detail(edge, &loaded.library, cx),
                Selection::None => self.render_right_empty(&loaded.library, cx),
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(RIGHT_PANEL_WIDTH))
            .h_full()
            .bg(rgb(theme::PANEL))
            .border_l_1()
            .border_color(rgb(theme::BORDER))
            .child(inner)
    }

    fn render_right_empty(&self, library: &Library, _cx: &mut Context<Self>) -> Div {
        let header = detail_header("详情面板", "未选择", div());
        let facts = library.parent_facts.len() + library.partner_facts.len() + library.relation_facts.len();
        let stat = |label: &'static str, value: usize| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap(px(2.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(rgb(theme::PANEL))
                .border_1()
                .border_color(rgb(theme::BORDER_SOFT))
                .child(txt(
                    format!("{value}"),
                    18.,
                    theme::PRIMARY_STRONG,
                    FontWeight::BOLD,
                ))
                .child(txt(label, 10.5, theme::MUTED, FontWeight::NORMAL))
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(9.))
                    .pt(px(18.))
                    .text_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(56.))
                            .rounded(px(18.))
                            .bg(rgb(theme::PRIMARY_SOFT))
                            .child(txt("◯", 24., theme::PRIMARY, FontWeight::NORMAL)),
                    )
                    .child(txt("选择一个人物或关系", 15., theme::INK, FontWeight::SEMIBOLD))
                    .child(
                        div()
                            .max_w(px(260.))
                            .child(muted("从左侧列表或图谱中点选，即可在这里查看、编辑详细资料。")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(stat("人物", library.people.len()))
                    .child(stat("关系事实", facts))
                    .child(stat(
                        "已固定位置",
                        library
                            .pins
                            .values()
                            .filter(|pin| pin.layout == self.layout_kind)
                            .count(),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .p(px(14.))
                    .rounded(px(12.))
                    .bg(rgb(theme::CARD))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .child(eyebrow("操作提示"))
                    .child(muted("· 点击人物节点或列表项查看档案；点击连线查看关系事实。"))
                    .child(muted("· 拖动节点可固定位置；拖动空白处平移，滚轮缩放。"))
                    .child(muted("· 顶栏的搜索支持姓名与别名；Ctrl+F 可直接定位搜索框。"))
                    .child(muted("· 右上角可切换布局、放大缩小、适配视图或重新布局。")),
            );
        right_shell(header, body, &self.right_scroll)
    }

    fn linked_person_row(
        person: &relgraph_core::Person,
        detail: String,
        fact: Option<EdgeRef>,
        key: String,
        cx: &mut Context<Self>,
    ) -> Div {
        let person_id = person.id;
        let palette = theme::avatar_palette(person_id);
        let left = div()
            .id(SharedString::from(format!("link-{key}")))
            .flex()
            .items_center()
            .gap(px(9.))
            .flex_1()
            .min_w(px(0.))
            .cursor_pointer()
            .rounded(px(8.))
            .py(px(3.))
            .hover(|style| style.bg(rgb(theme::CHIP_BG)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                let _ = this.request(ProtectedAction::SelectPerson(person_id), window, cx);
            }))
            .child(avatar(&initial_of(&person.name), palette, 28.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(div().truncate().child(txt(
                        person.name.clone(),
                        12.5,
                        theme::INK,
                        FontWeight::SEMIBOLD,
                    )))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(10.5))
                            .text_color(rgb(theme::MUTED))
                            .child(detail),
                    ),
            );
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(10.))
            .bg(rgb(theme::CARD))
            .border_1()
            .border_color(rgb(theme::BORDER_SOFT))
            .child(left);
        if let Some(edge) = fact {
            row = row.child(
                ghost_button(SharedString::from(format!("edit-link-{}", edge.id)), "编辑")
                    .small()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        let _ = this.request(ProtectedAction::BeginEditFact(edge), window, cx);
                    })),
            );
        }
        row
    }

    fn render_person_detail(
        &self,
        person: &relgraph_core::Person,
        library: &Library,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = person.id;
        let header = detail_header(
            "人物详情",
            "人物档案",
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(
                    outline_button("detail-edit-person", "编辑", cx)
                        .small()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            let _ = this.request(ProtectedAction::BeginEditPerson(id), window, cx);
                        })),
                )
                .child(
                    ghost_button("detail-delete-person", "删除")
                        .small()
                        .text_color(rgb(theme::DANGER))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.ask_delete_person(id, window, cx);
                        })),
                ),
        );

        let palette = theme::avatar_palette(id);
        let alias_text = if person.aliases.is_empty() {
            "未填写别名".to_owned()
        } else {
            format!("别名：{}", person.aliases.join("、"))
        };
        let hero = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(16.))
            .rounded(px(16.))
            .bg(rgb(theme::CARD))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(13.))
                    .child(avatar(&initial_of(&person.name), palette, 54.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .line_height(relative(1.2))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(theme::INK))
                                    .child(person.name.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap(px(6.))
                                    .child(tag(
                                        person.gender.label_zh(),
                                        theme::PRIMARY_SOFT,
                                        theme::PRIMARY_STRONG,
                                    ))
                                    .child(tag(
                                        person.life_status.label_zh(),
                                        theme::CHIP_BG,
                                        theme::INK_SOFT,
                                    ))
                                    .child(tag(
                                        if person.life_status == relgraph_core::LifeStatus::Deceased {
                                            "已故"
                                        } else {
                                            "人物"
                                        },
                                        theme::CHIP_BG,
                                        theme::MUTED,
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(rgb(if person.aliases.is_empty() {
                        theme::FAINT
                    } else {
                        theme::INK_SOFT
                    }))
                    .child(alias_text),
            );

        let about = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(section_heading("生平与备注"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(14.))
                    .rounded(px(13.))
                    .bg(rgb(theme::CARD))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .child(info_line(
                        "出生",
                        person.birth_date.map(|date| date.to_string()).unwrap_or_default(),
                    ))
                    .child(info_line(
                        "去世",
                        person.death_date.map(|date| date.to_string()).unwrap_or_default(),
                    ))
                    .child(info_line("备注", person.notes.clone())),
            );

        let mut sections: Vec<Div> = Vec::new();
        let add_section = |title: &'static str, rows: Vec<Div>, sections: &mut Vec<Div>| {
            if !rows.is_empty() {
                sections.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .child(group_heading(title, rows.len()))
                        .children(rows),
                );
            }
        };

        let mut parents: Vec<&relgraph_core::ParentFact> = library
            .parent_facts
            .values()
            .filter(|fact| fact.child == id)
            .collect();
        parents.sort_by_key(|fact| fact.parent);
        let parent_rows: Vec<Div> = parents
            .iter()
            .filter_map(|fact| {
                let parent = library.person(fact.parent)?;
                let detail = if fact.note.trim().is_empty() {
                    fact.nature.label_zh().to_owned()
                } else {
                    format!("{} · {}", fact.nature.label_zh(), fact.note.trim())
                };
                Some(Self::linked_person_row(
                    parent,
                    detail,
                    Some(EdgeRef {
                        kind: EdgeKind::Parent,
                        id: fact.id,
                    }),
                    format!("parent-{}", fact.id),
                    cx,
                ))
            })
            .collect();
        add_section("父母", parent_rows, &mut sections);

        let mut children: Vec<&relgraph_core::ParentFact> = library
            .parent_facts
            .values()
            .filter(|fact| fact.parent == id)
            .collect();
        children.sort_by_key(|fact| fact.child);
        let child_rows: Vec<Div> = children
            .iter()
            .filter_map(|fact| {
                let child = library.person(fact.child)?;
                let detail = if fact.note.trim().is_empty() {
                    fact.nature.label_zh().to_owned()
                } else {
                    format!("{} · {}", fact.nature.label_zh(), fact.note.trim())
                };
                Some(Self::linked_person_row(
                    child,
                    detail,
                    Some(EdgeRef {
                        kind: EdgeKind::Parent,
                        id: fact.id,
                    }),
                    format!("child-{}", fact.id),
                    cx,
                ))
            })
            .collect();
        add_section("子女", child_rows, &mut sections);

        let sibling_rows: Vec<Div> = library
            .siblings_of(id)
            .iter()
            .filter_map(|sibling| {
                let person = library.person(sibling.person)?;
                let shared: Vec<String> = sibling
                    .shared_parents
                    .iter()
                    .filter_map(|parent| library.person(*parent).map(|p| p.name.clone()))
                    .collect();
                let detail = if shared.is_empty() {
                    "由共同父母推导".to_owned()
                } else {
                    format!("共同父母：{}", shared.join("、"))
                };
                Some(Self::linked_person_row(
                    person,
                    detail,
                    None,
                    format!("sibling-{}", person.id),
                    cx,
                ))
            })
            .collect();
        add_section("兄弟姐妹（推导）", sibling_rows, &mut sections);

        let mut partners: Vec<&relgraph_core::PartnerFact> = library
            .partner_facts
            .values()
            .filter(|fact| fact.a == id || fact.b == id)
            .collect();
        partners.sort_by_key(|fact| fact.id);
        let partner_rows: Vec<Div> = partners
            .iter()
            .filter_map(|fact| {
                let other = if fact.a == id { fact.b } else { fact.a };
                let person = library.person(other)?;
                let period = period_text(&fact.period);
                let detail = format!(
                    "{} · {} · {}",
                    fact.nature.label_zh(),
                    fact.status.label_zh(),
                    period
                );
                Some(Self::linked_person_row(
                    person,
                    detail,
                    Some(EdgeRef {
                        kind: EdgeKind::Partner,
                        id: fact.id,
                    }),
                    format!("partner-{}", fact.id),
                    cx,
                ))
            })
            .collect();
        add_section("伴侣", partner_rows, &mut sections);

        let mut relations: Vec<&relgraph_core::RelationFact> = library
            .relation_facts
            .values()
            .filter(|fact| fact.from == id || fact.to == id)
            .collect();
        relations.sort_by_key(|fact| fact.id);
        let relation_rows: Vec<Div> = relations
            .iter()
            .map(|fact| {
                let other_id = if fact.from == id { fact.to } else { fact.from };
                let other_name = library
                    .person(other_id)
                    .map(|person| person.name.clone())
                    .unwrap_or_else(|| "未知人物".to_owned());
                let arrow = if fact.direction == RelationDirection::Directed {
                    if fact.from == id { "→" } else { "←" }
                } else {
                    "—"
                };
                let edge = EdgeRef {
                    kind: EdgeKind::Relation(fact.category),
                    id: fact.id,
                };
                let period = period_text(&fact.period);
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(10.))
                    .bg(rgb(theme::CARD))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .child(
                        div()
                            .id(SharedString::from(format!("relation-row-{}", fact.id)))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .flex_1()
                            .min_w(px(0.))
                            .py(px(4.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(theme::CHIP_BG)))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                let _ = this.request(ProtectedAction::SelectEdge(edge), window, cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(28.))
                                    .rounded(px(9.))
                                    .bg(rgb(theme::CHIP_BG))
                                    .child(txt(
                                        match fact.category {
                                            RelationCategory::Family => "亲",
                                            RelationCategory::Social => "友",
                                            RelationCategory::Work => "工",
                                            RelationCategory::Other => "其",
                                        },
                                        11.5,
                                        theme::INK_SOFT,
                                        FontWeight::SEMIBOLD,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(div().truncate().child(txt(
                                        format!("{} {arrow} {}", fact.label, other_name),
                                        12.5,
                                        theme::INK,
                                        FontWeight::SEMIBOLD,
                                    )))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(10.5))
                                            .text_color(rgb(theme::MUTED))
                                            .child(format!(
                                                "{} · {} · {}",
                                                fact.category.label_zh(),
                                                fact.direction.label_zh(),
                                                period
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        ghost_button(SharedString::from(format!("edit-link-{}", edge.id)), "编辑")
                            .small()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                let _ = this.request(ProtectedAction::BeginEditFact(edge), window, cx);
                            })),
                    )
            })
            .collect();
        add_section("其他关系", relation_rows, &mut sections);
        let quick_circle = |glyph: &'static str, fg: u32, soft: u32| {
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(40.))
                .rounded_full()
                .bg(rgb(soft))
                .border_1()
                .border_dashed()
                .border_color(rgb(fg))
                .child(txt(glyph, 18., fg, FontWeight::MEDIUM))
        };
        let recorded_parents: std::collections::BTreeSet<PersonId> =
            parents.iter().map(|fact| fact.parent).collect();
        let sole_parent = (recorded_parents.len() == 1)
            .then(|| *recorded_parents.iter().next().expect("one recorded parent"));
        let quick_card = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(txt(
                        format!("添加与「{}」的关系", person.name),
                        12.5,
                        theme::INK,
                        FontWeight::SEMIBOLD,
                    ))
                    .child(txt("点＋可直接新建人物", 10., theme::MUTED, FontWeight::NORMAL)),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(202.))
                    .rounded(px(16.))
                    .bg(rgb(theme::CARD))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    // Light relationship guides, mirrored from the quick-add sketch.
                    .child(
                        div()
                            .absolute()
                            .left(px(159.))
                            .top(px(60.))
                            .w(px(2.))
                            .h(px(6.))
                            .bg(rgb(theme::PRIMARY_LINE)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(72.))
                            .top(px(88.))
                            .w(px(64.))
                            .h(px(2.))
                            .bg(rgb(theme::PRIMARY_LINE)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(159.))
                            .top(px(132.))
                            .w(px(2.))
                            .h(px(10.))
                            .bg(rgb(theme::PRIMARY_LINE)),
                    )
                    .child(
                        div()
                            .id("quick-add-parent")
                            .debug_selector(|| "hit-quick-add-parent".into())
                            .role(gpui_kit::Role::Button)
                            .aria_label("添加父母并新建人物")
                            .absolute()
                            .left(px(126.))
                            .top(px(0.))
                            .w(px(68.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(3.))
                            .pt(px(2.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.quick_add_parent(id, window, cx);
                            }))
                            .child(quick_circle("＋", theme::AMBER, 0xf4ead9))
                            .child(txt("父母", 11., theme::AMBER, FontWeight::SEMIBOLD)),
                    )
                    .child(
                        div()
                            .id("quick-add-partner")
                            .debug_selector(|| "hit-quick-add-partner".into())
                            .role(gpui_kit::Role::Button)
                            .aria_label("添加伴侣并新建人物")
                            .absolute()
                            .left(px(8.))
                            .top(px(68.))
                            .w(px(86.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(3.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.quick_add_partner(id, window, cx);
                            }))
                            .child(quick_circle("＋", theme::CLAY, theme::CLAY_SOFT))
                            .child(txt("伴侣", 11., theme::CLAY, FontWeight::SEMIBOLD)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(112.))
                            .top(px(64.))
                            .w(px(96.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                div()
                                    .rounded_full()
                                    .p(px(3.))
                                    .bg(rgb(theme::PRIMARY_SOFT))
                                    .border_1()
                                    .border_color(rgb(theme::PRIMARY_LINE))
                                    .child(avatar(&initial_of(&person.name), palette, 42.)),
                            )
                            .child(div().max_w(px(92.)).truncate().child(txt(
                                &person.name,
                                11.5,
                                theme::INK,
                                FontWeight::SEMIBOLD,
                            ))),
                    )
                    .child(
                        div()
                            .id("quick-add-child")
                            .debug_selector(|| "hit-quick-add-child".into())
                            .role(gpui_kit::Role::Button)
                            .aria_label("添加子女并新建人物")
                            .absolute()
                            .left(px(126.))
                            .top(px(140.))
                            .w(px(68.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(3.))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.quick_add_child(id, window, cx);
                            }))
                            .child(quick_circle("＋", theme::PRIMARY, theme::PRIMARY_SOFT))
                            .child(txt("子女", 11., theme::PRIMARY, FontWeight::SEMIBOLD)),
                    ),
            )
            .child({
                let mut footer = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .child(
                        ghost_button("quick-add-relation", "＋ 其他关系")
                            .small()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.quick_add_relation(id, window, cx);
                            })),
                    );
                if let Some(existing_parent) = sole_parent {
                    footer = footer.child(
                        ghost_button("quick-complete-parent", "＋ 补全另一位家长")
                            .small()
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.complete_second_parent(id, existing_parent, window, cx);
                            })),
                    );
                }
                footer
            });
        let relations_block = div().flex().flex_col().gap(px(10.)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_heading("家庭与社会关系"))
                .child(txt(
                    "点击条目可在图中定位",
                    10.5,
                    theme::FAINT,
                    FontWeight::NORMAL,
                )),
        );
        let relations_block = if sections.is_empty() {
            relations_block.child(
                div()
                    .p(px(14.))
                    .rounded(px(12.))
                    .bg(rgb(theme::CARD))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .child(muted("还没有为这位人物记录关系。可以从上面的快捷入口开始。")),
            )
        } else {
            relations_block.children(sections)
        };

        let body = div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(hero)
            .child(quick_card)
            .child(about)
            .child(relations_block);
        right_shell(header, body, &self.right_scroll)
    }

    fn render_edge_detail(&self, edge: EdgeRef, library: &Library, cx: &mut Context<Self>) -> Div {
        let exists = match edge.kind {
            EdgeKind::Parent => library.parent_facts.contains_key(&edge.id),
            EdgeKind::Partner => library.partner_facts.contains_key(&edge.id),
            EdgeKind::Relation(_) => library.relation_facts.contains_key(&edge.id),
        };
        if !exists {
            let header = detail_header("关系详情", "关系记录", div());
            let body = div().child(muted("这条关系记录已不存在，请重新选择。"));
            return right_shell(header, body, &self.right_scroll);
        }
        let header = detail_header(
            "关系详情",
            "关系记录",
            div()
                .flex()
                .items_center()
                .gap(px(2.))
                .child(
                    outline_button("detail-edit-fact", "编辑", cx)
                        .small()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            let _ = this.request(ProtectedAction::BeginEditFact(edge), window, cx);
                        })),
                )
                .child(
                    ghost_button("detail-delete-fact", "删除")
                        .small()
                        .text_color(rgb(theme::DANGER))
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.ask_delete_fact(edge, window, cx);
                        })),
                ),
        );

        let mut blocks: Vec<Div> = Vec::new();
        match edge.kind {
            EdgeKind::Parent => {
                let Some(fact) = library.parent_facts.get(&edge.id) else {
                    return div();
                };
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .p(px(16.))
                        .rounded(px(16.))
                        .bg(rgb(theme::CARD))
                        .border_1()
                        .border_color(rgb(theme::BORDER))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(tag("亲子", theme::PRIMARY_SOFT, theme::PRIMARY_STRONG))
                                .child(tag(fact.nature.label_zh(), theme::CHIP_BG, theme::INK_SOFT))
                                .child(tag("有向", theme::CHIP_BG, theme::MUTED)),
                        )
                        .child(txt("父母 → 子女", 20., theme::INK, FontWeight::BOLD))
                        .child(muted("亲子关系构成家族层级的骨架；图谱会阻止形成亲子环。")),
                );
                let endpoints = match (library.person(fact.parent), library.person(fact.child)) {
                    (Some(parent), Some(child)) => div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(Self::linked_person_row(
                            parent,
                            format!("父母 · {}", fact.nature.label_zh()),
                            None,
                            format!("endpoint-from-{}", fact.id),
                            cx,
                        ))
                        .child(div().flex().justify_center().child(txt(
                            "↓",
                            13.,
                            theme::PARENT_EDGE,
                            FontWeight::SEMIBOLD,
                        )))
                        .child(Self::linked_person_row(
                            child,
                            "子女".to_owned(),
                            None,
                            format!("endpoint-to-{}", fact.id),
                            cx,
                        )),
                    _ => div().child(muted("关系端点的人物已不存在。")),
                };
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(section_heading("关系双方"))
                        .child(endpoints),
                );
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(9.))
                        .child(section_heading("事实备注"))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .p(px(14.))
                                .rounded(px(13.))
                                .bg(rgb(theme::CARD))
                                .border_1()
                                .border_color(rgb(theme::BORDER_SOFT))
                                .child(info_line("性质", fact.nature.label_zh().to_owned()))
                                .child(info_line("备注", fact.note.clone())),
                        ),
                );
            }
            EdgeKind::Partner => {
                let Some(fact) = library.partner_facts.get(&edge.id) else {
                    return div();
                };
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .p(px(16.))
                        .rounded(px(16.))
                        .bg(rgb(theme::CARD))
                        .border_1()
                        .border_color(rgb(theme::BORDER))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(tag("伴侣", theme::CLAY_SOFT, theme::CLAY))
                                .child(tag(fact.status.label_zh(), theme::CHIP_BG, theme::INK_SOFT))
                                .child(tag("无向", theme::CHIP_BG, theme::MUTED)),
                        )
                        .child(txt(fact.nature.label_zh(), 20., theme::INK, FontWeight::BOLD))
                        .child(muted(format!(
                            "{} · {}",
                            fact.status.label_zh(),
                            period_text(&fact.period)
                        ))),
                );
                let endpoints = match (library.person(fact.a), library.person(fact.b)) {
                    (Some(a), Some(b)) => div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(Self::linked_person_row(
                            a,
                            "伴侣 · 一方".to_owned(),
                            None,
                            format!("endpoint-from-{}", fact.id),
                            cx,
                        ))
                        .child(Self::linked_person_row(
                            b,
                            "伴侣 · 另一方".to_owned(),
                            None,
                            format!("endpoint-to-{}", fact.id),
                            cx,
                        )),
                    _ => div().child(muted("关系端点的人物已不存在。")),
                };
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(section_heading("伴侣双方"))
                        .child(endpoints),
                );
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(9.))
                        .child(section_heading("关系详情"))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .p(px(14.))
                                .rounded(px(13.))
                                .bg(rgb(theme::CARD))
                                .border_1()
                                .border_color(rgb(theme::BORDER_SOFT))
                                .child(info_line("性质", fact.nature.label_zh().to_owned()))
                                .child(info_line("状态", fact.status.label_zh().to_owned()))
                                .child(info_line("时间", period_text(&fact.period)))
                                .child(info_line("备注", fact.note.clone())),
                        ),
                );
            }
            EdgeKind::Relation(_) => {
                let Some(fact) = library.relation_facts.get(&edge.id) else {
                    return div();
                };
                let (mark, accent_bg) = match fact.category {
                    RelationCategory::Family => ("亲", 0xefe4d8),
                    RelationCategory::Social => ("友", 0xf0e9d9),
                    RelationCategory::Work => ("工", 0xe9e8f2),
                    RelationCategory::Other => ("其", 0xebe8e4),
                };
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .p(px(16.))
                        .rounded(px(16.))
                        .bg(rgb(theme::CARD))
                        .border_1()
                        .border_color(rgb(theme::BORDER))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(tag(fact.category.label_zh(), accent_bg, theme::INK_SOFT))
                                .child(tag(fact.direction.label_zh(), theme::CHIP_BG, theme::INK_SOFT)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(9.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(38.))
                                        .rounded(px(11.))
                                        .bg(rgb(accent_bg))
                                        .child(txt(mark, 16., theme::INK_SOFT, FontWeight::BOLD)),
                                )
                                .child(txt(fact.label.clone(), 20., theme::INK, FontWeight::BOLD)),
                        )
                        .child(muted(format!(
                            "{} · {}",
                            fact.category.label_zh(),
                            period_text(&fact.period)
                        ))),
                );
                let endpoints = match (library.person(fact.from), library.person(fact.to)) {
                    (Some(from), Some(to)) => div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(Self::linked_person_row(
                            from,
                            "起点".to_owned(),
                            None,
                            format!("endpoint-from-{}", fact.id),
                            cx,
                        ))
                        .child(div().flex().justify_center().child(txt(
                            if fact.direction == RelationDirection::Directed {
                                "↓"
                            } else {
                                "↕"
                            },
                            12.,
                            theme::VIOLET,
                            FontWeight::SEMIBOLD,
                        )))
                        .child(Self::linked_person_row(
                            to,
                            if fact.direction == RelationDirection::Directed {
                                "终点".to_owned()
                            } else {
                                "另一端（无向）".to_owned()
                            },
                            None,
                            format!("endpoint-to-{}", fact.id),
                            cx,
                        )),
                    _ => div().child(muted("关系端点的人物已不存在。")),
                };
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .child(section_heading("关系两端"))
                        .child(endpoints),
                );
                blocks.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(9.))
                        .child(section_heading("关系详情"))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .p(px(14.))
                                .rounded(px(13.))
                                .bg(rgb(theme::CARD))
                                .border_1()
                                .border_color(rgb(theme::BORDER_SOFT))
                                .child(info_line("标签", fact.label.clone()))
                                .child(info_line("类别", fact.category.label_zh().to_owned()))
                                .child(info_line("方向", fact.direction.label_zh().to_owned()))
                                .child(info_line("时间", period_text(&fact.period)))
                                .child(info_line("备注", fact.note.clone())),
                        ),
                );
            }
        }
        let body = div().flex().flex_col().gap(px(18.)).children(blocks);
        right_shell(header, body, &self.right_scroll)
    }
}

fn welcome_feature(index: &'static str, title: &'static str, description: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(txt(index, 10., theme::PRIMARY, FontWeight::BOLD))
        .child(txt(title, 12.5, theme::INK, FontWeight::SEMIBOLD))
        .child(txt(description, 11.5, theme::MUTED, FontWeight::NORMAL))
}

fn graph_text_width(content: &str, font_size: f32) -> f32 {
    content
        .chars()
        .map(|ch| {
            if ch.is_ascii() {
                font_size * 0.62
            } else {
                font_size
            }
        })
        .sum()
}

fn graph_label_bounds(
    person: &relgraph_core::Person,
    sx: f32,
    radius: f32,
    sy: f32,
    name_size: f32,
    show_meta: bool,
) -> (f32, f32, f32, f32) {
    let meta = format!("{} · {}", person.gender.label_zh(), person_lifespan(person));
    let name_width = graph_text_width(&person.name, name_size) + 12.0;
    let meta_width = if show_meta {
        graph_text_width(&meta, 10.0) + 10.0
    } else {
        0.0
    };
    let width = name_width.max(meta_width).clamp(30.0, 176.0);
    let height = if show_meta { 37.0 } else { 20.0 };
    (sx - width * 0.5, sy + radius + 3.0, width, height)
}

fn graph_label_boxes_overlap(
    (ax, ay, aw, ah): (f32, f32, f32, f32),
    (bx, by, bw, bh): (f32, f32, f32, f32),
) -> bool {
    const GAP: f32 = 2.0;
    ax < bx + bw + GAP && bx < ax + aw + GAP && ay < by + bh + GAP && by < ay + ah + GAP
}

fn graph_legend_swatch(kind: EdgeKind, color: u32) -> Div {
    let bar = |width: f32, height: f32| div().w(px(width)).h(px(height)).rounded_full().bg(rgb(color));
    match kind {
        EdgeKind::Parent => div()
            .w(px(17.))
            .h(px(8.))
            .flex()
            .items_center()
            .child(bar(17., 2.)),
        EdgeKind::Partner => div()
            .w(px(17.))
            .h(px(8.))
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.4))
            .child(bar(17., 1.5))
            .child(bar(17., 1.5)),
        EdgeKind::Relation(category) => {
            let widths: &[f32] = match category {
                RelationCategory::Family => &[5.0, 5.0, 5.0],
                RelationCategory::Social => &[2.6, 2.6, 2.6, 2.6, 2.6],
                RelationCategory::Work => &[6.5, 2.0, 6.5],
                RelationCategory::Other => &[3.5, 3.5, 3.5, 3.5],
            };
            div()
                .w(px(17.))
                .h(px(8.))
                .flex()
                .items_center()
                .gap(px(1.))
                .children(widths.iter().map(|width| bar(*width, 1.7)))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn graph_person_label(
    person: &relgraph_core::Person,
    is_selected: bool,
    is_hovered: bool,
    family_tree: bool,
    alpha: f32,
    show_meta: bool,
    sx: f32,
    sy: f32,
    radius: f32,
    name_size: f32,
) -> Div {
    let id = person.id;
    let name_bg = if is_selected || is_hovered {
        0.96
    } else if family_tree {
        0.86
    } else {
        0.84
    };
    let meta_bg = if is_selected || is_hovered {
        0.90
    } else if family_tree {
        0.78
    } else {
        0.82
    };
    let name_color = if is_selected {
        theme::PRIMARY_STRONG
    } else {
        theme::INK
    };
    let mut label = div()
        .debug_selector(move || format!("graph-name-{id}"))
        .absolute()
        .left(px(sx - 86.0))
        .top(px(sy + radius + 4.0))
        .w(px(172.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(1.))
        .opacity(alpha)
        .child(
            div()
                .px(px(6.))
                .py(px(1.))
                .rounded(px(6.))
                .bg(rgb(theme::CARD).opacity(name_bg))
                .child(txt(
                    person.name.clone(),
                    name_size,
                    name_color,
                    if is_selected {
                        FontWeight::BOLD
                    } else {
                        FontWeight::SEMIBOLD
                    },
                )),
        );
    if show_meta {
        label = label.child(
            div()
                .px(px(5.))
                .py(px(1.))
                .rounded(px(5.))
                .bg(rgb(theme::CARD).opacity(meta_bg))
                .child(txt(
                    format!("{} · {}", person.gender.label_zh(), person_lifespan(person)),
                    10.0,
                    theme::MUTED,
                    FontWeight::NORMAL,
                )),
        );
    }
    label
}

impl RelGraphApp {
    fn render_graph(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(library) = self.library() else {
            return div().into_any_element();
        };
        let projection = self.projection();
        let geometry = self.geometry();
        let viewport = self.viewport;
        let scale = viewport.scale as f32;
        let family_tree = self.layout_kind == LayoutKind::Family;
        let graph_width = self.graph_size.width as f32;
        let graph_height = self.graph_size.height as f32;
        let layout_pending = self.in_flight_layout.is_some();

        let paint_data = GraphPaintData {
            geometry: geometry.clone(),
            viewport,
            layout_kind: self.layout_kind,
            selection: self.selection,
            hover: self.hover,
            layout_pending,
        };
        let canvas_element = canvas(
            move |_bounds, _window, _cx| paint_data,
            move |bounds, data, window, cx| {
                super::paint::paint_graph(bounds, &data, window, cx);
            },
        )
        .size_full();

        let mut graph = div()
            .id("graph-canvas")
            .relative()
            .flex()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_hidden()
            .bg(rgb(theme::PAPER))
            .track_focus(&self.graph_focus)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_graph_mouse_down))
            .on_scroll(cx.listener(Self::on_graph_scroll))
            .child(canvas_element);

        let selected_node = match self.selection {
            Selection::Person(id) => Some(id),
            _ => None,
        };
        let selected_edge = match self.selection {
            Selection::Edge(edge) => Some(edge),
            _ => None,
        };
        let neighbors: BTreeSet<PersonId> = selected_node
            .map(|selected| {
                projection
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
        let selected_edge_endpoints = selected_edge
            .and_then(|edge| geometry.find_edge(edge))
            .map(|edge| (edge.from, edge.to));

        // Node initials and captions are real UI text laid over the hand-painted
        // canvas. Plain overlay divs do not take mouse events away from the graph.
        for node in &geometry.nodes {
            let screen = viewport.world_to_screen(node.center);
            if screen.x < -180.0
                || screen.y < -130.0
                || screen.x > f64::from(graph_width) + 180.0
                || screen.y > f64::from(graph_height) + 130.0
            {
                continue;
            }
            let Some(person) = library.people.get(&node.id) else {
                continue;
            };
            let is_selected = selected_node == Some(node.id);
            let is_neighbor = neighbors.contains(&node.id);
            let dim = match self.selection {
                Selection::Person(_) => !is_selected && !is_neighbor,
                Selection::Edge(_) => {
                    selected_edge_endpoints.is_some_and(|(from, to)| node.id != from && node.id != to)
                }
                Selection::None => false,
            };
            let alpha = if dim { 0.32 } else { 1.0 };
            let mut radius = (node.radius * viewport.scale).max(3.5) as f32;
            if is_selected {
                radius *= 1.08;
            }
            let sx = screen.x as f32;
            let sy = screen.y as f32;
            if radius >= 8.6 {
                let initial_size = (radius * 0.82).clamp(10.5, 19.0);
                graph = graph.child(
                    div()
                        .absolute()
                        .left(px(sx - radius))
                        .top(px(sy - radius))
                        .w(px(radius * 2.0))
                        .h(px(radius * 2.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(alpha)
                        .child(txt(
                            initial_of(&person.name),
                            initial_size,
                            if is_selected {
                                0xffffff
                            } else {
                                theme::PRIMARY_STRONG
                            },
                            FontWeight::SEMIBOLD,
                        )),
                );
            }
        }

        // Names sit above every painted node. Required labels (selection,
        // hover, neighbors, selected-edge endpoints) go first; other labels
        // are placed greedily only when they do not collide, so the compact
        // network stays readable instead of hiding all names at overview.
        let mut placed_labels: Vec<(f32, f32, f32, f32)> = Vec::new();
        for required_pass in [true, false] {
            for node in &geometry.nodes {
                let screen = viewport.world_to_screen(node.center);
                if screen.x < -180.0
                    || screen.y < -130.0
                    || screen.x > f64::from(graph_width) + 180.0
                    || screen.y > f64::from(graph_height) + 130.0
                {
                    continue;
                }
                let Some(person) = library.people.get(&node.id) else {
                    continue;
                };
                let is_selected = selected_node == Some(node.id);
                let is_hovered = matches!(self.hover, Some(HitTarget::Node(id)) if id == node.id);
                let is_neighbor = neighbors.contains(&node.id);
                let required = is_selected
                    || is_hovered
                    || is_neighbor
                    || selected_edge_endpoints.is_some_and(|(from, to)| node.id == from || node.id == to);
                if required != required_pass {
                    continue;
                }
                let name_allowed = required || if family_tree { scale >= 0.55 } else { scale >= 0.40 };
                if !name_allowed {
                    continue;
                }
                let dim = match self.selection {
                    Selection::Person(_) => !is_selected && !is_neighbor,
                    Selection::Edge(_) => {
                        selected_edge_endpoints.is_some_and(|(from, to)| node.id != from && node.id != to)
                    }
                    Selection::None => false,
                };
                if dim && !required {
                    continue;
                }
                let alpha = if dim { 0.32 } else { 1.0 };
                let mut radius = (node.radius * viewport.scale).max(3.5) as f32;
                if is_selected {
                    radius *= 1.08;
                }
                let sx = screen.x as f32;
                let sy = screen.y as f32;
                let name_size = if is_selected { 13.5 } else { 12.5 };
                let show_meta = (is_selected || is_hovered)
                    || (radius >= 11.0 && scale >= if family_tree { 0.78 } else { 1.20 });
                let bounds = graph_label_bounds(person, sx, radius, sy, name_size, show_meta);
                if !required
                    && placed_labels
                        .iter()
                        .any(|placed| graph_label_boxes_overlap(*placed, bounds))
                {
                    continue;
                }
                placed_labels.push(bounds);
                graph = graph.child(graph_person_label(
                    person,
                    is_selected,
                    is_hovered,
                    family_tree,
                    alpha,
                    show_meta,
                    sx,
                    sy,
                    radius,
                    name_size,
                ));
            }
        }

        for edge in &geometry.edges {
            let edge_ref = edge.edge_ref();
            let is_selected = selected_edge == Some(edge_ref);
            let is_hovered = matches!(self.hover, Some(HitTarget::Edge(hover)) if hover == edge_ref);
            let incident = selected_node.is_some_and(|selected| edge.from == selected || edge.to == selected);
            let dim = match self.selection {
                Selection::Person(_) => !incident,
                Selection::Edge(_) => !is_selected,
                Selection::None => false,
            };
            if dim && !is_hovered {
                continue;
            }
            // Family-tree generations stay clean by default: repeated
            // “亲子/婚姻” pills appear only while hovered or selected. Other
            // relation labels remain visible as before.
            let quiet_family_edge = family_tree && matches!(edge.kind, EdgeKind::Parent | EdgeKind::Partner);
            // The relationship network keeps the overview quiet: generic
            // facts are labeled on hover/selection (details stay in the side
            // panel). The family tree keeps its existing label threshold.
            let show_label =
                is_selected || is_hovered || (family_tree && scale >= 0.76 && !quiet_family_edge);
            if !show_label {
                continue;
            }
            let anchor = viewport.world_to_screen(edge.label_anchor);
            if anchor.x < -130.0
                || anchor.y < -60.0
                || anchor.x > f64::from(graph_width) + 130.0
                || anchor.y > f64::from(graph_height) + 60.0
            {
                continue;
            }
            let label = match edge.kind {
                EdgeKind::Parent => "亲子".to_owned(),
                EdgeKind::Partner => library
                    .partner_facts
                    .get(&edge.id)
                    .map(|fact| fact.nature.label_zh().to_owned())
                    .unwrap_or_else(|| "伴侣".to_owned()),
                EdgeKind::Relation(_) => edge.label.clone().unwrap_or_else(|| "关系".to_owned()),
            };
            let highlighted = is_selected || is_hovered;
            let width = (label.chars().count() as f32 * (if highlighted { 12.2 } else { 11.0 }) + 20.0)
                .clamp(44.0, 150.0);
            let (bg, border, fg) = if is_selected {
                (theme::PRIMARY_SOFT, theme::PRIMARY_LINE, theme::PRIMARY_STRONG)
            } else if is_hovered {
                (theme::CARD, theme::PRIMARY_LINE, theme::INK)
            } else {
                (theme::CARD, theme::BORDER, theme::INK_SOFT)
            };
            graph = graph.child(
                div()
                    .debug_selector({
                        move || format!("graph-edge-label-{:?}-{}", edge_ref.kind, edge_ref.id)
                    })
                    .absolute()
                    .left(px(anchor.x as f32 - width * 0.5))
                    .top(px(anchor.y as f32 - 10.0))
                    .w(px(width))
                    .h(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .bg(rgb(bg))
                    .border_1()
                    .border_color(rgb(border))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(if highlighted { 11.5 } else { 10.5 }))
                            .text_color(rgb(fg))
                            .font_weight(if highlighted {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .child(label),
                    ),
            );
        }

        // Layout / zoom toolbar.
        let mut layout_chips: Vec<AnyElement> = Vec::new();
        for (kind, label, id) in [
            (LayoutKind::Family, "家族树", "layout-family"),
            (LayoutKind::Force, "关系网", "layout-force"),
        ] {
            let active = self.layout_kind == kind;
            layout_chips.push(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(if active {
                        rgb(theme::PRIMARY)
                    } else {
                        rgb(theme::PANEL)
                    })
                    .hover(move |style| {
                        style.bg(if active {
                            rgb(theme::PRIMARY_STRONG)
                        } else {
                            rgb(theme::CHIP_BG)
                        })
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                        this.change_layout_kind(kind, cx);
                    }))
                    .child(txt(
                        label,
                        11.5,
                        if active { 0xffffff } else { theme::INK_SOFT },
                        FontWeight::SEMIBOLD,
                    ))
                    .into_any_element(),
            );
        }
        let toolbar = div()
            .absolute()
            .left(px(14.))
            .top(px(14.))
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(4.))
            .rounded(px(12.))
            .bg(rgb(theme::CARD))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .child(div().flex().items_center().gap(px(2.)).children(layout_chips))
            .child(div().w(px(1.)).h(px(20.)).bg(rgb(theme::BORDER_SOFT)))
            .child(
                div()
                    .id("graph-zoom-out")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::CHIP_BG)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.zoom_by(1.0 / 1.2, cx)))
                    .child(txt("−", 16., theme::INK_SOFT, FontWeight::MEDIUM)),
            )
            .child(div().w(px(44.)).flex().justify_center().child(txt(
                format!("{}%", (scale * 100.0).round() as i32),
                10.5,
                theme::MUTED,
                FontWeight::MEDIUM,
            )))
            .child(
                div()
                    .id("graph-zoom-in")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(28.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::CHIP_BG)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.zoom_by(1.2, cx)))
                    .child(txt("＋", 14., theme::INK_SOFT, FontWeight::MEDIUM)),
            )
            .child(
                div()
                    .id("graph-fit")
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(28.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::CHIP_BG)))
                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                        this.fit_graph();
                        cx.notify();
                    }))
                    .child(txt("适配", 11.5, theme::INK_SOFT, FontWeight::SEMIBOLD)),
            )
            .child(
                div()
                    .id("graph-relayout")
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(28.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::CHIP_BG)))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.relayout_or_confirm(window, cx);
                    }))
                    .child(txt("重新布局", 11.5, theme::INK_SOFT, FontWeight::SEMIBOLD)),
            );
        graph = graph.child(toolbar);

        if graph_width > 690.0 {
            graph = graph.child(
                div()
                    .absolute()
                    .right(px(14.))
                    .top(px(14.))
                    .h(px(36.))
                    .px(px(11.))
                    .flex()
                    .items_center()
                    .rounded(px(10.))
                    .bg(rgb(theme::CARD).opacity(0.88))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .child(txt(
                        "拖动空白平移 · 滚轮缩放 · 拖动节点固定",
                        10.5,
                        theme::MUTED,
                        FontWeight::NORMAL,
                    )),
            );
        }

        if !geometry.nodes.is_empty() {
            let legend_items = [
                ("亲子", EdgeKind::Parent),
                ("伴侣", EdgeKind::Partner),
                ("亲属", EdgeKind::Relation(RelationCategory::Family)),
                ("社交", EdgeKind::Relation(RelationCategory::Social)),
                ("工作", EdgeKind::Relation(RelationCategory::Work)),
                ("其他", EdgeKind::Relation(RelationCategory::Other)),
            ];
            graph = graph.child(
                div()
                    .absolute()
                    .left(px(14.))
                    .bottom(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .h(px(28.))
                    .px(px(11.))
                    .rounded(px(9.))
                    .bg(rgb(theme::CARD).opacity(0.9))
                    .border_1()
                    .border_color(rgb(theme::BORDER_SOFT))
                    .children(legend_items.into_iter().map(|(label, kind)| {
                        let color = super::paint::edge_color(kind);
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(graph_legend_swatch(kind, color))
                            .child(txt(label, 10.0, theme::MUTED, FontWeight::MEDIUM))
                    })),
            );
        }

        if layout_pending && !geometry.nodes.is_empty() {
            graph = graph.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .right(px(0.))
                    .bottom(px(50.))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .h(px(28.))
                            .px(px(12.))
                            .rounded(px(9.))
                            .bg(rgb(theme::CARD))
                            .border_1()
                            .border_color(rgb(theme::BORDER))
                            .child(txt("正在整理图谱…", 11.5, theme::INK_SOFT, FontWeight::MEDIUM)),
                    ),
            );
        }

        if projection.nodes.is_empty() {
            let has_people = !library.people.is_empty();
            let card = div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(9.))
                .w(px(340.))
                .p(px(24.))
                .rounded(px(18.))
                .bg(rgb(theme::CARD))
                .border_1()
                .border_color(rgb(theme::BORDER))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(46.))
                        .rounded(px(14.))
                        .bg(rgb(theme::PRIMARY_SOFT))
                        .child(txt(
                            if has_people { "筛" } else { "＋" },
                            18.,
                            theme::PRIMARY,
                            FontWeight::SEMIBOLD,
                        )),
                )
                .child(txt(
                    if has_people {
                        "当前筛选下没有可显示的关系"
                    } else {
                        "还没有人物"
                    },
                    15.,
                    theme::INK,
                    FontWeight::SEMIBOLD,
                ))
                .child(div().text_center().child(muted(if has_people {
                    "你可以在左侧勾选更多关系类别，或直接显示全部。"
                } else {
                    "先添加第一个人物，再逐步记录亲子、伴侣和其他关系。"
                })));
            let card = if has_people {
                card.child(
                    outline_button("graph-show-all", "显示全部关系", cx)
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.reset_filter(cx))),
                )
            } else {
                card.child(
                    filled_button("graph-add-first", "＋ 添加第一个人物", cx).on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            let _ = this.request(ProtectedAction::BeginNewPerson, window, cx);
                        },
                    )),
                )
            };
            graph = graph.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(card),
            );
        } else if geometry.nodes.is_empty() {
            graph = graph.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .px(px(16.))
                            .py(px(11.))
                            .rounded(px(11.))
                            .bg(rgb(theme::CARD))
                            .border_1()
                            .border_color(rgb(theme::BORDER))
                            .child(txt("正在整理图谱…", 12.5, theme::INK_SOFT, FontWeight::MEDIUM)),
                    ),
            );
        }
        graph.into_any_element()
    }
}

fn form_field(label: &'static str, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .w_full()
        .child(field_label(label))
        .child(control)
}

fn choice_chip(
    id: impl Into<ElementId>,
    label: &'static str,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(30.))
        .px(px(11.))
        .rounded(px(8.))
        .cursor_pointer()
        .bg(rgb(if selected {
            theme::PRIMARY_SOFT
        } else {
            theme::FIELD_BG
        }))
        .border_1()
        .border_color(rgb(if selected {
            theme::PRIMARY_LINE
        } else {
            theme::BORDER
        }))
        .hover(|style| style.border_color(rgb(theme::PRIMARY_LINE)))
        .on_click(on_click)
        .child(txt(
            label,
            12.,
            if selected {
                theme::PRIMARY_STRONG
            } else {
                theme::INK_SOFT
            },
            if selected {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            },
        ))
        .into_any_element()
}

impl RelGraphApp {
    fn picker_field(
        &self,
        label: &'static str,
        person_id: Option<PersonId>,
        field: PersonField,
        library: &Library,
        cx: &mut Context<Self>,
    ) -> Div {
        let selected = person_id.and_then(|id| library.person(id));
        let preview = if let Some(person) = selected {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w(px(0.))
                .child(avatar(
                    &initial_of(&person.name),
                    theme::avatar_palette(person.id),
                    24.,
                ))
                .child(div().min_w(px(0.)).truncate().child(txt(
                    person.name.clone(),
                    12.5,
                    theme::INK,
                    FontWeight::SEMIBOLD,
                )))
        } else {
            div().child(muted("尚未选择"))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .w_full()
            .child(field_label(label))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .flex_1()
                            .min_w(px(0.))
                            .h(px(38.))
                            .px(px(10.))
                            .rounded(px(10.))
                            .bg(rgb(theme::FIELD_BG))
                            .border_1()
                            .border_color(rgb(theme::BORDER))
                            .child(preview),
                    )
                    .child(
                        outline_button(
                            SharedString::from(format!("pick-{field:?}")),
                            if selected.is_some() {
                                "更换…"
                            } else {
                                "选择…"
                            },
                            cx,
                        )
                        .small()
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.open_picker(field, window, cx);
                            },
                        )),
                    ),
            )
    }

    fn locked_person_field(
        &self,
        label: &'static str,
        id: PersonId,
        library: &Library,
        hint: &'static str,
    ) -> Div {
        let person = library.person(id);
        let preview = if let Some(person) = person {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .min_w(px(0.))
                .child(avatar(&initial_of(&person.name), theme::avatar_palette(id), 24.))
                .child(txt(person.name.clone(), 12.5, theme::INK, FontWeight::SEMIBOLD))
                .child(tag("已记录", theme::CHIP_BG, theme::INK_SOFT))
        } else {
            div().child(muted("已记录的人物不存在"))
        };
        form_field(
            label,
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .w_full()
                .h(px(38.))
                .px(px(10.))
                .rounded(px(10.))
                .bg(rgb(theme::FIELD_BG))
                .border_1()
                .border_color(rgb(theme::BORDER))
                .debug_selector(move || {
                    if label.starts_with('父') {
                        "locked-first-parent".into()
                    } else {
                        "locked-child".into()
                    }
                })
                .child(preview)
                .child(txt(hint, 10., theme::FAINT, FontWeight::NORMAL)),
        )
    }

    fn endpoint_field(
        &self,
        label: &'static str,
        field: PersonField,
        person_id: Option<PersonId>,
        draft: Option<&DraftPersonForm>,
        library: &Library,
        cx: &mut Context<Self>,
    ) -> Div {
        match draft {
            Some(draft) => self.draft_person_field(label, field, draft, cx),
            None => self.picker_field(label, person_id, field, library, cx),
        }
    }

    fn draft_person_field(
        &self,
        label: &'static str,
        field: PersonField,
        draft: &DraftPersonForm,
        cx: &mut Context<Self>,
    ) -> Div {
        let gender_chips: Vec<AnyElement> = relgraph_core::Gender::ALL
            .iter()
            .map(|value| {
                let value = *value;
                div()
                    .id(SharedString::from(format!(
                        "draft-gender-wrap-{field:?}-{}",
                        value.as_str()
                    )))
                    .debug_selector(move || format!("hit-draft-gender-{field:?}-{}", value.as_str()))
                    .child(choice_chip(
                        SharedString::from(format!("draft-gender-{field:?}-{}", value.as_str())),
                        value.label_zh(),
                        draft.gender == value,
                        cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            if let Some(draft) = this.draft_for_field_mut(field) {
                                draft.gender = value;
                            }
                            this.form_error = None;
                            cx.notify();
                        }),
                    ))
                    .into_any_element()
            })
            .collect();
        let life_chips: Vec<AnyElement> = relgraph_core::LifeStatus::ALL
            .iter()
            .map(|value| {
                let value = *value;
                div()
                    .id(SharedString::from(format!(
                        "draft-life-wrap-{field:?}-{}",
                        value.as_str()
                    )))
                    .debug_selector(move || format!("hit-draft-life-{field:?}-{}", value.as_str()))
                    .child(choice_chip(
                        SharedString::from(format!("draft-life-{field:?}-{}", value.as_str())),
                        value.label_zh(),
                        draft.life_status == value,
                        cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            if let Some(draft) = this.draft_for_field_mut(field) {
                                draft.life_status = value;
                            }
                            this.form_error = None;
                            cx.notify();
                        }),
                    ))
                    .into_any_element()
            })
            .collect();
        let optional_open = draft.optional_open;
        let optional_fields = div()
            .id(SharedString::from(format!("draft-optional-{field:?}")))
            .debug_selector(|| format!("draft-optional-{field:?}"))
            .flex()
            .flex_col()
            .gap(px(7.))
            .p(px(8.))
            .rounded(px(9.))
            .bg(rgb(theme::CARD))
            .border_1()
            .border_color(rgb(theme::BORDER_SOFT))
            .child(txt(
                "可选资料 · 留空保持未知或未填写，保存后仍可修改",
                10.,
                theme::INK_SOFT,
                FontWeight::NORMAL,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(txt("性别", 10.5, theme::MUTED, FontWeight::SEMIBOLD))
                    .child(div().flex().flex_wrap().gap(px(4.)).children(gender_chips)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(txt("生命状态", 10.5, theme::MUTED, FontWeight::SEMIBOLD))
                    .child(div().flex().flex_wrap().gap(px(4.)).children(life_chips)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(txt("出生日期（可选）", 10.5, theme::MUTED, FontWeight::SEMIBOLD))
                    .child(Input::new(&draft.birth).w_full().cleanable(true)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(txt("去世日期（可选）", 10.5, theme::MUTED, FontWeight::SEMIBOLD))
                    .child(Input::new(&draft.death).w_full().cleanable(true)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(txt("别名（可选）", 10.5, theme::MUTED, FontWeight::SEMIBOLD))
                    .child(Input::new(&draft.aliases).w_full().cleanable(true)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(txt("备注（可选）", 10.5, theme::MUTED, FontWeight::SEMIBOLD))
                    .child(Input::new(&draft.notes).w_full().cleanable(true)),
            );
        form_field(
            label,
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(9.))
                .rounded(px(10.))
                .bg(rgb(theme::PRIMARY_SOFT))
                .border_1()
                .border_color(rgb(theme::PRIMARY_LINE))
                .debug_selector(move || format!("draft-person-{field:?}"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(24.))
                                .rounded_full()
                                .bg(rgb(theme::PRIMARY))
                                .child(txt("新", 11., 0xffffff, FontWeight::BOLD)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(Input::new(&draft.name).w_full().cleanable(true)),
                        )
                        .child(
                            outline_button(
                                SharedString::from(format!("pick-existing-{field:?}")),
                                "选已有…",
                                cx,
                            )
                            .small()
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.open_picker(field, window, cx);
                                },
                            )),
                        ),
                )
                .child(
                    div()
                        .id(SharedString::from(format!("draft-more-{field:?}")))
                        .debug_selector(move || format!("hit-draft-more-{field:?}"))
                        .flex()
                        .items_center()
                        .justify_between()
                        .cursor_pointer()
                        .child(txt(
                            if optional_open {
                                "补充资料（可选）"
                            } else {
                                "＋ 补充资料：性别、出生日期等"
                            },
                            11.,
                            theme::PRIMARY_STRONG,
                            FontWeight::SEMIBOLD,
                        ))
                        .child(txt(
                            if optional_open { "收起 ▴" } else { "展开 ▾" },
                            11.,
                            theme::PRIMARY_STRONG,
                            FontWeight::SEMIBOLD,
                        ))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                            if let Some(draft) = this.draft_for_field_mut(field) {
                                draft.optional_open = !draft.optional_open;
                            }
                            cx.notify();
                        })),
                )
                .when(optional_open, |this| this.child(optional_fields)),
        )
    }

    fn form_footer(&self, save_label: &'static str, cx: &mut Context<Self>) -> Div {
        let submitting = self.form_submitting;
        div()
            .flex()
            .items_center()
            .justify_between()
            .pt(px(4.))
            .child(
                ghost_button("form-cancel", "取消")
                    .disabled(submitting)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        let _ = this.request(ProtectedAction::CancelForm, window, cx);
                    })),
            )
            .child(
                filled_button("form-save", save_label, cx)
                    .disabled(submitting)
                    .loading(submitting)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.submit_form(window, cx);
                    })),
            )
    }

    fn render_form_panel(&self, cx: &mut Context<Self>) -> Div {
        let Some(form) = self.form.as_ref() else {
            return div();
        };
        let title = match (form, form.is_new()) {
            (FormState::Person(_), true) => "新增人物",
            (FormState::Person(_), false) => "编辑人物",
            (FormState::Parent(_), true) => "新增亲子关系",
            (FormState::Parent(_), false) => "编辑亲子关系",
            (FormState::Partner(_), true) => "新增伴侣关系",
            (FormState::Partner(_), false) => "编辑伴侣关系",
            (FormState::Relation(_), true) => "新增人际关系",
            (FormState::Relation(_), false) => "编辑人际关系",
        };
        let header = detail_header(
            title,
            if form.is_new() {
                "新建记录 · 未保存"
            } else {
                "编辑记录 · 保存后生效"
            },
            ghost_button("form-header-close", "收起")
                .small()
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    let _ = this.request(ProtectedAction::CancelForm, window, cx);
                })),
        );
        let Some(library) = self.library() else {
            return div();
        };
        let mut fields: Vec<Div> = Vec::new();
        let intro = match form {
            FormState::Person(_) => {
                "姓名是唯一必填项。日期可以只写到年（YYYY）或月（YYYY-MM），不确定时留空；别名用逗号分隔。"
            }
            FormState::Parent(_) => {
                "可选择已有或直接为任一方、双方填写新人物资料；父母二可选，同一对人物可以记录多种亲子性质。系统会拒绝父母重复、父母子女相同或形成亲子环的改动；勾选“同时记录为伴侣”时还会一同保存伴侣事实。"
            }
            FormState::Partner(_) => {
                "可选择已有或直接新建一方、双方人物；新人物随伴侣关系一起保存。状态为“持续”时请不要填写结束日期。"
            }
            FormState::Relation(_) => {
                "可选择已有或直接新建端点人物；填写关系标签后，新人物与关系一起保存。无向关系会自动规范化两端顺序。"
            }
        };
        fields.push(
            div()
                .p(px(11.))
                .rounded(px(10.))
                .bg(rgb(theme::PRIMARY_SOFT))
                .child(txt(intro, 11.5, theme::INK_SOFT, FontWeight::NORMAL)),
        );

        match form {
            FormState::Person(form) => {
                fields.push(form_field(
                    "姓名 *",
                    Input::new(&form.name).w_full().cleanable(true),
                ));
                fields.push(form_field(
                    "别名",
                    Input::new(&form.aliases).w_full().cleanable(true),
                ));
                let gender_chips: Vec<AnyElement> = relgraph_core::Gender::ALL
                    .iter()
                    .map(|value| {
                        let value = *value;
                        choice_chip(
                            SharedString::from(format!("person-gender-{}", value.as_str())),
                            value.label_zh(),
                            form.gender == value,
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                if let Some(FormState::Person(form)) = this.form.as_mut() {
                                    form.gender = value;
                                }
                                this.form_error = None;
                                cx.notify();
                            }),
                        )
                    })
                    .collect();
                fields.push(form_field(
                    "性别",
                    div().flex().flex_wrap().gap(px(6.)).children(gender_chips),
                ));
                let life_chips: Vec<AnyElement> = relgraph_core::LifeStatus::ALL
                    .iter()
                    .map(|value| {
                        let value = *value;
                        choice_chip(
                            SharedString::from(format!("person-life-{}", value.as_str())),
                            value.label_zh(),
                            form.life_status == value,
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                if let Some(FormState::Person(form)) = this.form.as_mut() {
                                    form.life_status = value;
                                }
                                this.form_error = None;
                                cx.notify();
                            }),
                        )
                    })
                    .collect();
                fields.push(form_field(
                    "生命状态",
                    div().flex().flex_wrap().gap(px(6.)).children(life_chips),
                ));
                fields.push(
                    div()
                        .flex()
                        .gap(px(8.))
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(form_field("出生日期", Input::new(&form.birth).w_full())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(form_field("去世日期", Input::new(&form.death).w_full())),
                        ),
                );
                fields.push(form_field(
                    "备注",
                    Textarea::new(&form.notes).w_full().h(px(108.)),
                ));
                fields.push(self.form_footer("保存人物", cx));
            }
            FormState::Parent(form) => {
                if form.edit.is_some() {
                    fields.push(self.endpoint_field(
                        "父母 *",
                        PersonField::ParentParent,
                        form.parent,
                        form.new_parent.as_ref(),
                        library,
                        cx,
                    ));
                } else {
                    if form.existing_parent_locked {
                        if let Some(parent) = form.parent {
                            fields.push(self.locked_person_field(
                                "父母一（已记录）",
                                parent,
                                library,
                                "不重复保存",
                            ));
                        }
                    } else {
                        fields.push(self.endpoint_field(
                            "父母一 *",
                            PersonField::ParentParent,
                            form.parent,
                            form.new_parent.as_ref(),
                            library,
                            cx,
                        ));
                    }
                    let second_active = form.second_parent.is_some() || form.new_second_parent.is_some();
                    if second_active {
                        fields.push(self.endpoint_field(
                            "父母二（可选）",
                            PersonField::ParentSecond,
                            form.second_parent,
                            form.new_second_parent.as_ref(),
                            library,
                            cx,
                        ));
                        if !form.existing_parent_locked {
                            fields.push(
                                div().flex().justify_end().child(
                                    ghost_button("parent-remove-second", "移除父母二")
                                        .small()
                                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                            if let Some(FormState::Parent(form)) = this.form.as_mut() {
                                                form.second_parent = None;
                                                form.new_second_parent = None;
                                                form.add_partner = false;
                                            }
                                            this.form_error = None;
                                            cx.notify();
                                        })),
                                ),
                            );
                        }
                        let add_partner = form.add_partner;
                        fields.push(
                            div().child(
                                div()
                                    .id("parent-add-partner")
                                    .debug_selector(|| "hit-parent-add-partner".into())
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .p(px(8.))
                                    .rounded(px(10.))
                                    .bg(rgb(if add_partner {
                                        theme::PRIMARY_SOFT
                                    } else {
                                        theme::CARD
                                    }))
                                    .border_1()
                                    .border_color(rgb(if add_partner {
                                        theme::PRIMARY_LINE
                                    } else {
                                        theme::BORDER
                                    }))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                        if let Some(FormState::Parent(form)) = this.form.as_mut() {
                                            form.add_partner = !form.add_partner;
                                        }
                                        this.form_error = None;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_none()
                                            .items_center()
                                            .justify_center()
                                            .size(px(16.))
                                            .rounded(px(4.))
                                            .bg(rgb(if add_partner { theme::PRIMARY } else { theme::CARD }))
                                            .border_1()
                                            .border_color(rgb(if add_partner {
                                                theme::PRIMARY
                                            } else {
                                                theme::BORDER
                                            }))
                                            .child(txt(
                                                if add_partner { "✓" } else { "" },
                                                11.,
                                                0xffffff,
                                                FontWeight::BOLD,
                                            )),
                                    )
                                    .child(txt(
                                        "同时记录这两位父母为伴侣（可选）",
                                        11.5,
                                        theme::INK,
                                        FontWeight::MEDIUM,
                                    )),
                            ),
                        );
                        if add_partner {
                            fields.push(txt(
                                "将以“婚姻 / 持续”记录伴侣关系，保存后可在关系详情中调整。",
                                10.,
                                theme::MUTED,
                                FontWeight::NORMAL,
                            ));
                        }
                    } else if !form.existing_parent_locked {
                        fields.push(
                            div().flex().justify_start().child(
                                outline_button("parent-add-second", "＋ 添加另一位父母（可选）", cx)
                                    .small()
                                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.activate_draft(PersonField::ParentSecond, window, cx);
                                    })),
                            ),
                        );
                    }
                }
                if form.existing_parent_locked {
                    if let Some(child) = form.child {
                        fields.push(self.locked_person_field("子女（已记录）", child, library, "将添加父母"));
                    }
                } else {
                    fields.push(self.endpoint_field(
                        "子女 *",
                        PersonField::ParentChild,
                        form.child,
                        form.new_child.as_ref(),
                        library,
                        cx,
                    ));
                }
                let nature_chips: Vec<AnyElement> = ParentNature::ALL
                    .iter()
                    .map(|value| {
                        let value = *value;
                        choice_chip(
                            SharedString::from(format!("parent-nature-{}", value.as_str())),
                            value.label_zh(),
                            form.nature == value,
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                if let Some(FormState::Parent(form)) = this.form.as_mut() {
                                    form.nature = value;
                                }
                                this.form_error = None;
                                cx.notify();
                            }),
                        )
                    })
                    .collect();
                fields.push(form_field(
                    "亲子性质",
                    div().flex().flex_wrap().gap(px(6.)).children(nature_chips),
                ));
                fields.push(form_field(
                    "备注",
                    Input::new(&form.note).w_full().cleanable(true),
                ));
                fields.push(self.form_footer(
                    if form.new_parent.is_some()
                        || form.new_second_parent.is_some()
                        || form.new_child.is_some()
                    {
                        "创建并关联"
                    } else {
                        "保存亲子关系"
                    },
                    cx,
                ));
            }
            FormState::Partner(form) => {
                fields.push(self.endpoint_field(
                    "伴侣一方 *",
                    PersonField::PartnerA,
                    form.a,
                    form.new_a.as_ref(),
                    library,
                    cx,
                ));
                fields.push(self.endpoint_field(
                    "另一方 *",
                    PersonField::PartnerB,
                    form.b,
                    form.new_b.as_ref(),
                    library,
                    cx,
                ));
                let nature_chips: Vec<AnyElement> = PartnerNature::ALL
                    .iter()
                    .map(|value| {
                        let value = *value;
                        choice_chip(
                            SharedString::from(format!("partner-nature-{}", value.as_str())),
                            value.label_zh(),
                            form.nature == value,
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                if let Some(FormState::Partner(form)) = this.form.as_mut() {
                                    form.nature = value;
                                }
                                this.form_error = None;
                                cx.notify();
                            }),
                        )
                    })
                    .collect();
                fields.push(form_field(
                    "伴侣性质",
                    div().flex().flex_wrap().gap(px(6.)).children(nature_chips),
                ));
                let status_chips: Vec<AnyElement> = PartnerStatus::ALL
                    .iter()
                    .map(|value| {
                        let value = *value;
                        choice_chip(
                            SharedString::from(format!("partner-status-{}", value.as_str())),
                            value.label_zh(),
                            form.status == value,
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                if let Some(FormState::Partner(form)) = this.form.as_mut() {
                                    form.status = value;
                                }
                                this.form_error = None;
                                cx.notify();
                            }),
                        )
                    })
                    .collect();
                fields.push(form_field(
                    "当前状态",
                    div().flex().flex_wrap().gap(px(6.)).children(status_chips),
                ));
                fields.push(
                    div()
                        .flex()
                        .gap(px(8.))
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(form_field("开始日期", Input::new(&form.start).w_full())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(form_field("结束日期", Input::new(&form.end).w_full())),
                        ),
                );
                fields.push(form_field(
                    "备注",
                    Input::new(&form.note).w_full().cleanable(true),
                ));
                fields.push(self.form_footer(
                    if form.new_a.is_some() || form.new_b.is_some() {
                        "创建并关联"
                    } else {
                        "保存伴侣关系"
                    },
                    cx,
                ));
            }
            FormState::Relation(form) => {
                fields.push(self.endpoint_field(
                    "起点 *",
                    PersonField::RelationFrom,
                    form.from,
                    form.new_from.as_ref(),
                    library,
                    cx,
                ));
                fields.push(self.endpoint_field(
                    "终点 *",
                    PersonField::RelationTo,
                    form.to,
                    form.new_to.as_ref(),
                    library,
                    cx,
                ));
                let category_chips: Vec<AnyElement> = RelationCategory::ALL
                    .iter()
                    .map(|value| {
                        let value = *value;
                        choice_chip(
                            SharedString::from(format!("relation-category-{}", value.as_str())),
                            value.label_zh(),
                            form.category == value,
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                if let Some(FormState::Relation(form)) = this.form.as_mut() {
                                    form.category = value;
                                }
                                this.form_error = None;
                                cx.notify();
                            }),
                        )
                    })
                    .collect();
                fields.push(form_field(
                    "类别",
                    div().flex().flex_wrap().gap(px(6.)).children(category_chips),
                ));
                fields.push(form_field(
                    "关系标签 *",
                    Input::new(&form.label).w_full().cleanable(true),
                ));
                let direction_chips: Vec<AnyElement> = RelationDirection::ALL
                    .iter()
                    .map(|value| {
                        let value = *value;
                        choice_chip(
                            SharedString::from(format!("relation-direction-{}", value.as_str())),
                            value.label_zh(),
                            form.direction == value,
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                if let Some(FormState::Relation(form)) = this.form.as_mut() {
                                    form.direction = value;
                                }
                                this.form_error = None;
                                cx.notify();
                            }),
                        )
                    })
                    .collect();
                fields.push(form_field(
                    "方向",
                    div().flex().flex_wrap().gap(px(6.)).children(direction_chips),
                ));
                fields.push(
                    div()
                        .flex()
                        .gap(px(8.))
                        .w_full()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(form_field("开始日期", Input::new(&form.start).w_full())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .child(form_field("结束日期", Input::new(&form.end).w_full())),
                        ),
                );
                fields.push(form_field(
                    "备注",
                    Input::new(&form.note).w_full().cleanable(true),
                ));
                fields.push(self.form_footer(
                    if form.new_from.is_some() || form.new_to.is_some() {
                        "创建并关联"
                    } else {
                        "保存人际关系"
                    },
                    cx,
                ));
            }
        }

        if let Some(error) = &self.form_error {
            fields.push(
                div()
                    .p(px(11.))
                    .rounded(px(10.))
                    .bg(rgb(theme::DANGER_SOFT))
                    .border_1()
                    .border_color(rgb(0xead3cc))
                    .child(txt(error.clone(), 12., theme::DANGER, FontWeight::MEDIUM)),
            );
        }
        fields.push(div().pt(px(4.)).child(txt(
            if form.is_new() {
                "保存后才会写入本地资料库。按 Esc 可取消；有未保存改动时会先询问。"
            } else {
                "修改只会在保存成功后生效；失败时草稿会保留在此面板中。"
            },
            10.5,
            theme::FAINT,
            FontWeight::NORMAL,
        )));
        let body = div().flex().flex_col().gap(px(14.)).children(fields);
        right_shell(header, body, &self.right_scroll)
    }
}

fn person_field_label(field: PersonField) -> &'static str {
    match field {
        PersonField::ParentParent => "父母",
        PersonField::ParentSecond => "另一位父母",
        PersonField::ParentChild => "子女",
        PersonField::PartnerA => "伴侣一方",
        PersonField::PartnerB => "另一方",
        PersonField::RelationFrom => "关系起点",
        PersonField::RelationTo => "关系终点",
    }
}

fn modal_chrome(title: &'static str, subtitle: &'static str, width: f32, body: Div, footer: Div) -> Div {
    div()
        .flex()
        .flex_col()
        .w(px(width))
        .max_h(px(760.))
        .rounded(px(18.))
        .bg(rgb(theme::CARD))
        .border_1()
        .border_color(rgb(theme::BORDER))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .flex_none()
                .px(px(22.))
                .pt(px(20.))
                .pb(px(12.))
                .child(eyebrow(subtitle))
                .child(txt(title, 17., theme::INK, FontWeight::BOLD)),
        )
        .child(
            div()
                .id("modal-body-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .px(px(22.))
                .pb(px(16.))
                .child(body),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.))
                .flex_none()
                .px(px(22.))
                .py(px(13.))
                .bg(rgb(theme::PANEL))
                .border_t_1()
                .border_color(rgb(theme::BORDER_SOFT))
                .child(footer),
        )
}

impl RelGraphApp {
    fn modal_overlay(&self, card: Div, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("modal-root")
            .track_focus(&self.modal_focus)
            .occlude()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x13201b).opacity(0.46))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _: &MouseDownEvent, _window, _cx| {}),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|_this, _: &MouseUpEvent, _window, _cx| {}),
            )
            .child(card)
            .into_any_element()
    }

    fn render_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let modal = self.modal.as_ref()?;
        // Some modals (new library, discard confirmation) are also reachable
        // from the welcome screen or before a library session exists. Only the
        // arms that render library-owned data require an open library.
        let library = self.library();
        let card = match modal {
            Modal::Library => {
                let library = library?;
                let current = self.library.as_ref()?;
                #[derive(Clone, Copy)]
                enum LibraryAction {
                    New,
                    Sample,
                    Open,
                    Export,
                    Import,
                    Close,
                }
                let actions = [
                    (
                        "library-action-new",
                        "＋",
                        "新建资料库",
                        "在同一台电脑上创建一份全新的空白资料库",
                        LibraryAction::New,
                        theme::PRIMARY_SOFT,
                        theme::PRIMARY,
                    ),
                    (
                        "library-action-sample",
                        "例",
                        "打开内置示例",
                        "三代同堂的 9 位人物与 13 条亲属事实；首次使用会在本机创建示例副本，之后直接打开它",
                        LibraryAction::Sample,
                        theme::PRIMARY_SOFT,
                        theme::PRIMARY,
                    ),
                    (
                        "library-action-open",
                        "▤",
                        "打开其他资料库",
                        "从本机选择一个已有的 .relgraph 文件夹",
                        LibraryAction::Open,
                        theme::CHIP_BG,
                        theme::INK_SOFT,
                    ),
                    (
                        "library-action-export",
                        "⇩",
                        "导出 JSON 备份",
                        "把当前资料库完整导出为可迁移的 .relgraph.json 文件",
                        LibraryAction::Export,
                        theme::PRIMARY_SOFT,
                        theme::PRIMARY,
                    ),
                    (
                        "library-action-import",
                        "⇧",
                        "导入备份为新资料库",
                        "从 JSON 备份新建资料库，不会覆盖当前资料库",
                        LibraryAction::Import,
                        theme::CLAY_SOFT,
                        theme::CLAY,
                    ),
                    (
                        "library-action-close",
                        "×",
                        "关闭当前资料库",
                        "返回欢迎页，随时可以重新打开",
                        LibraryAction::Close,
                        theme::DANGER_SOFT,
                        theme::DANGER,
                    ),
                ];
                let rows: Vec<AnyElement> = actions
                    .into_iter()
                    .map(|(id, mark, title, description, action, bg, fg)| {
                        div()
                            .id(id)
                            .flex()
                            .items_center()
                            .gap(px(11.))
                            .p(px(11.))
                            .rounded(px(12.))
                            .bg(rgb(theme::PANEL))
                            .border_1()
                            .border_color(rgb(theme::BORDER_SOFT))
                            .cursor_pointer()
                            .hover(|style| {
                                style
                                    .bg(rgb(theme::PRIMARY_SOFT))
                                    .border_color(rgb(theme::PRIMARY_LINE))
                            })
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| match action {
                                LibraryAction::New => {
                                    let _ = this.request(ProtectedAction::OpenNewLibrary, window, cx);
                                }
                                LibraryAction::Sample => {
                                    let _ = this.request(ProtectedAction::OpenSample, window, cx);
                                }
                                LibraryAction::Open => {
                                    let _ = this.request(ProtectedAction::OpenLibrary, window, cx);
                                }
                                LibraryAction::Export => {
                                    this.modal = None;
                                    this.export_backup(cx);
                                    cx.notify();
                                }
                                LibraryAction::Import => {
                                    let _ = this.request(ProtectedAction::ImportLibrary, window, cx);
                                }
                                LibraryAction::Close => {
                                    let _ = this.request(ProtectedAction::CloseLibrary, window, cx);
                                }
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_none()
                                    .size(px(32.))
                                    .rounded(px(9.))
                                    .bg(rgb(bg))
                                    .child(txt(mark, 14., fg, FontWeight::SEMIBOLD)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(txt(title, 12.5, theme::INK, FontWeight::SEMIBOLD))
                                    .child(txt(description, 11., theme::MUTED, FontWeight::NORMAL)),
                            )
                            .child(txt("›", 17., theme::FAINT, FontWeight::NORMAL))
                            .into_any_element()
                    })
                    .collect();
                let facts =
                    library.parent_facts.len() + library.partner_facts.len() + library.relation_facts.len();
                let info = div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .p(px(12.))
                    .rounded(px(12.))
                    .bg(rgb(theme::PRIMARY_SOFT))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(txt(
                                current.title.clone(),
                                13.,
                                theme::PRIMARY_STRONG,
                                FontWeight::SEMIBOLD,
                            ))
                            .child(txt(
                                format!(
                                    "{} 人 · {} 条关系 · 修订 {}",
                                    library.people.len(),
                                    facts,
                                    library.revision
                                ),
                                10.5,
                                theme::PRIMARY,
                                FontWeight::NORMAL,
                            )),
                    )
                    .child(txt(
                        short_path(&current.path),
                        10.5,
                        theme::INK_SOFT,
                        FontWeight::NORMAL,
                    ));
                let body = div().flex().flex_col().gap(px(8.)).child(info).children(rows);
                let footer =
                    div().child(outline_button("library-modal-done", "完成", cx).on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)),
                    ));
                modal_chrome("资料库", "当前资料库", 500., body, footer)
            }
            Modal::NewLibrary {
                title,
                location,
                error,
            } => {
                let pending = self.has_pending_open();
                let mut body = div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(form_field("资料库名称", Input::new(title).w_full().cleanable(true)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(field_label("保存位置"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .h(px(38.))
                                            .px(px(10.))
                                            .rounded(px(10.))
                                            .bg(rgb(theme::FIELD_BG))
                                            .border_1()
                                            .border_color(rgb(theme::BORDER))
                                            .child(
                                                div()
                                                    .truncate()
                                                    .child(txt(location.to_string_lossy().to_string(), 12., theme::INK_SOFT, FontWeight::NORMAL)),
                                            ),
                                    )
                                    .child(
                                        outline_button("new-library-location", "更改位置…", cx)
                                            .small()
                                            .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                                                this.choose_new_library_location(cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(
                        div().rounded(px(10.)).bg(rgb(theme::PANEL)).p(px(11.)).child(muted(
                            "将创建一个独立的 .relgraph 资料库目录：里面包含清单文件与本地数据库。若目标位置已有同名目录，会拒绝覆盖。",
                        )),
                    );
                if let Some(message) = error {
                    body = body.child(
                        div()
                            .p(px(11.))
                            .rounded(px(10.))
                            .bg(rgb(theme::DANGER_SOFT))
                            .border_1()
                            .border_color(rgb(0xead3cc))
                            .child(txt(message.clone(), 12., theme::DANGER, FontWeight::MEDIUM)),
                    );
                }
                let footer = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ghost_button("new-library-cancel", "取消").on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)),
                    ))
                    .child(
                        filled_button(
                            "new-library-confirm",
                            if pending {
                                "正在创建…"
                            } else {
                                "创建资料库"
                            },
                            cx,
                        )
                        .disabled(pending)
                        .loading(pending)
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _window, cx| this.confirm_new_library(cx)),
                        ),
                    );
                modal_chrome("新建资料库", "本地资料库", 500., body, footer)
            }
            Modal::PickPerson { field, query } => {
                let library = library?;
                let field = *field;
                let can_create = self.form.as_ref().is_some_and(|form| form.is_new());
                let query_text = query.read(cx).value().trim().to_lowercase();
                let mut people: Vec<&relgraph_core::Person> = library
                    .people
                    .values()
                    .filter(|person| {
                        query_text.is_empty()
                            || person.name.to_lowercase().contains(&query_text)
                            || person
                                .aliases
                                .iter()
                                .any(|alias| alias.to_lowercase().contains(&query_text))
                    })
                    .collect();
                people.sort_by(|left, right| left.name.cmp(&right.name).then_with(|| left.id.cmp(&right.id)));
                let total_matches = people.len();
                people.truncate(300);
                let rows: Vec<AnyElement> = people
                    .into_iter()
                    .map(|person| {
                        let id = person.id;
                        div()
                            .id(SharedString::from(format!("picker-person-{id}")))
                            .debug_selector(move || format!("hit-picker-person-{id}"))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .w_full()
                            .px(px(9.))
                            .py(px(7.))
                            .rounded(px(10.))
                            .cursor_pointer()
                            .hover(|style| style.bg(rgb(theme::PRIMARY_SOFT)))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.picker_choose(id, window, cx);
                            }))
                            .child(avatar(&initial_of(&person.name), theme::avatar_palette(id), 30.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .gap(px(1.))
                                    .child(div().truncate().child(txt(
                                        person.name.clone(),
                                        12.5,
                                        theme::INK,
                                        FontWeight::SEMIBOLD,
                                    )))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(10.5))
                                            .text_color(rgb(theme::MUTED))
                                            .child(if person.aliases.is_empty() {
                                                format!(
                                                    "{} · {}",
                                                    person.gender.label_zh(),
                                                    person_lifespan(person)
                                                )
                                            } else {
                                                format!(
                                                    "{} · {} · 别名：{}",
                                                    person.gender.label_zh(),
                                                    person_lifespan(person),
                                                    person.aliases.join("、")
                                                )
                                            }),
                                    ),
                            )
                            .child(txt("选择", 11., theme::PRIMARY, FontWeight::SEMIBOLD))
                            .into_any_element()
                    })
                    .collect();
                let list: AnyElement = if rows.is_empty() {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(5.))
                        .py(px(26.))
                        .child(txt(
                            "没有符合条件的可选人物",
                            12.5,
                            theme::INK,
                            FontWeight::SEMIBOLD,
                        ))
                        .child(muted(if can_create {
                            "请更换关键词，或点击上方“新建人物并关联”。"
                        } else {
                            "请更换关键词，或先取消并新增人物。"
                        }))
                        .into_any_element()
                } else {
                    let mut list = div()
                        .id("picker-list")
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .max_h(px(340.))
                        .overflow_y_scroll()
                        .track_scroll(&self.modal_scroll)
                        .children(rows);
                    if total_matches > 300 {
                        list = list.child(div().p(px(8.)).child(muted(format!(
                            "另有 {} 人未列出，请输入关键词缩小范围。",
                            total_matches - 300
                        ))));
                    }
                    list.into_any_element()
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(Input::new(query).w_full().cleanable(true))
                    .when(can_create, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .child(
                                    outline_button("picker-new-person", "＋ 新建人物并关联", cx)
                                        .w_full()
                                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                            this.picker_start_new(field, window, cx);
                                        })),
                                )
                                .child(txt(
                                    "不离开当前表单；填写新人物姓名后，人物与这条关系一起保存。",
                                    10.5,
                                    theme::MUTED,
                                    FontWeight::NORMAL,
                                )),
                        )
                    })
                    .child(list);
                let footer = div().flex().items_center().gap(px(8.)).child(
                    ghost_button("picker-cancel", "取消").on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)),
                    ),
                );
                modal_chrome("选择人物", person_field_label(field), 490., body, footer)
            }
            Modal::RelationKind { prefer } => {
                let library = library?;
                let prefer = *prefer;
                let prefer_name = prefer
                    .and_then(|id| library.person(id))
                    .map(|person| person.name.clone());
                let options = [
                    (
                        RelationKindChoice::Parent,
                        "parent",
                        "亲",
                        "亲子关系",
                        "父母与子女之间的血缘、收养、继亲、寄养或监护联系",
                        theme::PRIMARY_SOFT,
                        theme::PRIMARY,
                    ),
                    (
                        RelationKindChoice::Partner,
                        "partner",
                        "伴",
                        "伴侣关系",
                        "婚姻、伴侣或订婚关系，可记录开始与结束时间",
                        theme::CLAY_SOFT,
                        theme::CLAY,
                    ),
                    (
                        RelationKindChoice::Relation,
                        "relation",
                        "友",
                        "人际关系",
                        "朋友、同事、亲属、师生等自定义类别与标签",
                        theme::CHIP_BG,
                        theme::AMBER,
                    ),
                ];
                let rows: Vec<AnyElement> = options
                    .into_iter()
                    .map(|(kind, key, mark, title, description, bg, fg)| {
                        div()
                            .id(SharedString::from(format!("relation-kind-{key}")))
                            .debug_selector(move || format!("hit-relation-kind-{key}"))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .p(px(13.))
                            .rounded(px(13.))
                            .bg(rgb(theme::PANEL))
                            .border_1()
                            .border_color(rgb(theme::BORDER_SOFT))
                            .cursor_pointer()
                            .hover(|style| {
                                style
                                    .bg(rgb(theme::PRIMARY_SOFT))
                                    .border_color(rgb(theme::PRIMARY_LINE))
                            })
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.choose_relation_kind(kind, prefer, window, cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_none()
                                    .size(px(38.))
                                    .rounded(px(11.))
                                    .bg(rgb(bg))
                                    .child(txt(mark, 15., fg, FontWeight::BOLD)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .gap(px(2.))
                                    .child(txt(title, 13.5, theme::INK, FontWeight::SEMIBOLD))
                                    .child(txt(description, 11.5, theme::MUTED, FontWeight::NORMAL)),
                            )
                            .child(txt("›", 17., theme::FAINT, FontWeight::NORMAL))
                            .into_any_element()
                    })
                    .collect();
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .when_some(prefer_name, |this, name| {
                        this.child(txt(
                            format!("将为「{name}」预设一个端点，之后可在表单中更换。"),
                            11.5,
                            theme::INK_SOFT,
                            FontWeight::NORMAL,
                        ))
                    })
                    .children(rows);
                let footer = div().flex().items_center().gap(px(8.)).child(
                    ghost_button("relation-kind-cancel", "取消").on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)),
                    ),
                );
                modal_chrome("新增关系", "先选择关系类型", 520., body, footer)
            }
            Modal::ConfirmDiscard { action } => {
                let action = *action;
                let quitting = action == ProtectedAction::QuitWindow;
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(txt(
                        if quitting {
                            "窗口即将关闭，但当前表单有尚未保存的修改。"
                        } else {
                            "当前表单有尚未保存的修改，继续操作会丢弃这些草稿。"
                        },
                        13.,
                        theme::INK,
                        FontWeight::NORMAL,
                    ))
                    .child(muted(
                        "如果你想保留草稿，请选择“继续编辑”，然后先保存或手动取消表单。",
                    ));
                let footer = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(outline_button("discard-cancel", "继续编辑", cx).on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)),
                    ))
                    .child(
                        danger_button(
                            "discard-confirm",
                            if quitting {
                                "舍弃修改并关闭"
                            } else {
                                "舍弃修改并继续"
                            },
                            cx,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.confirm_discard(action, window, cx);
                            },
                        )),
                    );
                modal_chrome("放弃未保存的修改？", "需要确认", 440., body, footer)
            }
            Modal::ConfirmDeletePerson { id } => {
                let library = library?;
                let id = *id;
                let impact = library.impact_of_delete_person(id);
                let name = library
                    .person(id)
                    .map(|person| person.name.clone())
                    .unwrap_or_else(|| "该人物".to_owned());
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .p(px(12.))
                            .rounded(px(12.))
                            .bg(rgb(theme::DANGER_SOFT))
                            .border_1()
                            .border_color(rgb(0xead3cc))
                            .child(txt(
                                format!("将永久删除「{name}」以及 {0} 条关联记录。", impact.total()),
                                13.,
                                theme::DANGER,
                                FontWeight::SEMIBOLD,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .p(px(13.))
                            .rounded(px(12.))
                            .bg(rgb(theme::PANEL))
                            .border_1()
                            .border_color(rgb(theme::BORDER_SOFT))
                            .child(info_line("亲子关系", format!("{} 条将一并删除", impact.parents)))
                            .child(info_line("伴侣关系", format!("{} 条将一并删除", impact.partners)))
                            .child(info_line(
                                "其他关系",
                                format!("{} 条将一并删除", impact.relations),
                            ))
                            .child(info_line("固定位置", format!("{} 个将一并移除", impact.pins))),
                    )
                    .child(muted(
                        "此操作不可撤销。如果还不确定，可以先取消并导出 JSON 备份。",
                    ));
                let footer = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ghost_button("delete-person-cancel", "取消").on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)),
                    ))
                    .child(
                        danger_button("delete-person-confirm", "确认删除人物", cx).on_click(cx.listener(
                            move |this, _: &ClickEvent, _window, cx| {
                                this.confirm_delete_person(id, cx);
                            },
                        )),
                    );
                modal_chrome("删除这个人物？", "不可撤销", 440., body, footer)
            }
            Modal::ConfirmDeleteFact { edge } => {
                let edge = *edge;
                let description = match edge.kind {
                    EdgeKind::Parent => "这条亲子关系记录".to_owned(),
                    EdgeKind::Partner => "这条伴侣关系记录".to_owned(),
                    EdgeKind::Relation(_) => "这条人际关系记录".to_owned(),
                };
                let extra = match edge.kind {
                    EdgeKind::Parent => "人物本身会保留；由共同父母推导的兄弟姐妹关系可能随之变化。",
                    EdgeKind::Partner => "人物本身和其他关系会保留。",
                    EdgeKind::Relation(_) => "人物本身和其他关系会保留。",
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .child(txt(
                        format!("将永久删除{description}，但不会删除任何人物。"),
                        13.,
                        theme::INK,
                        FontWeight::NORMAL,
                    ))
                    .child(muted(extra))
                    .child(muted("此操作不可撤销。"));
                let footer =
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(ghost_button("delete-fact-cancel", "取消").on_click(
                            cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)),
                        ))
                        .child(danger_button("delete-fact-confirm", "确认删除关系", cx).on_click(
                            cx.listener(move |this, _: &ClickEvent, _window, cx| {
                                this.confirm_delete_fact(edge, cx);
                            }),
                        ));
                modal_chrome("删除这条关系记录？", "不可撤销", 430., body, footer)
            }
            Modal::ConfirmClearPins => {
                let library = library?;
                let count = library
                    .pins
                    .values()
                    .filter(|pin| pin.layout == self.layout_kind)
                    .count();
                let layout_name = self.layout_kind.label_zh();
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .child(txt(
                        format!("当前的「{layout_name}」布局中有 {count} 个手工固定的位置。"),
                        13.,
                        theme::INK,
                        FontWeight::NORMAL,
                    ))
                    .child(muted(
                        "重新布局会清除这些固定位置并自动排布全部可见人物；另一种布局的固定位置不受影响。",
                    ))
                    .child(muted("人物、关系和任何其他资料都不会改变。"));
                let footer = div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(ghost_button("clear-pins-cancel", "保留位置").on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)),
                    ))
                    .child(
                        filled_button("clear-pins-confirm", "清除位置并重新布局", cx).on_click(
                            cx.listener(|this, _: &ClickEvent, _window, cx| this.confirm_clear_pins(cx)),
                        ),
                    );
                modal_chrome("重新布局并清除固定位置？", "需要确认", 450., body, footer)
            }
        };
        Some(self.modal_overlay(card, cx))
    }
}
