use super::{theme::ThemeTokens, *};
use egui::{Align2, Key, Modifiers, Painter, Pos2, Rect, Sense, Stroke, Vec2};
use serde_json::Value;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::ops::Range;

const ROW_HEIGHT: f32 = 25.;
// Results tabs, actions, column headers, a whole row and the status strip.
pub(super) fn min_results_height(compact: bool) -> f32 {
    if compact { 148. + ROW_HEIGHT } else { 170. + ROW_HEIGHT }
}
const HEADER_HEIGHT: f32 = 28.;
const ROW_SELECTOR: f32 = 24.;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum FetchState {
    #[default]
    Complete,
    Fetching,
    Stopped,
    Failed,
}

#[derive(Default)]
pub(super) struct GridView {
    rows: RowOrder,
    columns: ColumnLayout,
    scroll: Vec2,
}

#[derive(Default)]
struct RowOrder {
    len: usize,
    filter: String,
    sort: Option<(usize, bool)>,
    indexes: Vec<usize>,
    positions: Vec<usize>,
}

impl RowOrder {
    fn sync(&mut self, rows: &[Vec<Value>], filter: &str, sort: Option<(usize, bool)>) {
        if self.len == rows.len() && self.filter == filter && self.sort == sort {
            return;
        }
        self.len = rows.len();
        self.filter.clear();
        self.filter.push_str(filter);
        self.sort = sort;
        self.indexes.clear();
        self.positions.clear();
        if self.plain() {
            return;
        }
        self.indexes
            .extend(rows.iter().enumerate().filter_map(|(index, row)| {
                (filter.is_empty()
                    || row
                        .iter()
                        .any(|value| json_cell_to_string(value).to_lowercase().contains(filter)))
                .then_some(index)
            }));
        if let Some((column, ascending)) = sort {
            self.indexes.sort_by_cached_key(|&row| {
                let key = SortKey::new(rows[row].get(column));
                if ascending {
                    SortDirection::Ascending(key)
                } else {
                    SortDirection::Descending(std::cmp::Reverse(key))
                }
            });
        }
        self.positions.resize(rows.len(), usize::MAX);
        for (visual, &row) in self.indexes.iter().enumerate() {
            self.positions[row] = visual;
        }
    }

    fn plain(&self) -> bool {
        self.filter.is_empty() && self.sort.is_none()
    }

    fn count(&self) -> usize {
        if self.plain() {
            self.len
        } else {
            self.indexes.len()
        }
    }

    fn row(&self, position: usize) -> Option<usize> {
        if self.plain() {
            (position < self.len).then_some(position)
        } else {
            self.indexes.get(position).copied()
        }
    }

    fn position(&self, row: usize) -> Option<usize> {
        if self.plain() {
            (row < self.len).then_some(row)
        } else {
            self.positions
                .get(row)
                .copied()
                .filter(|&position| position != usize::MAX)
        }
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortDirection {
    Ascending(SortKey),
    Descending(std::cmp::Reverse<SortKey>),
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum SortKey {
    Null,
    Number(NumericKey),
    Text(String),
}

impl SortKey {
    fn new(value: Option<&Value>) -> Self {
        match value {
            None | Some(Value::Null) => Self::Null,
            Some(Value::Number(number)) => Self::Number(NumericKey {
                value: number.as_f64().unwrap_or_default(),
                integer: number
                    .as_i64()
                    .map(i128::from)
                    .or_else(|| number.as_u64().map(i128::from)),
            }),
            Some(value) => Self::Text(json_cell_to_string(value).to_lowercase()),
        }
    }
}

struct NumericKey {
    value: f64,
    integer: Option<i128>,
}

impl Ord for NumericKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.value
            .total_cmp(&other.value)
            .then_with(|| self.integer.cmp(&other.integer))
    }
}

impl PartialOrd for NumericKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for NumericKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for NumericKey {}

#[derive(Clone, Default)]
struct ColumnLayout {
    widths: Vec<f32>,
    edges: Vec<f32>,
}

#[derive(Clone, Copy)]
enum Headers<'a> {
    Names(&'a [String]),
    Typed(&'a [crate::models::ColumnMeta]),
}

impl<'a> Headers<'a> {
    fn len(self) -> usize {
        match self {
            Self::Names(names) => names.len(),
            Self::Typed(columns) => columns.len(),
        }
    }

    fn name(self, index: usize) -> &'a str {
        match self {
            Self::Names(names) => &names[index],
            Self::Typed(columns) => &columns[index].name,
        }
    }

    fn data_type(self, index: usize) -> &'a str {
        match self {
            Self::Names(_) => "",
            Self::Typed(columns) => &columns[index].data_type,
        }
    }
}

#[derive(Clone, Copy)]
struct GridData<'a> {
    headers: Headers<'a>,
    rows: &'a [Vec<Value>],
    percent: Option<usize>,
}

#[derive(Default)]
pub(super) struct TableInteraction {
    pub row: Option<usize>,
    pub double_click: bool,
    pub additive: bool,
}

pub(super) fn prepare_table(
    ui: &egui::Ui,
    name: &str,
    columns: &[String],
    rows: &[Vec<Value>],
    widths: &[Option<f32>],
    clear_selection: bool,
) {
    let id = ui.scope_id().with(("voad-table", name, columns));
    ui.ctx().data_mut(|store| {
        if store.get_temp::<ColumnLayout>(id).is_none() {
            let mut layout=ColumnLayout::default();
            layout.sync(GridData {headers:Headers::Names(columns),rows,percent:None});
            for (width, initial) in layout.widths.iter_mut().zip(widths) {
                if let Some(initial)=initial { *width=initial.clamp(39.,600.); }
            }
            layout.update_edges();
            store.insert_temp(id,layout);
        }
        if clear_selection {store.remove::<usize>(id.with("selected-row"));}
    });
}

/// The table height parameter excludes the fixed header.
pub(super) fn pane_body_height(ui: &egui::Ui) -> f32 {
    (ui.available_height() - HEADER_HEIGHT - ui.spacing().item_spacing.y).max(ROW_HEIGHT)
}

pub(super) fn render_table(
    ui: &mut egui::Ui,
    name: &str,
    columns: &[String],
    rows: &[Vec<Value>],
    sorts: &mut HashMap<String, (usize, bool)>,
    selected: Option<usize>,
    height: f32,
) -> TableInteraction {
    let mut click = TableInteraction::default();
    if columns.is_empty() {
        return click;
    }
    let id = ui.scope_id().with(("voad-table", name, columns));
    let data = GridData {
        headers: Headers::Names(columns),
        rows,
        percent: if matches!(name, "long_ops" | "long_ops_rac") {
            columns.iter().position(|column| column == "% Complete")
        } else {
            columns.iter().position(|column| column.eq_ignore_ascii_case("PCT_USED") || column.eq_ignore_ascii_case("% USED"))
        },
    };
    let mut view = GridView {
        columns: ui
            .ctx()
            .data(|store| store.get_temp(id))
            .unwrap_or_default(),
        ..Default::default()
    };
    view.columns.sync(data);
    let mut sort = sorts
        .get(name)
        .copied()
        .filter(|(column, _)| *column < columns.len());
    view.rows.sync(rows, "", sort);
    let width = ui.available_width();
    let height = height
        .clamp(ROW_HEIGHT, 520.)
        .min((rows.len().max(2) as f32 * ROW_HEIGHT + 18.).max(55.));
    let (header, _) = ui.allocate_exact_size(Vec2::new(width, HEADER_HEIGHT), Sense::hover());
    let scroll = egui::ScrollArea::both()
        .id_salt(id)
        .max_width(width)
        .min_scrolled_height(ROW_HEIGHT)
        .max_height(height)
        .content_margin(0)
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            let content = Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(
                    view.columns.width().max(viewport.width()),
                    (rows.len() as f32 * ROW_HEIGHT).max(viewport.height()),
                ),
            );
            ui.allocate_exact_size(content.size(), Sense::hover());
            let visible = viewport
                .translate(content.min.to_vec2())
                .intersect(ui.clip_rect());
            let mut response = ui.interact(visible, id.with("cells"), Sense::click());
            let hit = |point: Pos2| {
                row_at(point.y - content.top(), view.rows.count())
                    .and_then(|position| view.rows.row(position))
            };
            if (response.clicked() || response.secondary_clicked())
                && let Some(point) = response.interact_pointer_pos()
            {
                click.row = hit(point);
                click.double_click = response.double_clicked();
                click.additive = ui.input(|input| input.modifiers.ctrl || input.modifiers.command);
                response.request_focus();
            } else if let Some(point) = response.hover_pos()
                && point.x >= visible.left() + ROW_SELECTOR
                && let Some(row) = hit(point)
                && let Some(column) = view.columns.at(point.x - content.left())
                && let Some(value) = rows[row].get(column)
                && value.as_str().is_some_and(|text| text.len() > 40)
            {
                response = response.on_hover_text(json_cell_to_string(value));
            }
            let selection_id = id.with("selected-row");
            let previous = selected.or_else(|| ui.ctx().data(|data|data.get_temp::<usize>(selection_id)));
            if response.gained_focus() && previous.is_none() && click.row.is_none() {
                click.row = view.rows.row(0);
            }
            if response.has_focus() && view.rows.count() > 0 {
                let page=(viewport.height()/ROW_HEIGHT).floor().max(1.) as isize;
                if let Some((position,column))=move_selection(ui,&view.rows,previous.unwrap_or(0),0,columns.len(),page)
                    && let Some(row)=view.rows.row(position) {
                    click.row=Some(row);
                    let top=content.min+Vec2::new(0.,position as f32*ROW_HEIGHT);
                    ui.scroll_to_rect(view.columns.cell(column,top,ROW_HEIGHT),None);
                }
            }
            if let Some(row) = click.row {
                ui.ctx()
                    .data_mut(|data| data.insert_temp(selection_id, row));
            }
            let active = click
                .row
                .or(selected)
                .or_else(|| ui.ctx().data(|data| data.get_temp::<usize>(selection_id)))
                .filter(|&row| row < rows.len())
                .map(|row| (row, None));
            response.context_menu(|ui| {
                if let Some((row, _)) = active
                    && let Some(values) = rows.get(row)
                    && ui.button("Copy Row").clicked()
                {
                    ui.ctx().copy_text(
                        values
                            .iter()
                            .map(json_cell_to_string)
                            .collect::<Vec<_>>()
                            .join("\t"),
                    );
                    ui.close();
                }
            });
            paint_body(ui, content, viewport, &view, data, active, None);
            viewport.min.x
        });
    paint_header(
        ui,
        header,
        id,
        scroll.inner,
        &mut view.columns,
        data,
        &mut sort,
    );
    ui.ctx()
        .data_mut(|store| store.insert_temp(id, view.columns));
    if let Some(sort) = sort {
        sorts.insert(name.to_owned(), sort);
    } else {
        sorts.remove(name);
    }
    click
}

impl ColumnLayout {
    fn sync(&mut self, result: GridData<'_>) {
        if self.widths.len() != result.headers.len() {
            self.widths = (0..result.headers.len())
                .map(|column| Self::suggest_width(result, column))
                .collect();
            self.update_edges();
        }
    }

    fn suggest_width(result: GridData<'_>, column: usize) -> f32 {
        let label = result.headers.name(column).chars().count();
        let width = result
            .rows
            .iter()
            .take(48)
            .filter_map(|row| row.get(column))
            .map(|value| preview_text(value).chars().take(68).count())
            .max()
            .unwrap_or(0);
        ((width as f32 * 7.1).max(label as f32 * 8.8) + 23.).clamp(
            if result.percent == Some(column) {
                104.
            } else {
                39.
            },
            490.,
        )
    }

    fn update_edges(&mut self) {
        self.edges.clear();
        self.edges.push(ROW_SELECTOR);
        for width in &self.widths {
            self.edges
                .push(self.edges.last().copied().unwrap_or(ROW_SELECTOR) + width);
        }
    }

    fn width(&self) -> f32 {
        self.edges.last().copied().unwrap_or(ROW_SELECTOR)
    }

    fn visible(&self, start: f32, end: f32) -> Range<usize> {
        if start >= end || self.widths.is_empty() {
            return 0..0;
        }
        let head = self
            .edges
            .partition_point(|&edge| edge <= start)
            .saturating_sub(1)
            .min(self.widths.len());
        let tail = self
            .edges
            .partition_point(|&edge| edge < end)
            .min(self.widths.len());
        head..tail.max(head)
    }

    fn at(&self, x: f32) -> Option<usize> {
        if x < ROW_SELECTOR || x >= self.width() {
            return None;
        }
        Some(self.edges.partition_point(|&edge| edge <= x) - 1)
    }

    fn cell(&self, column: usize, top_left: Pos2, height: f32) -> Rect {
        Rect::from_min_size(
            top_left + Vec2::new(self.edges[column], 0.),
            Vec2::new(self.widths[column], height),
        )
    }
}

fn preview_text(value: &Value) -> Cow<'_, str> {
    match value {
        Value::Null => Cow::Borrowed("NULL"),
        Value::String(value) => {
            let line = value.lines().next().unwrap_or_default();
            let end = line
                .char_indices()
                .nth(256)
                .map_or(line.len(), |(index, _)| index);
            Cow::Borrowed(&line[..end])
        }
        value => Cow::Owned(json_cell_to_string(value)),
    }
}

fn visible_rows(top: f32, bottom: f32, count: usize) -> Range<usize> {
    let first = ((top / ROW_HEIGHT).floor() as usize).min(count);
    let last = ((bottom / ROW_HEIGHT).ceil() as usize).min(count);
    first..last.max(first)
}

fn row_at(y: f32, count: usize) -> Option<usize> {
    if y < 0. {
        return None;
    }
    let index = (y / ROW_HEIGHT) as usize;
    (index < count).then_some(index)
}

pub(super) fn render(ui: &mut egui::Ui, tab: &mut EditorTab, height: f32, editable: bool) {
    let Some(result) = &tab.last_query else {
        let response = design::empty(ui, "Query results", "Press F9 to run a statement and view its rows.");
        if std::mem::take(&mut tab.tools.focus_results) {
            response.request_focus();
        }
        return;
    };
    if result.columns.is_empty() {
        ui.label(&result.message);
        return;
    }
    let tools = &mut tab.tools;
    let count = result.rows.len();
    let filter = tools.grid_filter.trim().to_lowercase();
    if tools.grid_view.rows.filter != filter || tools.grid_view.rows.sort != tools.grid_order {
        tools.grid_anchor = None;
    }
    tools
        .grid_view
        .rows
        .sync(&result.rows, &filter, tools.grid_order);
    let data = GridData {
        headers: Headers::Typed(&result.columns),
        rows: &result.rows,
        percent: None,
    };
    tools.grid_view.columns.sync(data);
    if tools.grid_view.rows.position(tools.grid_row).is_none()
        && let Some(first) = tools.grid_view.rows.row(0)
    {
        tools.grid_row = first;
        tools.grid_jump = Some(0);
    }

    ui.horizontal_wrapped(|ui| {
        ui.menu_button(voad_icons::img(ui, voad_icons::SESSION_FILTER, 16.), |ui| {
            if ui
                .add(theme::text_field(&mut tools.grid_filter).hint_text("Filter rows…"))
                .changed()
            {
                ui.ctx().request_repaint();
            }
            if ui.button("Clear filter").clicked() {
                tools.grid_filter.clear();
                ui.ctx().request_repaint();
                ui.close();
            }
        })
        .response
        .on_hover_text("Filter dataset");
        if voad_icons::icon_btn(ui, voad_icons::GRID_COPY, "Copy cell").clicked()
            && tools.grid_view.rows.position(tools.grid_row).is_some()
            && let Some(value) = result
                .rows
                .get(tools.grid_row)
                .and_then(|row| row.get(tools.grid_col))
        {
            ui.ctx().copy_text(json_cell_to_string(value));
        }
        ui.menu_button(voad_icons::img(ui, voad_icons::GRID_EXPORT, 16.), |ui| {
            let columns: Vec<_> = result
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect();
            render_export_buttons(
                ui,
                &columns,
                &result.rows,
                &mut tools.insert_target,
                &mut tools.export_file,
            );
        })
        .response
        .on_hover_text("Export dataset");
        if ui.button("Grid Analysis").clicked() { tools.grid_analysis.open(); }
        if ui.add_enabled(tools.grid_view.rows.count() > 0, egui::Button::new("Print Preview")).clicked() {
            let headers = result.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
            tools.grid_print = Some(super::grid_analysis::PrintPreview::new("Query Results", &headers,
                (0..tools.grid_view.rows.count()).filter_map(|index| tools.grid_view.rows.row(index))
                    .filter_map(|source| result.rows.get(source)).map(Vec::as_slice)));
        }
        ui.separator();
        let rows = &tools.grid_view.rows;
        let point = rows.position(tools.grid_row).unwrap_or(0);
        let last = rows.count().saturating_sub(1);
        for (direction, edge, destination, hint) in [
            (-1., true, 0, "First row"),
            (-1., false, point.saturating_sub(1), "Previous row"),
            (1., false, (point + 1).min(last), "Next row"),
            (1., true, last, "Last fetched row"),
        ] {
            if navigator_button(ui, direction, edge, rows.count() > 0, hint).clicked()
                && let Some(index) = rows.row(destination)
            {
                tools.grid_row = index;
                tools.grid_jump = Some(destination);
            }
        }
        if editable && let Some(table) = &result.editable_table {
            ui.separator();
            for (button, action) in [("+", "Insert"), ("Edit", "Update"), ("-", "Delete")] {
                let can_edit = action == "Insert" || rows.position(tools.grid_row).is_some();
                if ui
                    .add_enabled(can_edit, egui::Button::new(button))
                    .on_hover_text(action)
                    .clicked()
                {
                    tools.grid_draft = Draft::open(table, result, tools.grid_row, action);
                }
            }
        }
    });

    let width = ui.available_width();
    // Reserve the actual horizontal status row plus the gaps on both sides
    // of the scroll area. A fixed allowance clips the footer in a top dock.
    let status_height = ui
        .spacing()
        .interact_size
        .y
        .max(ui.text_style_height(&egui::TextStyle::Body));
    let reserved = HEADER_HEIGHT + status_height + 2. * ui.spacing().item_spacing.y;
    let grid_height = (ui.available_height().min(height) - reserved).max(ROW_HEIGHT);
    let (header, _) = ui.allocate_exact_size(Vec2::new(width, HEADER_HEIGHT), Sense::hover());
    let (view, row, col) = (
        &mut tools.grid_view,
        &mut tools.grid_row,
        &mut tools.grid_col,
    );
    *col = (*col).min(result.columns.len() - 1);
    let selection = tools.grid_jump.take();
    let mut scroll_offset = view.scroll;
    if let Some(position) = selection {
        scroll_offset.y = (position as f32 * ROW_HEIGHT - (grid_height - ROW_HEIGHT) * 0.5).max(0.);
    }
    let id = ui.scope_id().with(("editor-grid", tab.id));
    let output = egui::ScrollArea::both()
        .id_salt(id)
        .max_width(width)
        .max_height(grid_height)
        .min_scrolled_height(ROW_HEIGHT)
        .content_margin(0)
        .auto_shrink([false, false])
        .scroll_offset(scroll_offset)
        .show_viewport(ui, |ui, viewport| {
            let content = Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(
                    view.columns.width().max(viewport.width()),
                    (view.rows.count() as f32 * ROW_HEIGHT).max(viewport.height()),
                ),
            );
            ui.allocate_exact_size(content.size(), Sense::hover());
            let body = viewport
                .translate(content.min.to_vec2())
                .intersect(ui.clip_rect());
            let response = ui.interact(body, id.with("cells"), Sense::click());
            let mut hit_cell = false;
            if (response.clicked() || response.secondary_clicked())
                && let Some(pointer) = response.interact_pointer_pos()
                && let Some(position) = row_at(pointer.y - content.top(), view.rows.count())
                && let Some(index) = view.rows.row(position)
            {
                if response.clicked() && ui.input(|input| input.modifiers.shift) {
                    tools.grid_anchor.get_or_insert((*row, *col));
                } else { tools.grid_anchor = None; }
                *row = index;
                if pointer.x >= body.left() + ROW_SELECTOR
                    && let Some(column) = view.columns.at(pointer.x - content.left())
                {
                    *col = column;
                    hit_cell = true;
                }
                response.request_focus();
            }

            if selection.is_some() || std::mem::take(&mut tools.focus_results) {
                response.request_focus();
            }
            if response.has_focus() && view.rows.count() > 0 {
                let page = (viewport.height() / ROW_HEIGHT).floor().max(1.) as isize;
                if let Some((position, column)) =
                    move_selection(ui, &view.rows, *row, *col, result.columns.len(), page)
                    && let Some(index) = view.rows.row(position)
                {
                    if ui.input(|input| input.modifiers.shift) {
                        tools.grid_anchor.get_or_insert((*row, *col));
                    } else { tools.grid_anchor = None; }
                    *row = index;
                    *col = column;
                    let top = content.min + Vec2::new(0., position as f32 * ROW_HEIGHT);
                    let target = view.columns.cell(column, top, ROW_HEIGHT);
                    let mut target = target;
                    target.min.x -= ROW_SELECTOR;
                    ui.scroll_to_rect(target, None);
                }
            }
            let value = view
                .rows
                .position(*row)
                .and_then(|_| result.rows.get(*row))
                .and_then(|values| values.get(*col));
            let response = if let Some(pointer) = response.hover_pos()
                && pointer.x >= body.left() + ROW_SELECTOR
                && let Some(displayed) = row_at(pointer.y - content.top(), view.rows.count())
                && let Some(source) = view.rows.row(displayed)
                && let Some(column) = view.columns.at(pointer.x - content.left())
                && let Some(value) = result.rows[source].get(column)
                && preview_text(value).chars().count() as f32 * 7. > view.columns.widths[column] - 10.
            {
                response.on_hover_text(preview_text(value))
            } else {
                response
            };
            let mut long_value = None;
            if hit_cell && response.double_clicked() {
                long_value = value.map(json_cell_to_string);
            }
            if response.has_focus()
                && ui.input(|input| {
                    input
                        .events
                        .iter()
                        .any(|event| matches!(event, egui::Event::Copy))
                })
                && let Some(value) = value
            {
                ui.ctx().copy_text(json_cell_to_string(value));
            }
            let keyboard = response.has_focus()
                && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::F10));
            let menu_id = id.with("grid-context");
            let mut popup = egui::Popup::context_menu(&response).id(menu_id);
            if keyboard {
                let position = body.left_top() + Vec2::new(20., ROW_HEIGHT);
                ui.data_mut(|data| data.insert_temp(menu_id, position));
                popup = popup.open_memory(Some(true.into()));
            } else if response.secondary_clicked() {
                ui.data_mut(|data| data.remove::<Pos2>(menu_id));
            }
            if let Some(position) = ui.data(|data| data.get_temp::<Pos2>(menu_id)) {
                popup = popup.at_position(position);
            }
            popup.show(|ui| {
                if let Some(value) = value {
                    if ui.button("Copy Cell").clicked() {
                        ui.ctx().copy_text(json_cell_to_string(value));
                        ui.close();
                    }
                    if ui.button("Copy Row").clicked()
                        && let Some(values) = result.rows.get(*row)
                    {
                        ui.ctx().copy_text(
                            values
                                .iter()
                                .map(json_cell_to_string)
                                .collect::<Vec<_>>()
                                .join("\t"),
                        );
                        ui.close();
                    }
                    if ui.button("Popup Editor…").clicked() {
                        long_value = Some(json_cell_to_string(value));
                        ui.close();
                    }
                }
                if editable && let Some(table) = &result.editable_table {
                    for (label, action) in [
                        ("Insert Row…", "Insert"),
                        ("Edit Row…", "Update"),
                        ("Delete Row…", "Delete"),
                    ] {
                        if ui
                            .add_enabled(
                                action == "Insert" || value.is_some(),
                                egui::Button::new(label),
                            )
                            .clicked()
                        {
                            tools.grid_draft = Draft::open(table, result, *row, action);
                            ui.close();
                        }
                    }
                }
                ui.separator();
                ui.menu_button("Export Dataset…", |ui| {
                    let columns = result
                        .columns
                        .iter()
                        .map(|column| column.name.clone())
                        .collect::<Vec<_>>();
                    render_export_buttons(
                        ui,
                        &columns,
                        &result.rows,
                        &mut tools.insert_target,
                        &mut tools.export_file,
                    );
                });
                ui.menu_button("Filter Rows", |ui| {
                    ui.add(
                        theme::text_field(&mut tools.grid_filter)
                            .hint_text("Filter rows…"),
                    );
                    if ui.button("Clear Filter").clicked() {
                        tools.grid_filter.clear();
                        ui.close();
                    }
                });
            });
            let range = tools.grid_anchor.and_then(|(anchor_row, anchor_col)| {
                let start = view.rows.position(anchor_row)?;
                let end = view.rows.position(*row)?;
                Some((start.min(end)..=start.max(end), anchor_col.min(*col)..=anchor_col.max(*col)))
            });
            paint_body(
                ui,
                content,
                viewport,
                view,
                data,
                Some((*row, Some(*col))),
                range,
            );
            (viewport.min.x, long_value)
        });
    view.scroll = output.state.clamped_offset();
    if let Some(value) = output.inner.1 {
        tools.long_value = Some(value);
    }
    paint_header(
        ui,
        header,
        id,
        output.inner.0,
        &mut view.columns,
        data,
        &mut tools.grid_order,
    );

    ui.horizontal(|ui| {
        let displayed = view.rows.position(*row).map_or(0, |position| position + 1);
        let interruption = match tools.grid_fetch {
            FetchState::Failed => Some("Fetch failed"),
            FetchState::Stopped => Some("Fetch stopped"),
            _ => None,
        };
        if let Some(reason) = interruption {
            let palette = ThemeTokens::of(ui);
            let color = if tools.grid_fetch == FetchState::Failed { palette.destructive } else { palette.text_primary };
            ui.colored_label(color, "Partial").on_hover_text(format!("{reason} · {count} rows received"));
            ui.separator();
        }
        let position = if tools.grid_fetch == FetchState::Fetching {
            format!("Row {displayed} of {count} so far")
        } else if !filter.is_empty() {
            format!(
                "Row {displayed} of {} matching ({count} fetched)",
                view.rows.count()
            )
        } else {
            format!("Row {displayed} of {count}")
        };
        let status = format!("{} msecs · {position}", result.elapsed_ms);
        if interruption.is_some() && ui.available_width() < 240. {
            ui.add(egui::Label::new(format!("{count} rows")).truncate()).on_hover_text(status);
        } else {
            ui.label(format!("{} msecs", result.elapsed_ms));
            ui.separator();
            ui.add(egui::Label::new(position).truncate()).on_hover_text(status);
        }
    });
    if tools.grid_analysis.open {
        let headers = result.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        let visible = (0..view.rows.count()).filter_map(|i| view.rows.row(i))
            .filter_map(|source| result.rows.get(source)).map(Vec::as_slice).collect::<Vec<_>>();
        let selected = view.rows.position(*row).map_or(&visible[0..0], |end| {
            let start = tools.grid_anchor.and_then(|(row, _)| view.rows.position(row)).unwrap_or(end);
            &visible[start.min(end)..=start.max(end)]
        });
        let col_start = tools.grid_anchor.map_or(*col, |(_, col)| col.min(headers.len() - 1));
        tools.grid_analysis.render(ui, id.with("analysis"), &headers, &visible, selected, (col_start.min(*col), col_start.max(*col)));
    }
    super::grid_analysis::PrintPreview::show(ui.ctx(), id.with("print"), &mut tools.grid_print);

}

fn move_selection(
    ui: &mut egui::Ui,
    rows: &RowOrder,
    row: usize,
    column: usize,
    columns: usize,
    page: isize,
) -> Option<(usize, usize)> {
    let visible = rows.position(row).unwrap_or(0);
    let last_row = rows.count().saturating_sub(1);
    let last_col = columns.saturating_sub(1);
    for (key, vertical, horizontal) in [
        (Key::ArrowDown, 1, 0),
        (Key::ArrowUp, -1, 0),
        (Key::PageDown, page, 0),
        (Key::PageUp, -page, 0),
        (Key::ArrowRight, 0, 1),
        (Key::ArrowLeft, 0, -1),
    ] {
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
            return Some((
                visible.saturating_add_signed(vertical).min(last_row),
                column.saturating_add_signed(horizontal).min(last_col),
            ));
        }
    }
    for (key, position, col) in [(Key::Home, 0, 0), (Key::End, last_row, last_col)] {
        if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, key)) {
            return Some((position, col));
        }
    }
    None
}

fn paint_completion(ui: &egui::Ui, painter: &Painter, cell: Rect, data: GridData<'_>, row: usize, value: Option<f64>) {
    let palette = ThemeTokens::of(ui);
    let track = cell.shrink2(Vec2::new(4., 4.));
    painter.rect_filled(track, 2., palette.bg_chrome);
    let font = egui::FontId::proportional(12.5);
    let Some(percent) = value.filter(|v| v.is_finite() && *v >= 0.) else {
        painter.text(cell.center(), Align2::CENTER_CENTER, "—", font, palette.text_muted);
        return;
    };
    // The same operation can move when Oracle returns new rows or the user sorts.
    let mut id = ui.scope_id().with("operation");
    for (i, value) in data.rows[row].iter().enumerate() {
        if matches!(data.headers.name(i), "SID" | "Context" | "Start Time" | "Instance"
            | "INST_ID" | "SERIAL#" | "CON_ID" | "OPNAME" | "TARGET" | "SQL_EXEC_ID" | "SQL_ID") {
            id = id.with(value);
        }
    }
    let duration = ui.style().animation_time;
    let target = (percent.min(100.) / 100.) as f32;
    if duration > 0. && ui.data_mut(|store| {
        let first = store.get_temp::<bool>(id).is_none();
        if first { store.insert_temp(id, true); }
        first
    }) {
        ui.ctx().animate_value_with_time(id, 0., 0.);
    }
    let fraction = ui.ctx().animate_value_with_time(id, target, duration);
    let mut fill = track;
    fill.set_width(track.width() * fraction);
    if fraction > 0. {
        painter.rect_filled(fill, 2., palette.success);
        if duration > 0. && target < 1. && ui.is_rect_visible(cell) {
            let phase = ui.input(|i| (i.time / 1.6).fract() as f32);
            let mut gleam = fill;
            gleam.set_width(12.);
            gleam = gleam.translate(Vec2::new(phase * (fill.width() + 12.) - 12., 0.));
            painter.with_clip_rect(fill).rect_filled(gleam, 2., palette.bg_content.gamma_multiply(0.22));
            ui.ctx().request_repaint_after(Duration::from_millis(40));
        }
    }
    let painter = painter.with_clip_rect(cell);
    let label = format!("{} %", percent.min(100.));
    let galley = painter.layout_no_wrap(label, font, palette.text_primary);
    let pos = cell.center() - galley.size() * 0.5;
    painter.galley(pos, galley.clone(), palette.text_primary);
    if fraction > 0. {
        painter.with_clip_rect(fill).galley_with_override_text_color(pos, galley, palette.bg_content);
    }
}

fn paint_body(
    ui: &egui::Ui,
    content: Rect,
    viewport: Rect,
    view: &GridView,
    result: GridData<'_>,
    selection: Option<(usize, Option<usize>)>,
    range: Option<(std::ops::RangeInclusive<usize>, std::ops::RangeInclusive<usize>)>,
) {
    let palette = ThemeTokens::of(ui);
    let painter = ui.painter();
    let visible = viewport
        .translate(content.min.to_vec2())
        .intersect(ui.clip_rect());
    painter.rect_filled(visible, 0., palette.bg_content);
    let selector_x = content.left() + viewport.left();
    let cell_clip = Rect::from_min_max(
        Pos2::new(selector_x + ROW_SELECTOR, visible.top()),
        visible.max,
    );
    let cell_painter = painter.with_clip_rect(cell_clip);
    let stroke = Stroke::new(1., palette.border_hairline);
    let hovered = ui
        .input(|input| input.pointer.hover_pos())
        .filter(|pointer| visible.contains(*pointer))
        .and_then(|pointer| row_at(pointer.y - content.top(), view.rows.count()));
    let columns = view
        .columns
        .visible(viewport.left() + ROW_SELECTOR, viewport.right());
    for index in visible_rows(viewport.top(), viewport.bottom(), view.rows.count()) {
        let Some(source) = view.rows.row(index) else {
            continue;
        };
        let top = content.top() + index as f32 * ROW_HEIGHT;
        let origin = Pos2::new(content.left(), top);
        if hovered == Some(index) || index % 2 == 1 {
            let band = Rect::from_min_size(
                Pos2::new(visible.left(), top),
                Vec2::new(visible.width(), ROW_HEIGHT),
            );
            cell_painter.rect_filled(
                band,
                0.,
                if hovered == Some(index) {
                    palette.bg_hover
                } else {
                    ui.visuals().faint_bg_color
                },
            );
        }
        let selector = Rect::from_min_size(
            Pos2::new(selector_x, top),
            Vec2::new(ROW_SELECTOR, ROW_HEIGHT),
        );
        painter.rect_filled(selector, 0., palette.bg_chrome);
        borders(painter, selector, stroke);
        if selection.is_some_and(|(row, _)| row == source) {
            let point = selector.center();
            painter.add(egui::Shape::convex_polygon(
                vec![
                    point + Vec2::new(-3., -4.),
                    point + Vec2::new(3., 0.),
                    point + Vec2::new(-3., 4.),
                ],
                palette.text_primary,
                Stroke::NONE,
            ));
        }
        for current in columns.clone() {
            let cell = view.columns.cell(current, origin, ROW_HEIGHT);
            let active = selection.is_some_and(|(row, column)| row == source && column.is_none_or(|column| current == column));
            if active || range.as_ref().is_some_and(|(rows, cols)| rows.contains(&index) && cols.contains(&current)) {
                cell_painter.rect_filled(cell, 0., palette.selection);
                if active && selection.is_some_and(|(_, column)| column.is_some()) {
                    cell_painter.rect_stroke(
                        cell.shrink(0.5),
                        0.,
                        Stroke::new(1., palette.info),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            let x = cell_painter.round_to_pixel_center(cell.right() - 0.5);
            cell_painter.vline(x, cell.y_range(), stroke);
            if let Some(value) = result.rows[source].get(current) {
                if result.percent == Some(current) && result.headers.name(current) == "% Complete" {
                    paint_completion(ui, &cell_painter, cell, result, source, value.as_f64());
                    continue;
                }
                if result.percent == Some(current)
                    && let Some(percent) = value.as_f64()
                {
                    let track = cell.shrink2(Vec2::new(4., 4.));
                    let fill = Rect::from_min_size(
                        track.min,
                        Vec2::new(
                            track.width() * (percent / 100.).clamp(0., 1.) as f32,
                            track.height(),
                        ),
                    );
                    cell_painter.rect_filled(track, 3., palette.bg_chrome);
                    cell_painter.rect_filled(fill, 3., palette.selection);
                    draw_text(
                        &cell_painter,
                        cell,
                        format!("{percent:.1}%"),
                        true,
                        egui::TextFormat::simple(egui::FontId::proportional(12.5), palette.text_primary),
                    );
                    continue;
                }
                let null = value.is_null();
                let number =
                    !null && (value.is_number() || numeric_type(result.headers.data_type(current)));
                let text_color = match (result.headers.name(current), value.as_str()) {
                    ("Severity", Some("CRITICAL")) | ("Diff Kind", Some("TARGET_ONLY")) => {
                        palette.destructive
                    }
                    ("Severity", Some("WARNING")) | ("Diff Kind", Some("MODIFIED")) => {
                        palette.warning_text()
                    }
                    ("Severity", Some("OK" | "PASS")) | ("Diff Kind", Some("SOURCE_ONLY")) => {
                        palette.success_text()
                    }
                    _ if null => palette.text_muted,
                    _ => palette.text_primary,
                };
                draw_text(
                    &cell_painter,
                    cell,
                    preview_text(value).into_owned(),
                    number,
                    egui::TextFormat {
                        italics: null,
                        ..egui::TextFormat::simple(
                            if number { egui::FontId::monospace(12.5) } else { egui::FontId::proportional(12.5) },
                            text_color,
                        )
                    },
                );
            }
        }
    }
}

fn numeric_type(data_type: &str) -> bool {
    let base = data_type
        .split_once('(')
        .map_or(data_type, |(base, _)| base)
        .trim();
    [
        "number",
        "numeric",
        "decimal",
        "integer",
        "smallint",
        "bigint",
        "float",
        "binary_float",
        "binary_double",
    ]
    .iter()
    .any(|ty| ty.eq_ignore_ascii_case(base))
}

fn paint_header(
    ui: &mut egui::Ui,
    header: Rect,
    id: egui::Id,
    left: f32,
    layout: &mut ColumnLayout,
    result: GridData<'_>,
    order: &mut Option<(usize, bool)>,
) {
    let palette = ThemeTokens::of(ui);
    let painter = ui.painter_at(header);
    let stroke = Stroke::new(1., palette.border_hairline);
    painter.rect_filled(header, 0., palette.bg_chrome);
    painter.hline(header.x_range(), header.top(), stroke);
    painter.hline(header.x_range(), header.bottom(), stroke);
    let gutter = Rect::from_min_size(header.min, Vec2::new(ROW_SELECTOR, HEADER_HEIGHT));
    borders(&painter, gutter, stroke);
    let center = gutter.center();
    for offset in [-3., 0., 3.] {
        painter.hline(
            center.x - 4. ..=center.x + 4.,
            center.y + offset,
            Stroke::new(1., palette.text_primary),
        );
    }

    let clip = Rect::from_min_max(Pos2::new(gutter.right(), header.top()), header.max);
    let painter = painter.with_clip_rect(clip);
    let origin = header.min - Vec2::new(left, 0.);
    let visible_columns = layout.visible(left + ROW_SELECTOR, left + header.width());
    for column in visible_columns.clone() {
        let cell = layout.cell(column, origin, HEADER_HEIGHT);
        borders(&painter, cell, stroke);
        let active = order.filter(|(index, _)| *index == column);
        let mut label = cell;
        if let Some((_, ascending)) = active {
            label.max.x -= 13.;
            let x = cell.right() - 8.;
            let y = cell.center().y;
            let sign = if ascending { -1. } else { 1. };
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(x - 3., y - sign * 2.),
                    Pos2::new(x + 3., y - sign * 2.),
                    Pos2::new(x, y + sign * 3.),
                ],
                palette.text_primary,
                Stroke::NONE,
            ));
        }
        let label_hit =
            Rect::from_min_max(cell.min, Pos2::new(cell.max.x - 4., cell.max.y)).intersect(clip);
        if label_hit.is_positive() {
            let response = ui.interact(label_hit, id.with(("sort", column)), Sense::click());
            let response = if result.headers.data_type(column).is_empty() {
                response.on_hover_text(result.headers.name(column))
            } else {
                response.on_hover_text(format!(
                    "{} · {}",
                    result.headers.name(column),
                    result.headers.data_type(column)
                ))
            };
            if response.clicked() {
                *order = Some((column, active.is_none_or(|(_, ascending)| !ascending)));
                ui.ctx().request_repaint();
            }
            response.context_menu(|ui| {
                for (label, next) in [
                    ("Sort Ascending", Some((column, true))),
                    ("Sort Descending", Some((column, false))),
                    ("Clear Sort", None),
                ] {
                    if ui
                        .add_enabled(next != *order, egui::Button::new(label))
                        .clicked()
                    {
                        *order = next;
                        ui.close();
                        ui.ctx().request_repaint();
                    }
                }
            });
        }
        draw_text(
            &painter,
            label,
            result.headers.name(column).to_owned(),
            false,
            egui::TextFormat::simple(theme::heading_font(12.), palette.text_primary),
        );
    }
    let mut resized = false;
    for column in visible_columns {
        let cell = layout.cell(column, origin, HEADER_HEIGHT);
        let resize = Rect::from_center_size(cell.right_center(), Vec2::new(8., cell.height()))
            .intersect(clip);
        if !resize.is_positive() {
            continue;
        }
        let handle = ui
            .interact(resize, id.with(("resize", column)), Sense::click_and_drag())
            .on_hover_and_drag_cursor(egui::CursorIcon::ResizeHorizontal);
        if handle.hovered() || handle.dragged() {
            let x = painter.round_to_pixel_center(cell.right() - 0.5);
            painter.vline(x, cell.y_range(), Stroke::new(1., palette.info));
        }
        if handle.double_clicked() {
            layout.widths[column] = ColumnLayout::suggest_width(result, column);
            resized = true;
        } else if handle.dragged() {
            layout.widths[column] =
                (layout.widths[column] + handle.drag_delta().x).clamp(37., 1200.);
            resized = true;
        }
    }
    if resized {
        layout.update_edges();
        ui.ctx().request_repaint();
    }
}

fn borders(painter: &Painter, rect: Rect, stroke: Stroke) {
    let x = painter.round_to_pixel_center(rect.right() - 0.5);
    let y = painter.round_to_pixel_center(rect.bottom() - 0.5);
    painter.vline(x, rect.y_range(), stroke);
    painter.hline(rect.x_range(), y, stroke);
}

fn draw_text(painter: &Painter, rect: Rect, text: String, right: bool, format: egui::TextFormat) {
    let rect = rect.shrink2(Vec2::new(4., 1.));
    if text.is_empty() || !rect.is_positive() {
        return;
    }
    let color = format.color;
    let mut job = egui::text::LayoutJob::default();
    job.append(&text, 0., format);
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.layout_job(job);
    let align = if right {
        Align2::RIGHT_CENTER
    } else {
        Align2::LEFT_CENTER
    };
    let pos = if right {
        rect.right_center()
    } else {
        rect.left_center()
    };
    painter
        .with_clip_rect(rect)
        .galley(align.anchor_size(pos, galley.size()).min, galley, color);
}

fn navigator_button(
    ui: &mut egui::Ui,
    direction: f32,
    edge: bool,
    enabled: bool,
    hint: &str,
) -> egui::Response {
    let response = ui
        .add_enabled(enabled, egui::Button::new("").min_size(Vec2::new(20., 19.)))
        .on_hover_text(hint);
    let center = response.rect.center();
    let color = if enabled {
        ThemeTokens::of(ui).info
    } else {
        ui.visuals().weak_text_color()
    };
    let tip = center + Vec2::new(4. * direction, 0.);
    let back = center - Vec2::new(3. * direction, 0.);
    ui.painter().add(egui::Shape::convex_polygon(
        vec![tip, back + Vec2::new(0., -4.), back + Vec2::new(0., 4.)],
        color,
        Stroke::NONE,
    ));
    if edge {
        let x = center.x + direction * 6.;
        ui.painter().line_segment(
            [egui::pos2(x, center.y - 4.), egui::pos2(x, center.y + 4.)],
            Stroke::new(1.25, color),
        );
    }
    response
}

pub(super) fn sql_colors_with_prefs(
    text: &str,
    dark: bool,
    prefs: &super::editor_prefs::EditorPrefs,
    wrap_width: Option<f32>,
) -> egui::text::LayoutJob {
    use super::editor_prefs::{LexerLanguage, TokenStyle, WordWrapMode};

    let mut job = egui::text::LayoutJob::default();
    if let Some(max_w) = wrap_width.filter(|_| prefs.word_wrap) {
        job.wrap.max_width = max_w.max(80.0);
        job.wrap.break_anywhere = prefs.word_wrap_mode == WordWrapMode::Character;
    } else {
        job.wrap.max_width = f32::INFINITY;
    }

    let font_size = prefs.lexer.font_size.clamp(8.0, 28.0);
    let font = egui::FontId::monospace(font_size);
    let palette = ThemeTokens::new(dark);
    let normal = palette.text_primary;

    if prefs.lexer.language == LexerLanguage::PlainText {
        job.append(
            text,
            0.,
            egui::TextFormat {
                font_id: font,
                color: normal,
                ..Default::default()
            },
        );
        return job;
    }

    let make_fmt = |color: egui::Color32, style: Option<&TokenStyle>| {
        let mut fmt = egui::TextFormat {
            font_id: font.clone(),
            color,
            ..Default::default()
        };
        if let Some(st) = style {
            if !st.use_default_font_style {
                fmt.italics = st.italic;
                if st.underline {
                    fmt.underline = egui::Stroke::new(1.0, color);
                }
            }
            if st.squiggles {
                fmt.underline = egui::Stroke::new(1.5, palette.warning);
            }
        }
        fmt
    };

    let mut offset = 0;
    for token in sql_engine::code_tokens(text) {
        let raw = token.as_str();
        let upper = raw.to_ascii_uppercase();
        let comment = raw.starts_with("--") || raw.starts_with("/*");
        let string = raw.contains('\'') && raw.len() > 1;
        let number = !raw.is_empty() && raw.chars().all(|c| c.is_ascii_digit() || c == '.');
        let keyword = sql_engine::ORACLE_KEYWORDS.contains(&upper.as_str());
        let (color, style) = if comment {
            (palette.success_text(), Some(&prefs.lexer.comment))
        } else if keyword {
            (palette.info, Some(&prefs.lexer.keyword))
        } else if string {
            (palette.string_literal, Some(&prefs.lexer.string_literal))
        } else if number {
            (palette.warning, Some(&prefs.lexer.number))
        } else {
            (normal, Some(&prefs.lexer.identifier))
        };

        if token.start() > offset {
            let between = &text[offset..token.start()];
            let is_op = between.chars().any(|c| matches!(c, '=' | '<' | '>' | '+' | '-' | '*' | '/' | '|' | ':'));
            let op_style = is_op.then_some(&prefs.lexer.operator);
            job.append(between, 0., make_fmt(normal, op_style));
        }
        job.append(raw, 0., make_fmt(color, style));
        offset = token.end();
    }
    if offset < text.len() {
        job.append(&text[offset..], 0., make_fmt(normal, None));
    }
    job
}

pub(super) struct Draft {
    action: &'static str,
    table: String,
    rowid: Option<String>,
    fields: Vec<RowField>,
}

fn quoted_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub(super) fn editable_sql(sql: &str, schema: &str) -> (String, Option<String>) {
    static TABLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
        r#"(?is)^EDIT\s+((?:"[^"]+"|[A-Z][A-Z0-9_$#]*)(?:\.(?:"[^"]+"|[A-Z][A-Z0-9_$#]*))?)\s*;?\s*$"#).unwrap()
    });
    let cleaned = sql_engine::strip_leading_comments(sql);
    let Some(table) = TABLE.captures(cleaned).and_then(|c| c.get(1)) else {
        return (sql.into(), None);
    };
    let normalize = |part: &str| {
        if part.starts_with('"') {
            quoted_ident(part.trim_matches('"'))
        } else {
            quoted_ident(&part.to_ascii_uppercase())
        }
    };
    let table = table.as_str();
    let (owner, table) = table
        .split_once('.')
        .map(|(owner, table)| (normalize(owner), normalize(table)))
        .unwrap_or_else(|| (quoted_ident(schema), normalize(table)));
    let qualified = format!("{owner}.{table}");
    (
        format!("SELECT t.ROWID AS VOAD_ROWID, t.* FROM {qualified} t"),
        Some(qualified),
    )
}

impl Draft {
    fn open(table: &str, result: &QueryResult, row: usize, action: &'static str) -> Option<Self> {
        let id = result.columns.iter().position(|c| c.name == "VOAD_ROWID")?;
        let rowid = result
            .rows
            .get(row)
            .and_then(|row| row.get(id))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        if action != "Insert" && rowid.is_none() {
            return None;
        }
        let fields = result
            .columns
            .iter()
            .enumerate()
            .filter(|(column, _)| *column != id)
            .map(|(index, column)| {
                let original = if action == "Insert" {
                    None
                } else {
                    result.rows.get(row).and_then(|row| row.get(index)).cloned()
                };
                RowField {
                    column: column.name.clone(),
                    input: original
                        .as_ref()
                        .map(json_cell_to_string)
                        .unwrap_or_default(),
                    null: original.as_ref().is_some_and(serde_json::Value::is_null),
                    original,
                    selected: false,
                    numeric: column.data_type == "Number",
                }
            })
            .collect();
        Some(Self {
            action,
            table: table.into(),
            rowid,
            fields,
        })
    }

    fn sql(&self) -> anyhow::Result<(String, Vec<oracle_rs::Value>)> {
        use oracle_rs::Value;
        let mut arguments = Vec::new();
        let mut columns = Vec::new();
        for field in self.fields.iter().filter(|f| f.selected) {
            columns.push(quoted_ident(&field.column));
            let bind = editor_tools::BindInput {
                name: field.column.clone(),
                text: field.input.clone(),
                kind: if field.null {
                    editor_tools::BindType::Null
                } else if field.numeric {
                    editor_tools::BindType::Number
                } else {
                    editor_tools::BindType::Text
                },
            };
            arguments.push(bind.value()?);
        }
        let count = arguments.len();
        let sql = match self.action {
            "Insert" => {
                anyhow::ensure!(count > 0, "Select at least one field");
                let params = (1..=count)
                    .map(|i| format!(":{i}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "INSERT INTO {} ({}) VALUES ({params})",
                    self.table,
                    columns.join(", ")
                )
            }
            "Update" => {
                anyhow::ensure!(count > 0, "Select at least one field");
                let set = columns
                    .iter()
                    .enumerate()
                    .map(|(i, col)| format!("{col}=:{}", i + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                arguments.push(Value::String(self.rowid.clone().unwrap_or_default()));
                format!(
                    "UPDATE {} SET {set} WHERE ROWID=CHARTOROWID(:{})",
                    self.table,
                    count + 1
                )
            }
            _ => {
                arguments.push(Value::String(self.rowid.clone().unwrap_or_default()));
                format!("DELETE FROM {} WHERE ROWID=CHARTOROWID(:1)", self.table)
            }
        };
        Ok((sql, arguments))
    }
}

impl VoadApp {
    pub(super) fn render_grid_draft(&mut self, ctx: &egui::Context) {
        let index = self.workspace.active_editor_idx;
        let Some(mut draft) = self.workspace.editor_tabs[index].tools.grid_draft.take() else {
            return;
        };
        let (mut open, mut post, mut cancel) = (true, false, false);
        crate::native_ui::design::window(format!("{} row", draft.action))
            .id(self.editor_id().with("row_draft"))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label(&draft.table);
                if draft.action == "Delete" {
                    ui.label("Delete the selected row?");
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(330.)
                        .show(ui, |ui| {
                            egui::Grid::new("editor_row_fields").show(ui, |ui| {
                                for field in &mut draft.fields {
                                    ui.checkbox(&mut field.selected, &field.column);
                                    ui.add_enabled(
                                        field.selected && !field.null,
                                        theme::text_field(&mut field.input),
                                    );
                                    ui.add_enabled(
                                        field.selected,
                                        egui::Checkbox::new(&mut field.null, "NULL"),
                                    );
                                    ui.end_row();
                                }
                            });
                        });
                }
                ui.horizontal(|ui| {
                    post = ui.button("Post").clicked();
                    cancel = ui.button("Revert").clicked();
                });
            });
        if post {
            match draft.sql() {
                Ok((sql, binds)) => {
                    let tab = &mut self.workspace.editor_tabs[index];
                    tab.tools.grid_reload = tab.tools.grid_sql.clone();
                    self.launch_editor_job(ctx, sql, binds, false, Default::default());
                }
                Err(error) => {
                    self.workspace.status_text = error.to_string();
                    self.workspace.editor_tabs[index].tools.grid_draft = Some(draft);
                }
            }
        } else if open && !cancel {
            self.workspace.editor_tabs[index].tools.grid_draft = Some(draft);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_table_keyboard_uses_sorted_row_identity_and_respects_focus() {
        let ctx=egui::Context::default();
        let columns=vec!["VALUE".into()];
        let rows=vec![vec![serde_json::json!(90)],vec![serde_json::json!(9)],vec![serde_json::json!(24)]];
        let mut sorts=HashMap::from([("keyboard-table".into(),(0,true))]);
        let mut grid_id=egui::Id::NULL;
        let mut other_id=egui::Id::NULL;
        let mut draw=|events:Vec<egui::Event>, selected:Option<usize>, empty:bool| {
            let mut picked=None;
            let mut output=ctx.run_ui(egui::RawInput {events,..Default::default()},|ui| {
                other_id=ui.button("Other control").id;
                grid_id=ui.scope_id().with(("voad-table","keyboard-table",columns.as_slice())).with("cells");
                picked=render_table(ui,"keyboard-table",&columns,if empty {&[]} else {&rows},&mut sorts,selected,150.).row;
            });
            output.textures_delta.clear();
            (picked,grid_id,other_id)
        };
        let (_,grid,other)=draw(vec![],Some(1),false);
        let key=|key|vec![egui::Event::Key {key,physical_key:None,pressed:true,repeat:false,modifiers:egui::Modifiers::NONE}];
        ctx.memory_mut(|memory|memory.request_focus(grid));
        assert_eq!(draw(key(Key::ArrowDown),Some(1),false).0,Some(2));
        assert_eq!(draw(key(Key::ArrowDown),Some(0),false).0,Some(0));
        ctx.memory_mut(|memory|memory.request_focus(other));
        assert_eq!(draw(key(Key::ArrowDown),Some(1),false).0,None);
        ctx.memory_mut(|memory|memory.request_focus(grid));
        assert_eq!(draw(key(Key::ArrowDown),None,true).0,None);
    }

    #[test]
    fn reference_table_widths_do_not_reset_user_resize_or_cross_page_selection() {
        let ctx=egui::Context::default();
        let columns=vec!["Parameter".into(),"Value".into()];
        let mut output=ctx.run_ui(egui::RawInput::default(),|ui| {
            prepare_table(ui,"Session",&columns,&[],&[Some(200.),Some(300.)],false);
            let session=ui.scope_id().with(("voad-table","Session",columns.as_slice()));
            let mut layout=ctx.data(|data|data.get_temp::<ColumnLayout>(session)).unwrap();
            assert_eq!(layout.widths,vec![200.,300.]);
            layout.widths[0]=333.;layout.update_edges();
            ctx.data_mut(|data| {data.insert_temp(session,layout);data.insert_temp(session.with("selected-row"),4usize);});
            prepare_table(ui,"Session",&columns,&[],&[Some(200.),Some(300.)],false);
            assert_eq!(ctx.data(|data|data.get_temp::<ColumnLayout>(session)).unwrap().widths[0],333.);
            prepare_table(ui,"Database",&columns,&[],&[Some(200.),Some(300.)],true);
            let database=ui.scope_id().with(("voad-table","Database",columns.as_slice()));
            assert!(ctx.data(|data|data.get_temp::<usize>(database.with("selected-row"))).is_none());
            assert_eq!(ctx.data(|data|data.get_temp::<usize>(session.with("selected-row"))),Some(4));
            prepare_table(ui,"Session",&columns,&[],&[Some(200.),Some(300.)],true);
            assert!(ctx.data(|data|data.get_temp::<usize>(session.with("selected-row"))).is_none());
        });
        output.textures_delta.clear();
    }

    #[test]
    fn grid_preview_distinguishes_null_from_empty_text() {
        assert_eq!(preview_text(&Value::Null), "NULL");
        assert_eq!(preview_text(&Value::String(String::new())), "");
        assert_eq!(
            preview_text(&Value::String("first\nsecond".into())),
            "first"
        );
    }

    #[test]
    fn wide_grid_only_resolves_columns_and_rows_intersecting_viewport() {
        let mut layout = ColumnLayout {
            widths: vec![60.; 1000],
            edges: vec![],
        };
        layout.update_edges();
        let start = ROW_SELECTOR + 800. * 60.;
        assert_eq!(layout.visible(start, start + 120.), 800..802);
        assert_eq!(layout.visible(start + 59., start + 61.), 800..802);
        assert_eq!(
            layout.visible(layout.width(), layout.width() + 5.),
            1000..1000
        );
        assert_eq!(layout.at(start + 60.), Some(801));
        assert_eq!(layout.at(ROW_SELECTOR - 1.), None);
        assert_eq!(layout.at(layout.width()), None);
        let row_top = 10000. * ROW_HEIGHT;
        assert_eq!(visible_rows(row_top, row_top + 35., 10002), 10000..10002);
        assert_eq!(visible_rows(row_top, row_top + 35., 0), 0..0);
        assert_eq!(row_at(-1., 100), None);
        assert_eq!(row_at(ROW_HEIGHT, 1), None);
    }

    #[test]
    fn sorted_rows_keep_original_indexes_and_refresh_on_fetch() {
        use serde_json::json;
        let mut rows = vec![
            vec![json!(90), json!("hide")],
            vec![json!(9), json!("show")],
            vec![],
        ];
        let mut order = RowOrder::default();
        order.sync(&rows, "", None);
        assert_eq!(order.row(2), Some(2));
        assert!(order.indexes.is_empty());
        order.sync(&rows, "", Some((0, true)));
        assert_eq!(order.indexes, [2, 1, 0]);
        order.sync(&rows, "show", Some((0, false)));
        assert_eq!(order.position(0), None);
        assert_eq!(order.position(2), None);
        rows.push(vec![json!(24), json!("Show more")]);
        order.sync(&rows, "show", Some((0, false)));
        assert_eq!(order.row(0), Some(3));
        assert_eq!(order.position(1), Some(1));
        assert_eq!(order.row(2), None);
        assert!(numeric_type(" NUMBER(13, 0) "));
        assert!(!numeric_type("VARCHAR2(13)"));
    }

    #[test]
    fn edit_requires_a_single_identifier_and_schema_qualifies_it() {
        let (query, table) = editable_sql("EDIT VOAD_RELEASE_TEST;", "VOAD_QA");
        assert_eq!(table.as_deref(), Some("\"VOAD_QA\".\"VOAD_RELEASE_TEST\""));
        assert!(query.starts_with("SELECT t.ROWID"));
        assert!(
            editable_sql(
                "EDIT VOAD_RELEASE_TEST; DELETE FROM VOAD_RELEASE_TEST",
                "VOAD_QA"
            )
            .1
            .is_none()
        );
    }
}
