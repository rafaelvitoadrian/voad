#[path="schema_diagram.rs"]
mod diagram_model;
#[path="schema_query_blocks.rs"]
mod blocks;
#[path="schema_design_import.rs"]
mod import;
use super::{
    VoadApp,
    menu_tools::{Task, select_sql},
    render_toad_grid, rows_to_csv, theme,
};
use crate::db::{
    catalog::{Catalog, ForeignKey},
    sql_identifier,
};
use anyhow::{Result, ensure};
use eframe::egui::{self, Pos2, Rect, Vec2, pos2, vec2};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Design {
    blocks: blocks::Browser,
    er:diagram_model::Workspace,
    load: Task<Catalog>,
    projection_order:Vec<(String,String)>,
    import_error:String,
    print:Option<super::grid_analysis::PrintPreview>,
    diagram_file: super::tool_files::Output,
    sql_file: super::tool_files::Output,
    include_neighbors: bool,
    key_columns: bool,
    compound: Compound,
    page: usize,
    query_task: Task<crate::models::QueryResult>,
    result: Option<crate::models::QueryResult>,
    run: bool,
    submitted: String,
    owner: String,
    catalog: Option<Catalog>,
    loading: bool,
    error: Option<String>,
    tables: Vec<QueryTable>,
    selected_columns: BTreeSet<(String, String)>,
    filter: String,
    where_clause: String,
    distinct: bool,
    projections: BTreeMap<(String, String), (String, String)>,
    group_by: String,
    having: String,
    limit: String,
    order_by: String,
    sql: String,
    positions: BTreeMap<String, Vec2>,
    builder_positions: BTreeMap<String, Vec2>,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct QueryTable {
    #[serde(default)]
    instance:Option<String>,
    name: String,
    join_kind: JoinKind,
    condition: String,
}

impl QueryTable {
    // SQL uses the physical name. Per-instance keys identify cards and expressions only.
    fn key(&self)->&str { self.instance.as_deref().unwrap_or(&self.name) }
    fn create(name:&str,previous:&[Self],catalog:&Catalog)->Self{
        let mut suffix=1;
        let mut key=name.to_owned();
        while previous.iter().any(|t|t.key()==key) || (suffix>1 && catalog.tables.contains_key(&key)){
            suffix+=1;
            key=format!("{name} ({suffix})");
        }
        Self{name:name.into(),instance:(suffix>1).then_some(key),..Self::default()}
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum JoinKind {
    #[default]
    Inner,
    Left,
    Right,
    Full,
    Cross,
}

impl JoinKind {
    const ALL: [Self; 5] = [
        Self::Inner,
        Self::Left,
        Self::Right,
        Self::Full,
        Self::Cross,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Inner => "INNER JOIN",
            Self::Left => "LEFT JOIN",
            Self::Right => "RIGHT JOIN",
            Self::Full => "FULL JOIN",
            Self::Cross => "CROSS JOIN",
        }
    }
}

const AGG: [&str; 6] = ["", "COUNT", "SUM", "AVG", "MIN", "MAX"];
fn reference(alias: usize, column: &str) -> String {
    format!("t{}.{}", alias + 1, sql_identifier(column))
}

fn join_condition(key: &ForeignKey, tables: &[QueryTable], index: usize) -> Option<String> {
    let table = &tables[index].name;
    let other = if &key.from == table {
        &key.to
    } else if &key.to == table {
        &key.from
    } else {
        return None;
    };
    let previous = tables[..index]
        .iter()
        .position(|table| &table.name == other)?;
    let (from, to) = if &key.from == table {
        (index, previous)
    } else {
        (previous, index)
    };
    Some(
        key.columns
            .iter()
            .map(|(left, right)| format!("{} = {}", reference(from, left), reference(to, right)))
            .collect::<Vec<_>>()
            .join(" AND "),
    )
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct SavedDesign {
    #[serde(default)]
    projection_order:Vec<(String,String)>,
    #[serde(default)]
    compound: Compound,
    tables: Vec<QueryTable>,
    selected_columns: BTreeSet<(String, String)>,
    projections: Vec<((String, String), (String, String))>,
    clauses: [String; 5],
    distinct: bool,
    positions: BTreeMap<String, [f32; 2]>,
}
impl Design {
    fn saved(&self) -> SavedDesign {
        SavedDesign {
            compound: self.compound.clone(),
            projection_order:self.projection_order.clone(),
            tables: self.tables.clone(),
            selected_columns: self.selected_columns.clone(),
            projections: self
                .projections
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            clauses: [
                &self.where_clause,
                &self.group_by,
                &self.having,
                &self.order_by,
                &self.limit,
            ]
            .map(Clone::clone),
            distinct: self.distinct,
            positions: self
                .builder_positions
                .iter()
                .map(|(k, v)| (k.clone(), [v.x, v.y]))
                .collect(),
        }
    }
    fn restore_design(&mut self, saved: SavedDesign, catalog: &Catalog) -> Result<()> {
        ensure!(
            !saved.tables.is_empty() || saved.compound.raw,
            "No design saved for this schema."
        );
        ensure!(
            saved
                .tables
                .iter()
                .all(|t| catalog.tables.contains_key(&t.name)),
            "A saved table no longer exists. Refresh the catalog."
        );
        ensure!(
            saved.tables.iter().map(QueryTable::key).collect::<BTreeSet<_>>().len()==saved.tables.len() &&
            saved.selected_columns.iter().all(|(table, name)| saved.tables.iter().find(|t|t.key()==table)
                .and_then(|t|catalog.tables.get(&t.name))
                .is_some_and(|cols| cols.iter().any(|c| &c.name == name))),
            "A saved column is missing. Review the schema."
        );
        self.close_result();
        self.import_error.clear();
        self.blocks=blocks::Browser::default();
        self.compound = saved.compound;
        self.tables = saved.tables;
        self.projection_order=saved.projection_order;
        self.selected_columns = saved.selected_columns;
        self.projections = saved.projections.into_iter().collect();
        [
            self.where_clause,
            self.group_by,
            self.having,
            self.order_by,
            self.limit,
        ] = saved.clauses;
        self.distinct = saved.distinct;
        self.builder_positions = saved
            .positions
            .into_iter()
            .map(|(k, [x, y])| (k, vec2(x, y)))
            .collect();
        self.sql.clear();
        Ok(())
    }
}
impl Design {
    pub(super) fn close_result(&mut self) {
        self.query_task = Task::default();
        self.result = None;
        self.submitted.clear();
        self.page = 0;
        self.run = false;
    }
    pub(super) fn stop_catalog(&mut self) {
        self.load = Task::default();
        self.loading = false;
    }

    pub(super) fn receive(&mut self, owner: String, result: Result<Catalog, String>) {
        self.loading = false;
        if owner == self.owner {
            match result {
                Ok(catalog) => {
                    self.tables
                        .retain(|table| catalog.tables.contains_key(&table.name));
                    self.selected_columns.retain(|(table, column)| {
                        self.tables.iter().find(|t|t.key()==table).and_then(|t|catalog.tables.get(&t.name))
                            .is_some_and(|columns| columns.iter().any(|item| item.name == *column))
                    });
                    self.positions
                        .retain(|table, _| catalog.tables.contains_key(table));
                    self.catalog = Some(catalog);
                }
                Err(error) => self.error = Some(error),
            }
        }
    }

    fn query(&self, catalog: &Catalog) -> Result<String> {
        let base = if self.compound.raw {
            self.compound.text.clone()
        } else {
            self.visual_query(catalog)?
        };
        self.compound.compose(&base)
    }
    fn visual_query(&self, catalog: &Catalog) -> Result<String> {
        ensure!(!self.tables.is_empty(), "Add a table to build a query");
        let mut columns = Vec::new();
        let mut aliases = BTreeSet::new();
        let mut plain = Vec::new();
        let mut aggregated = false;
        for (i, t) in self.tables.iter().enumerate() {
            for key in self.selected_columns.iter().filter(|k| k.0 == t.key()) {
                let mut expr = reference(i, &key.1);
                let (func, alias) = self
                    .projections
                    .get(key)
                    .map(|(f, a)| (f.as_str(), a.trim()))
                    .unwrap_or_default();
                if func.is_empty() {
                    plain.push(expr.clone());
                } else {
                    ensure!(AGG.contains(&func), "Invalid aggregate");
                    expr = format!("{func}({expr})");
                    aggregated = true;
                }
                if !alias.is_empty() {
                    ensure!(
                        alias.len() <= 128
                            && !alias.chars().any(char::is_control)
                            && aliases.insert(alias),
                        "Invalid or duplicate column alias"
                    );
                    write!(expr, " AS {}", sql_identifier(alias))?;
                }
                columns.push((key,expr));
            }
        }
        ensure!(
            !columns.is_empty() || self.group_by.trim().is_empty(),
            "Select columns to group"
        );
        let fields = if columns.is_empty() {
            "*".into()
        } else {
            columns.sort_by_key(|(key,_)|self.projection_order.iter().position(|v|v==*key).unwrap_or(usize::MAX));
            columns.into_iter().map(|(_,s)|s).collect::<Vec<_>>().join(", ")
        };
        let mut sql = format!(
            "SELECT {}{fields}",
            if self.distinct { "DISTINCT " } else { "" }
        );
        for (index, table) in self.tables.iter().enumerate() {
            if index == 0 {
                write!(sql, "\n  FROM ")?;
            } else {
                write!(sql, "\n  {} ", table.join_kind.label())?;
            }
            write!(
                sql,
                "{}.{} t{}",
                sql_identifier(&catalog.owner),
                sql_identifier(&table.name),
                index + 1
            )?;
            if index > 0 && table.join_kind != JoinKind::Cross {
                ensure!(
                    !table.condition.trim().is_empty(),
                    "Select a foreign key or enter a join condition for {}",
                    table.name
                );
                write!(sql, " ON {}", table.condition.trim())?;
            }
        }
        if !self.where_clause.trim().is_empty() {
            write!(sql, "\n WHERE {}", self.where_clause.trim())?;
        }
        let group = if self.group_by.trim().is_empty() && aggregated {
            plain.join(", ")
        } else {
            self.group_by.trim().to_owned()
        };
        if !group.is_empty() {
            write!(sql, "\n GROUP BY {group}")?;
        }
        if !self.having.trim().is_empty() {
            ensure!(
                aggregated || !group.is_empty(),
                "Choose an aggregate or group before using HAVING"
            );
            write!(sql, "\n HAVING {}", self.having.trim())?;
        }
        if !self.order_by.trim().is_empty() {
            write!(sql, "\n ORDER BY {}", self.order_by.trim())?;
        }
        if !self.limit.trim().is_empty() {
            let limit = self
                .limit
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| anyhow::anyhow!("Enter a positive row limit"))?;
            sql = format!("SELECT * FROM (\n{sql}\n) WHERE ROWNUM <= {limit}");
        }
        sql.push(';');
        Ok(sql)
    }
}

impl VoadApp {
    pub(super) fn render_schema_design(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        diagram: bool,
    ) {
        let spool = self.tool_spool();
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let alias = self
            .active_session()
            .map(|s| s.alias.clone())
            .unwrap_or_default();
        let state = if diagram {
            &mut self.workspace.er_design
        } else {
            &mut self.workspace.schema_design
        };
        if let Some(data) = state.load.poll(ui) {
            state.receive(data.owner.clone(), Ok(data));
        }
        if let Some(err) = state.load.error.take() {
            state.receive(state.owner.clone(), Err(err));
        }
        super::grid_analysis::PrintPreview::show(ctx,egui::Id::unique(("design-report",diagram)),&mut state.print);
        let prior = state.owner.clone();
        if state.owner.is_empty() {
            state.owner.clone_from(&self.workspace.sb_schema);
        }
        let mut refresh = false;
        let palette = theme::ThemeTokens::of(ui);
        ui.horizontal_wrapped(|ui| {
            ui.label("Schema");
            egui::ComboBox::from_id_salt("design-schema")
                .selected_text(&state.owner)
                .show_ui(ui, |ui| {
                    for schema in &self.workspace.schemas {
                        if ui
                            .selectable_value(&mut state.owner, schema.clone(), schema)
                            .clicked()
                        {
                            refresh = true;
                        }
                    }
                });
            refresh |= ui
                .add_enabled(!state.loading, egui::Button::new("Refresh catalog"))
                .clicked();
            if state.loading {
                ui.spinner();
            }
            if diagram && ui.button("Reset layout").clicked() {
                state.positions.clear();
            }
            ui.add(
                theme::text_field(&mut state.filter)
                    .desired_width(180.)
                    .hint_text("Filter table names"),
            );
        });
        if prior != state.owner {
            *state = Design {
                owner: state.owner.clone(),
                ..Default::default()
            };
        }
        if (refresh || state.catalog.is_none() && state.error.is_none()) && !state.loading {
            state.loading = true;
            state.error = None;
            let owner = state.owner.clone();
            let sessions = self.sessions.clone();
            let id = sid.clone();
            state.load.start(
                &self.rt,
                ctx,
                spool.clone().observe(async move {
                    let live = sessions.get(&id).await.map_err(|e| e.to_string())?;
                    live.backend
                        .schema_catalog(&owner)
                        .await
                        .map_err(|e| e.to_string())
                }),
            );
        }
        if let Some(error) = &state.error {
            theme::error_banner(ui, error);
        }
        let Some(catalog) = state.catalog.take() else {
            return;
        };
        ui.separator();
        let filter = state.filter.trim().to_uppercase();
        let result = if diagram {
            let key = format!("diagram:{alias:?}:{:?}", catalog.owner);
            theme::choice_tabs(
                ui,
                &[(0, "Diagram"), (1, "Relationships")],
                &mut state.page,
                "Views",
            );
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut state.include_neighbors, "Include related tables");
                if ui.checkbox(&mut state.key_columns, "Keys only").changed() {
                    state.positions.clear();
                }
            });
            egui::ScrollArea::vertical().id_salt("erd-model-options").max_height((ui.available_height()*0.4).max(80.)).show(ui,|ui|state.er.controls(ui,&catalog));
            state.er.preview(ui,&self.rt);
            let model_key=format!("erd-model:{alias:?}:{:?}",catalog.owner);
            ui.horizontal_wrapped(|ui|{
                if ui.button("Save model").clicked(){
                    self.workspace.status_text=match self.store.save_tool_setting(&model_key,&state.er.model.snapshot(&state.positions)){Ok(())=>"Saved model, categories and positions locally.".into(),Err(e)=>e.to_string()};
                }
                if ui.button("Restore model").clicked(){
                    self.workspace.status_text=match state.er.restore(self.store.load_tool_setting(&model_key),&catalog,&mut state.positions){Ok(())=>"Model restored.".into(),Err(e)=>e.to_string()};
                }
            });
            let scoped=state.er.model.scope(&catalog,state.include_neighbors);
            let base=scoped.as_ref().unwrap_or(&catalog);
            let filtered;
            let view = if filter.is_empty() && !state.key_columns {
                base
            } else {
                filtered = diagram_view(
                    base,
                    &filter,
                    state.include_neighbors,
                    state.key_columns,
                );
                &filtered
            };
            ui.horizontal_wrapped(|ui| {
                if ui.button("Save layout").clicked() {
                    let layout = state
                        .positions
                        .iter()
                        .map(|(k, v)| (k, [v.x, v.y]))
                        .collect::<BTreeMap<_, _>>();
                    self.workspace.status_text = match self.store.save_tool_setting(&key, &layout) {
                        Ok(()) => "Diagram layout saved.".into(),
                        Err(e) => e.to_string(),
                    };
                }
                if ui.button("Restore layout").clicked() {
                    let layout: BTreeMap<String, [f32; 2]> = self.store.load_tool_setting(&key);
                    if layout.is_empty() {
                        self.workspace.status_text = "No saved layout for this schema.".into();
                    } else {
                        state.positions = layout
                            .into_iter()
                            .filter(|(k, _)| catalog.tables.contains_key(k))
                            .map(|(k, [x, y])| (k, vec2(x, y)))
                            .collect();
                    }
                }
                if ui.button("Copy Graphviz").clicked() {
                    ctx.copy_text(graph(view, ""));
                }
            });
            if state.page == 0 {
                ui.collapsing("Print or save diagram",|ui|{
                    if ui.button("Print tables and columns…").clicked(){
                        let headers=["Table","Column","Type","Key"].map(String::from);
                        let rows=view.tables.iter().flat_map(|(name,columns)|columns.iter().map(move |c|[serde_json::Value::from(name.clone()),c.name.clone().into(),c.data_type.clone().into(),(if c.primary{"PK"}else{""}).into()])).collect::<Vec<_>>();
                        state.print=Some(super::grid_analysis::PrintPreview::new("ER Diagram · Data dictionary",&headers,rows.iter().map(|r|r.as_slice())));
                    }
                    state.er.output(ui,view,&state.positions);
                    state.diagram_file.controls(ui,"svg",false,||diagram_svg(view,&state.positions));
                });
                draw_diagram(ui, palette, view, &mut state.positions, "");
            } else {
                let cols = [
                    "Constraint",
                    "Table",
                    "Column",
                    "Parent",
                    "Referenced column",
                ]
                .map(String::from);
                let rows = if state.include_neighbors {
                    relations(view, "")
                } else {
                    relations(base, &filter)
                };
                if ui.button("Print relationships…").clicked(){
                    state.print=Some(super::grid_analysis::PrintPreview::new("ER Diagram · Relationships",&cols,rows.iter().map(Vec::as_slice)));
                }
                if ui.button("Copy CSV").clicked() {
                    ctx.copy_text(rows_to_csv(&cols, &rows));
                }
                render_toad_grid(
                    ui,
                    "er_relations",
                    &cols,
                    &rows,
                    &mut self.workspace.grid_sorts,
                    None,
                );
            }
            None
        } else {
            theme::choice_tabs(
                ui,
                &[
                    (0, "Designer"),
                    (1, "Generated Query"),
                    (2, "Query Results"),
                    (3, "Messages"),
                ],
                &mut state.page,
                "Query Builder",
            );
            if let Some(data) = state.query_task.poll(ui) {
                state.result = Some(data);
            }
            if state.query_task.running() && ui.button("Dismiss pending result").clicked() {
                state.close_result();
            }
            let key = format!("query-design:{alias:?}:{:?}", catalog.owner);
            let pending=state.compound.raw && state.blocks.pending(&state.compound.text);
            if pending{
                ui.horizontal_wrapped(|ui|{
                    ui.label("Apply or cancel the pending clause before running or saving.");
                    if ui.button("Return to clause").clicked(){state.page=0;}
                });
            }
            ui.add_enabled_ui(!pending,|ui|{
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(!state.tables.is_empty()||state.compound.raw,egui::Button::new("Save design")).on_hover_text("Save tables, joins and expressions locally for this schema. Result rows are excluded.").clicked(){
                    self.workspace.status_text=match self.store.save_tool_setting(&key,&state.saved()){Ok(())=>"Query design saved locally.".into(),Err(e)=>e.to_string()};
                }
                if ui.add_enabled(!state.query_task.running(),egui::Button::new("Restore saved design")).clicked(){
                    self.workspace.status_text=match state.restore_design(self.store.load_tool_setting(&key),&catalog){Ok(())=>"Saved design restored without running SQL.".into(),Err(e)=>e.to_string()};
                }
            });
            if matches!(state.page, 0 | 1) {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut state.compound.raw, false, "Use designer");
                    ui.selectable_value(&mut state.compound.raw, true, "Use SQL source");
                    if ui.button("Import from Editor").clicked() {
                        state.compound.text.clone_from(
                            &self.workspace.editor_tabs[self.workspace.active_editor_idx].sql,
                        );
                        state.compound.raw = true;
                        state.page = 1;
                    }
                });
                if state.compound.raw {
                    if ui.add_enabled(!state.query_task.running() && state.compound.parts.is_empty(),egui::Button::new("Map SQL to designer")).on_hover_text("Replace the current design with the SELECT source. The original text stays in SQL source.").clicked(){
                        match import::parse(&state.compound.text,&catalog).and_then(|d|state.restore_design(d,&catalog)){
                            Ok(())=>{state.page=0;state.import_error.clear();},
                            Err(e)=>match state.blocks.map(&state.compound.text){
                                Ok(())=>{state.close_result();state.import_error.clear();},
                                Err(detail)=>state.import_error=format!("{e} {detail}"),
                            },
                        }
                    }
                    if ui.add_enabled(!state.query_task.running(),egui::Button::new("Edit query blocks")).clicked(){
                        match state.blocks.map(&state.compound.text){
                            Ok(())=>{state.close_result();state.import_error.clear();},
                            Err(e)=>state.import_error=e.to_string(),
                        }
                    }
                    if !state.import_error.is_empty(){theme::error_banner(ui,&state.import_error);}
                }
                ui.collapsing("Set operations and subqueries", |ui| {
                    state.compound.edit(ui)
                });
            }
            });
            let validation = state.query(&catalog);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !state.query_task.running() && !state.loading && !pending && validation.is_ok(),
                        egui::Button::new("Run query"),
                    )
                    .clicked()
                {
                    state.run = true;
                }
                ui.weak("Preview up to 500 rows");
                if !state.submitted.is_empty() && validation.as_ref().ok() != Some(&state.submitted)
                {
                    ui.label("Design changed since last run.");
                }
            });
            if state.run
                && let Ok(sql) = &validation
            {
                state.run = false;
                state.submitted = sql.clone();
                state.result = None;
                state.page = 2;
                let sql = sql.clone();
                let sessions = self.sessions.clone();
                state.query_task.start(
                    &self.rt,
                    ctx,
                    spool.observe(async move {
                        let text = select_sql(&sql)?;
                        let live = sessions.get(&sid).await.map_err(|e| e.to_string())?;
                        live.backend
                            .execute_statement(text, 500)
                            .await
                            .map_err(|e| e.to_string())
                    }),
                );
            }
            match state.page {
                0 if state.compound.raw => {
                    ui.add_enabled_ui(!state.query_task.running(),|ui|{
                        if state.blocks.show(ui,&mut state.compound.text){state.close_result();}
                    });
                    None
                }
                0 => render_builder(ui, state, &catalog, &filter),
                1 if pending => None,
                1 => {
                    let mut refresh = false;
                    if let Some(text) = state.sql_file.controls(ui, "sql", true, || {
                        validation
                            .as_ref()
                            .cloned()
                            .map_err(|e| anyhow::anyhow!("{e}"))
                    }) {
                        state.compound = Compound {
                            raw: true,
                            text,
                            ..Default::default()
                        };
                        refresh = true;
                    }
                    if !state.compound.raw
                        && ui.button("Edit generated SQL as source").clicked()
                        && let Ok(text) = state.visual_query(&catalog)
                    {
                        state.compound.raw = true;
                        state.compound.text = text;
                        refresh = true;
                    }
                    if state.compound.raw {
                        refresh |= ui
                            .add(
                                egui::TextEdit::multiline(&mut state.compound.text)
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(6),
                            )
                            .changed();
                    }
                    let final_query = if refresh {
                        state.query(&catalog)
                    } else {
                        validation
                    };
                    match final_query {
                        Ok(sql) => {
                            if ui.button("Copy SQL").clicked() {
                                ctx.copy_text(sql.clone());
                            }
                            egui::ScrollArea::both().show(ui, |ui| {
                                ui.code(sql);
                            });
                        }
                        Err(e) => {
                            ui.label(e.to_string());
                        }
                    }
                    None
                }
                _ => {
                    if let Some(data) = &state.result {
                        ui.label(format!("{} rows · {} ms", data.rows.len(), data.elapsed_ms));
                        if state.page == 2 {
                            let cols = data
                                .columns
                                .iter()
                                .map(|c| c.name.clone())
                                .collect::<Vec<_>>();
                            if ui.button("Copy CSV").clicked() {
                                ctx.copy_text(rows_to_csv(&cols, &data.rows));
                            }
                            render_toad_grid(
                                ui,
                                "builder_result",
                                &cols,
                                &data.rows,
                                &mut self.workspace.grid_sorts,
                                None,
                            );
                        } else {
                            ui.label(&data.message);
                            for msg in &data.warnings {
                                ui.label(msg);
                            }
                        }
                    } else if state.submitted.is_empty() {
                        ui.weak("Run the design to preview its rows.");
                    }
                    if state.page == 3 {
                        ui.code(&state.submitted);
                    }
                    None
                }
            }
        };
        state.catalog = Some(catalog);
        if let Some(sql) = result {
            self.workspace.open_editor("Query Builder", sql);
        }
    }
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Compound {
    raw: bool,
    text: String,
    parts: Vec<(String, String)>,
}
impl Compound {
    const OPS: [&'static str; 6] = [
        "UNION",
        "UNION ALL",
        "INTERSECT",
        "MINUS",
        "EXISTS",
        "NOT EXISTS",
    ];
    fn compose(&self, base: &str) -> Result<String> {
        let valid = |s: &str| select_sql(s).map(str::to_owned).map_err(anyhow::Error::msg);
        let mut sql = valid(base)?;
        for (op, query) in &self.parts {
            ensure!(Self::OPS.contains(&op.as_str()), "Unknown set operation");
            let other = valid(query)?;
            sql = if op.ends_with("EXISTS") {
                format!("SELECT q.* FROM (\n{sql}\n) q WHERE {op} (\n{other}\n)")
            } else {
                format!("SELECT * FROM (\n{sql}\n)\n{op}\nSELECT * FROM (\n{other}\n)")
            };
        }
        Ok(format!("{sql};"))
    }
    fn edit(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add query").clicked() {
                self.parts.push(("UNION ALL".into(), String::new()));
            }
            ui.weak("EXISTS can reference the preceding result as q.");
        });
        let mut remove = None;
        let mut swap = None;
        let count = self.parts.len();
        egui::ScrollArea::vertical()
            .id_salt("set-operations")
            .max_height(182.)
            .show(ui, |ui| {
                for (i, (op, text)) in self.parts.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            egui::ComboBox::from_id_salt("combine")
                                .selected_text(op.as_str())
                                .show_ui(ui, |ui| {
                                    for key in Self::OPS {
                                        ui.selectable_value(op, key.into(), key);
                                    }
                                });
                            if ui
                                .add_enabled(i > 0, egui::Button::new("Move up"))
                                .clicked()
                            {
                                swap = Some((i, i - 1));
                            }
                            if ui
                                .add_enabled(i + 1 < count, egui::Button::new("Move down"))
                                .clicked()
                            {
                                swap = Some((i, i + 1));
                            }
                            if ui.button("Remove").clicked() {
                                remove = Some(i);
                            }
                        });
                        ui.add(
                            egui::TextEdit::multiline(text)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(3)
                                .hint_text("SELECT …"),
                        );
                    });
                }
            });
        if let Some(i) = remove {
            self.parts.remove(i);
        } else if let Some((i, j)) = swap {
            self.parts.swap(i, j);
        }
    }
}
fn diagram_view(c: &Catalog, filter: &str, neighbors: bool, keys: bool) -> Catalog {
    let mut view = Catalog {
        owner: c.owner.clone(),
        ..Default::default()
    };
    let mut names = c
        .tables
        .keys()
        .filter(|n| n.to_uppercase().contains(filter))
        .collect::<BTreeSet<_>>();
    if neighbors {
        for r in &c.relations {
            if r.from.to_uppercase().contains(filter) || r.to.to_uppercase().contains(filter) {
                names.insert(&r.from);
                names.insert(&r.to);
            }
        }
    }
    for r in &c.relations {
        if names.contains(&r.from) && names.contains(&r.to) {
            view.relations.push(r.clone());
        }
    }
    for name in names {
        if let Some(cols) = c.tables.get(name) {
            let columns = cols
                .iter()
                .filter(|col| {
                    !keys
                        || col.primary
                        || c.relations.iter().any(|r| {
                            r.columns.iter().any(|(a, b)| {
                                (&r.from == name && a == &col.name)
                                    || (&r.to == name && b == &col.name)
                            })
                        })
                })
                .cloned()
                .collect();
            view.tables.insert(name.clone(), columns);
        }
    }
    view
}
fn diagram_svg(c: &Catalog, positions: &BTreeMap<String, Vec2>) -> Result<String> {
    use super::tool_files::{svg_card, svg_edge, svg_head};
    ensure!(!c.tables.is_empty(), "No tables to export.");
    let mut size = vec2(1., 1.);
    let mut cards = BTreeMap::new();
    for (name, cols) in &c.tables {
        let pos = positions
            .get(name)
            .ok_or_else(|| anyhow::anyhow!("Wait for the layout to finish."))?;
        let rect = Rect::from_min_size(pos.to_pos2(), vec2(224., 30. + cols.len() as f32 * 24.));
        size = size.max(rect.max.to_vec2() + vec2(40., 30.));
        cards.insert(name, rect);
    }
    let mut xml = svg_head(size);
    for r in &c.relations {
        if let (Some(a), Some(b)) = (cards.get(&r.from), cards.get(&r.to)) {
            let p = a.right_center();
            let q = if a.right() < b.left() {
                b.left_center()
            } else {
                b.right_center()
            };
            let elbow = if p.x < q.x && q.x == b.left() {
                (p.x + q.x) / 2.
            } else {
                p.x.max(q.x) + 20.
            };
            svg_edge(&mut xml, &[p, pos2(elbow, p.y), pos2(elbow, q.y), q]);
        }
    }
    for (name, cols) in &c.tables {
        let mut lines = vec![name.clone()];
        lines.extend(cols.iter().map(|col| {
            format!(
                "{}{}   {}",
                if col.primary { "PK  " } else { "" },
                col.name,
                col.data_type
            )
        }));
        svg_card(&mut xml, cards[name], &lines);
    }
    Ok(xml + "</svg>")
}

fn relations(c: &Catalog, f: &str) -> Vec<Vec<serde_json::Value>> {
    c.relations
        .iter()
        .filter(|r| r.from.to_uppercase().contains(f) || r.to.to_uppercase().contains(f))
        .flat_map(|r| {
            r.columns.iter().map(move |(a, b)| {
                [&r.name, &r.from, a, &r.to, b]
                    .map(|s| serde_json::Value::from(s.as_str()))
                    .to_vec()
            })
        })
        .collect()
}
fn graph(c: &Catalog, f: &str) -> String {
    let mut dot = String::from("digraph schema {\n");
    for name in c.tables.keys().filter(|n| n.to_uppercase().contains(f)) {
        let _ = writeln!(dot, "  {name:?};");
    }
    for r in &c.relations {
        if r.from.to_uppercase().contains(f) && r.to.to_uppercase().contains(f) {
            let _ = writeln!(dot, "  {:?} -> {:?} [label={:?}];", r.from, r.to, r.name);
        }
    }
    dot.push('}');
    dot
}

fn render_builder(
    ui: &mut egui::Ui,
    state: &mut Design,
    catalog: &Catalog,
    filter: &str,
) -> Option<String> {
    let mut send_to_editor = false;
    egui::ScrollArea::vertical()
        .id_salt("visual-query-builder")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::ComboBox::from_id_salt("query-add-table")
                .selected_text("Add table")
                .show_ui(ui, |ui| {
                    for name in catalog
                        .tables
                        .keys()
                        .filter(|name| name.to_uppercase().contains(filter))
                    {
                        let next=QueryTable::create(name,&state.tables,catalog);
                        if ui
                            .add(egui::Button::new(next.key()).frame(false))
                            .clicked()
                        {
                            state.tables.push(next);
                            let index = state.tables.len() - 1;
                            if let Some(condition) = catalog
                                .relations
                                .iter()
                                .find_map(|key| join_condition(key, &state.tables, index))
                            {
                                state.tables[index].condition = condition;
                            }
                            ui.close();
                        }
                    }
                });
            let mut remove = None;
            for index in 0..state.tables.len() {
                let name = state.tables[index].key().to_owned();
                let conditions = catalog
                    .relations
                    .iter()
                    .filter_map(|key| {
                        Some((
                            key.name.as_str(),
                            join_condition(key, &state.tables, index)?,
                        ))
                    })
                    .collect::<Vec<_>>();
                let table = &mut state.tables[index];
                ui.push_id((&name, "query-table"), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong(format!("{name} · t{}", index + 1));
                        if index > 0 {
                            egui::ComboBox::from_id_salt("type")
                                .selected_text(table.join_kind.label())
                                .show_ui(ui, |ui| {
                                    for kind in JoinKind::ALL {
                                        ui.selectable_value(
                                            &mut table.join_kind,
                                            kind,
                                            kind.label(),
                                        );
                                    }
                                });
                            if table.join_kind != JoinKind::Cross && !conditions.is_empty() {
                                egui::ComboBox::from_id_salt("relationship")
                                    .selected_text("Foreign key")
                                    .show_ui(ui, |ui| {
                                        for (label, condition) in conditions {
                                            if ui
                                                .selectable_label(
                                                    table.condition == condition,
                                                    label,
                                                )
                                                .clicked()
                                            {
                                                table.condition = condition;
                                                ui.close();
                                            }
                                        }
                                    });
                            }
                        }
                        if ui.small_button("Remove").clicked() {
                            remove = Some(index);
                        }
                    });
                    if index > 0 && table.join_kind != JoinKind::Cross {
                        ui.add(
                            theme::text_field(&mut table.condition)
                                .hint_text("ON condition")
                                .desired_width(ui.available_width()),
                        );
                    }
                    ui.collapsing("Select columns", |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for column in &catalog.tables[&table.name] {
                                let key = (name.clone(), column.name.clone());
                                let selected = state.selected_columns.contains(&key);
                                if ui
                                    .selectable_label(selected, &column.name)
                                    .on_hover_text(&column.data_type)
                                    .clicked()
                                {
                                    if selected {
                                        state.selected_columns.remove(&key);
                                    } else {
                                        state.selected_columns.insert(key);
                                    }
                                }
                            }
                        });
                    });
                    ui.separator();
                });
            }
            if let Some(index) = remove {
                let removed = state.tables.remove(index);
                state
                    .selected_columns
                    .retain(|(name, _)| name != removed.key());
                state.projections.retain(|(name,_),_|name!=removed.key());
                state.projection_order.retain(|(name,_)|name!=removed.key());
                state.builder_positions.remove(removed.key());
                for index in 1..state.tables.len() {
                    state.tables[index].condition = catalog
                        .relations
                        .iter()
                        .find_map(|key| join_condition(key, &state.tables, index))
                        .unwrap_or_default();
                }
            }
            if state.tables.len() > 1 {
                ui.collapsing("Join diagram", |ui| {
                    let tables = state
                        .tables
                        .iter()
                        .filter_map(|table| {
                            Some((table.key().to_string(), catalog.tables.get(&table.name)?.clone()))
                        })
                        .collect::<BTreeMap<_, _>>();
                    let mut relations=vec![];
                    for (i,t) in state.tables.iter().enumerate().skip(1){
                        for fk in &catalog.relations{
                            if join_condition(fk,&state.tables,i).as_deref()!=Some(t.condition.as_str()){continue;}
                            let forward=fk.from==t.name;
                            let other=if forward{&fk.to}else{&fk.from};
                            if let Some(prev)=state.tables[..i].iter().find(|x|&x.name==other){
                                let (from,to)=if forward{(t,prev)}else{(prev,t)};
                                relations.push(ForeignKey{from:from.key().into(),to:to.key().into(),..fk.clone()});
                            }
                        }
                    }
                    let selection = Catalog {
                        owner: catalog.owner.clone(),
                        tables,
                        relations,
                    };
                    let palette = theme::ThemeTokens::of(ui);
                    ui.allocate_ui(vec2(ui.available_width(), 240.), |ui| {
                        ui.set_max_height(240.);
                        draw_diagram(ui, palette, &selection, &mut state.builder_positions, "");
                    });
                });
            }
            ui.checkbox(&mut state.distinct, "Distinct rows");
            state
                .projections
                .retain(|k, _| state.selected_columns.contains(k));
            if !state.selected_columns.is_empty() {
                ui.collapsing("Aggregates and column aliases", |ui| {
                    for key in &state.selected_columns {
                        let (func, alias) = state.projections.entry(key.clone()).or_default();
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("{}.{}", key.0, key.1));
                            egui::ComboBox::from_id_salt(("agg", key))
                                .selected_text(if func.is_empty() {
                                    "None"
                                } else {
                                    func.as_str()
                                })
                                .show_ui(ui, |ui| {
                                    for f in AGG {
                                        ui.selectable_value(
                                            func,
                                            f.into(),
                                            if f.is_empty() { "None" } else { f },
                                        );
                                    }
                                });
                            ui.add(theme::text_field(alias).hint_text("Column alias"));
                        });
                    }
                });
            }
            for (label, value) in [
                ("WHERE", &mut state.where_clause),
                ("GROUP BY (automatic for aggregates)", &mut state.group_by),
                ("HAVING", &mut state.having),
                ("ORDER BY", &mut state.order_by),
                ("Row limit", &mut state.limit),
            ] {
                ui.label(label);
                ui.add(theme::text_field(value).desired_width(ui.available_width()));
            }
            let validation = state.query(catalog);
            if validation.as_ref().ok() != Some(&state.sql) {
                state.sql.clear();
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(validation.is_ok(), egui::Button::new("Generate SQL"))
                    .clicked()
                    && let Ok(sql) = &validation
                {
                    state.sql.clone_from(sql);
                }
                send_to_editor = ui
                    .add_enabled(validation.is_ok(), egui::Button::new("Open in Editor"))
                    .clicked();
                if let Err(error) = &validation {
                    ui.label(error.to_string());
                }
            });
            ui.add(
                egui::TextEdit::multiline(&mut state.sql.as_str())
                    .code_editor()
                    .desired_rows(8)
                    .desired_width(f32::INFINITY),
            );
        });
    send_to_editor.then(|| state.query(catalog).ok()).flatten()
}

fn card_text(
    painter: &egui::Painter,
    bounds: Rect,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap.max_width = bounds.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.layout_job(job);
    painter.with_clip_rect(bounds).galley(
        pos2(bounds.left(), bounds.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

fn draw_diagram(
    ui: &mut egui::Ui,
    palette: theme::ThemeTokens,
    catalog: &Catalog,
    positions: &mut BTreeMap<String, Vec2>,
    filter: &str,
) {
    let tables = catalog
        .tables
        .iter()
        .filter(|(name, _)| name.to_uppercase().contains(filter))
        .collect::<Vec<_>>();
    if tables.is_empty() {
        ui.label("No tables in this view.");
        return;
    }
    let width = 224.;
    let header = 30.;
    let row_height = 24.;
    let pad = 26.;
    let columns_per_row = ((ui.available_width() - pad) / (width + pad * 2.))
        .floor()
        .clamp(1., 5.) as usize;
    let mut origin_y = pad;
    for chunk in tables.chunks(columns_per_row) {
        for (column, (name, _)) in chunk.iter().enumerate() {
            positions
                .entry((*name).clone())
                .or_insert(vec2(pad + column as f32 * (width + pad * 2.), origin_y));
        }
        let max_rows = chunk
            .iter()
            .map(|(_, columns)| columns.len())
            .max()
            .unwrap_or(0);
        origin_y += header + max_rows as f32 * row_height + pad * 2.;
    }
    let size = tables.iter().fold(
        vec2(ui.available_width(), ui.available_height()),
        |area, (name, cols)| {
            area.max(
                positions[*name] + vec2(width + pad, header + row_height * cols.len() as f32 + pad),
            )
        },
    );
    egui::ScrollArea::both()
        .id_salt("schema-designer-canvas")
        .show(ui, |ui| {
            let (canvas, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let painter = ui.painter_at(canvas);
            painter.rect_filled(canvas, 6., palette.bg_content);
            let mut cards = BTreeMap::new();
            for (name, columns) in &tables {
                let offset = positions.get_mut(*name).expect("diagram table position");
                let dimensions = vec2(width, header + columns.len() as f32 * row_height);
                let rect = Rect::from_min_size(canvas.min + *offset, dimensions);
                let title = Rect::from_min_size(rect.min, vec2(width, header));
                let response = ui.interact(
                    title,
                    ui.scope_id().with(("erd-table", name)),
                    egui::Sense::drag(),
                );
                if response.dragged() {
                    *offset = (*offset + response.drag_delta()).max(vec2(8., 8.));
                    ui.ctx().request_repaint();
                }
                response.on_hover_text(*name);
                cards.insert(name.as_str(), rect);
            }
            for key in &catalog.relations {
                let (Some(from), Some(to)) =
                    (cards.get(key.from.as_str()), cards.get(key.to.as_str()))
                else {
                    continue;
                };
                for (source_column, destination) in &key.columns {
                    let row = |table: &str, column: &str| {
                        catalog.tables[table]
                            .iter()
                            .position(|item| item.name == column)
                    };
                    let (Some(left), Some(right)) =
                        (row(&key.from, source_column), row(&key.to, destination))
                    else {
                        continue;
                    };
                    let from_y = from.top() + header + (left as f32 + 0.5) * row_height;
                    let to_y = to.top() + header + (right as f32 + 0.5) * row_height;
                    let ports = if from.right() < to.left() {
                        (from.right(), to.left())
                    } else if to.right() < from.left() {
                        (from.left(), to.right())
                    } else {
                        (from.right(), to.right())
                    };
                    let elbow = if ports.0 == from.right() && ports.1 == to.right() {
                        ports.0.max(ports.1) + 20.
                    } else {
                        (ports.0 + ports.1) * 0.5
                    };
                    painter.add(egui::Shape::line(
                        vec![
                            pos2(ports.0, from_y),
                            pos2(elbow, from_y),
                            pos2(elbow, to_y),
                            pos2(ports.1, to_y),
                        ],
                        egui::Stroke::new(1.25, palette.info),
                    ));
                }
            }
            let border = egui::Stroke::new(1., palette.border_hairline);
            for (name, columns) in tables {
                let card = cards[name.as_str()];
                let title = Rect::from_min_size(card.min, vec2(width, header));
                painter.add(ui.visuals().popup_shadow.as_shape(card, 6));
                painter.rect_filled(card, 6., palette.bg_sidebar);
                painter.rect_filled(
                    title,
                    egui::CornerRadius {
                        nw: 6,
                        ne: 6,
                        sw: 0,
                        se: 0,
                    },
                    palette.bg_chrome,
                );
                painter.hline(title.x_range(), title.bottom(), border);
                painter.rect_stroke(card, 6., border, egui::StrokeKind::Inside);
                card_text(
                    &painter,
                    title.shrink2(vec2(10., 0.)),
                    name,
                    theme::heading_font(13.),
                    palette.text_primary,
                );
                for (index, column) in columns.iter().enumerate() {
                    let row = Rect::from_min_size(
                        title.left_bottom() + vec2(0., index as f32 * row_height),
                        vec2(width, row_height),
                    );
                    if index % 2 != 0 {
                        painter.rect_filled(row.shrink2(vec2(1., 0.)), 0., palette.stripe);
                    }
                    let foreign = catalog.relations.iter().any(|key| {
                        key.from == *name
                            && key.columns.iter().any(|(item, _)| item == &column.name)
                    });
                    let badge = match (column.primary, foreign) {
                        (true, true) => "PK/FK",
                        (true, false) => "PK",
                        (false, true) => "FK",
                        _ => "",
                    };
                    if !badge.is_empty() {
                        let badge_rect = Rect::from_center_size(
                            Pos2::new(row.left() + 26., row.center().y),
                            vec2(37., 16.),
                        );
                        painter.rect_filled(badge_rect, 4., palette.selection);
                        painter.text(
                            badge_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            badge,
                            theme::heading_font(9.),
                            palette.info,
                        );
                    }
                    let label = Rect::from_min_max(row.min + vec2(52., 0.), row.max - vec2(8., 0.));
                    card_text(
                        &painter,
                        label,
                        &column.name,
                        egui::FontId::monospace(12.5),
                        palette.text_primary,
                    );
                    ui.interact(
                        row,
                        ui.scope_id().with(("erd-column", name, index)),
                        egui::Sense::hover(),
                    )
                    .on_hover_text(format!("{}  {}", column.name, column.data_type));
                }
            }
        });
}

#[cfg(test)]
pub(super) async fn oracle_design_fixture(
    db: &dyn crate::db::OracleBackend,
    id: &str,
) -> Result<()> {
    let master = format!("P_{id}");
    let child = format!("C_{id}");
    db.execute_statement(&format!("create table {master}(k number primary key)"), 1)
        .await?;
    db.execute_statement(
        &format!("create table {child}(fk number references {master}(k))"),
        1,
    )
    .await?;
    db.execute_statement(&format!("insert into {master} values (42)"), 1)
        .await?;
    db.execute_statement(&format!("insert into {child} values (42)"), 1)
        .await?;
    let catalog = db.schema_catalog("VOAD_QA").await?;
    let mut s = Design {
        tables: [&master, &child]
            .map(|name| QueryTable {
                name: name.clone(),
                ..Default::default()
            })
            .into(),
        ..Default::default()
    };
    let fk = catalog
        .relations
        .iter()
        .find(|r| r.from == child && r.to == master)
        .unwrap();
    assert_eq!(relations(&catalog, &master).len(), 1);
    assert!(graph(&catalog, id).contains(&format!("{child:?} -> {master:?}")));
    s.tables[1].condition = join_condition(fk, &s.tables, 1).unwrap();
    s.selected_columns.insert((master.clone(), "K".into()));
    let view = diagram_view(&catalog, &master, true, true);
    assert_eq!(view.tables.len(), 2);
    let part = format!("SELECT k FROM {master}");
    for (op, expected) in [
        ("UNION", 1),
        ("UNION ALL", 2),
        ("MINUS", 0),
        ("INTERSECT", 1),
        ("NOT EXISTS", 0),
        ("EXISTS", 1),
    ] {
        let cmp = Compound {
            parts: vec![(op.into(), part.clone())],
            ..Default::default()
        };
        let sql = cmp.compose(&part)?;
        let actual = db.execute_statement(select_sql(&sql).unwrap(), 500).await?;
        assert_eq!(actual.rows.len(), expected, "{op}");
    }
    let data = db
        .execute_statement(select_sql(&s.query(&catalog)?).unwrap(), 500)
        .await?;
    assert_eq!(data.rows[0][0], 42);
    let sql = format!("select k from {master} where k=42");
    let plan = db.explain_plan(&sql).await?;
    let candidate = db
        .explain_plan(&format!(
            "select /*+ FIRST_ROWS(10) */ k from {master} where k=42"
        ))
        .await?;
    assert!(plan.nodes.len() > 1 && candidate.nodes.len() > 1);
    assert!(plan.nodes.iter().any(|n| n.depth > 0 && n.id > 0));
    assert!(plan.dbms_xplan_text.contains("SELECT STATEMENT"));
    assert!(
        db.explain_plan("select * from VOAD_NO_SUCH_TABLE")
            .await
            .is_err()
    );
    db.rollback().await?;
    for name in [child, master] {
        db.execute_statement(&format!("drop table {name} purge"), 1)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn generates_a_live_catalog_join_and_rejects_missing_conditions() {
        use crate::db::OracleBackend;
        let db = crate::db::sandbox::OracleSandbox::open("HR", false).unwrap();
        let catalog = db.schema_catalog("HR").await.unwrap();
        let view = diagram_view(&catalog, "EMPLOYEES", true, true);
        assert!(view.tables.contains_key("DEPARTMENTS"));
        assert!(diagram_svg(&view, &BTreeMap::new()).is_err());
        let layout = view
            .tables
            .keys()
            .enumerate()
            .map(|(i, k)| (k.clone(), vec2(12. + 300. * i as f32, 20.)))
            .collect();
        let svg = diagram_svg(&view, &layout).unwrap();
        assert!(svg.contains("<polyline") && svg.contains("EMPLOYEES"));
        assert!(roxmltree::Document::parse(&svg).is_ok());
        let mut cmp = Compound {
            raw: true,
            text: "select 1 from dual".into(),
            parts: vec![("UNION".into(), "delete from t".into())],
        };
        assert!(cmp.compose(&cmp.text).is_err());
        cmp.parts[0] = ("bad".into(), "select 1 from dual".into());
        assert!(cmp.compose(&cmp.text).is_err());
        assert!(catalog.tables["EMPLOYEES"][0].primary);
        let mut s = Design {
            tables: vec![
                QueryTable {
                    name: "EMPLOYEES".into(),
                    ..Default::default()
                },
                QueryTable {
                    name: "DEPARTMENTS".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert!(s.query(&catalog).is_err());
        s.tables[1].condition = catalog
            .relations
            .iter()
            .find_map(|key| join_condition(key, &s.tables, 1))
            .unwrap();
        s.selected_columns
            .insert(("DEPARTMENTS".into(), "DEPARTMENT_NAME".into()));
        let sql = s.query(&catalog).unwrap();
        assert!(sql.contains("t1.\"DEPARTMENT_ID\" = t2.\"DEPARTMENT_ID\""));
        assert!(!db.execute_statement(&sql, 2).await.unwrap().rows.is_empty());
        let key = ("EMPLOYEES".into(), "EMPLOYEE_ID".into());
        s.selected_columns.insert(key.clone());
        s.projections
            .insert(key, ("COUNT".into(), "Employees".into()));
        s.having = "COUNT(*) > 0".into();
        s.limit = "1".into();
        s.distinct = true;
        let sql = s.query(&catalog).unwrap();
        assert!(sql.contains("GROUP BY t2.") && sql.contains("DISTINCT") && sql.contains("HAVING"));
        assert_eq!(db.execute_statement(&sql, 2).await.unwrap().rows.len(), 1);
        let persisted = serde_json::to_string(&s.saved()).unwrap();
        let mut other = Design::default();
        other
            .restore_design(serde_json::from_str(&persisted).unwrap(), &catalog)
            .unwrap();
        assert_eq!(other.query(&catalog).unwrap(), sql);
        assert!(other.result.is_none() && !other.run);
        assert!(
            other
                .restore_design(s.saved(), &Catalog::default())
                .is_err()
        );
        assert_eq!(other.query(&catalog).unwrap(), sql);
        s.limit = "0".into();
        assert!(s.query(&catalog).is_err());
    }
}
