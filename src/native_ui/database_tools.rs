use super::*;
use crate::db::database_tools::{self as tools, FieldKind, Output, Plan, Values};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct State {
    forms: BTreeMap<String, Form>,
}
struct Form {
    values: Values,
    operation: String,
    pending: Option<Plan>,
    request: u64,
    running: bool,
    cancel: Option<tokio::sync::watch::Sender<bool>>,
    result: Option<Result<Output, String>>,
    save_path: String,
    save_status: Option<String>,
}

impl State {
    pub(super) fn receive(&mut self, id: &str, request: u64, result: Result<Output, String>) {
        if let Some(form) = self.forms.get_mut(id)
            && form.request == request
        {
            form.running = false;
            form.cancel = None;
            form.result = Some(result);
        }
    }
}

impl VoadApp {
    pub(super) fn open_database_tool(&mut self, id: &str) {
        let Some(definition) = tools::definition(id) else {
            return;
        };
        self.workspace
            .database_tools
            .forms
            .entry(id.into())
            .or_insert_with(|| Form {
                values: definition.defaults(&self.workspace.editor_schema),
                operation: definition.operations[0].into(),
                pending: None,
                request: 0,
                running: false,
                cancel: None,
                result: None,
                save_path: String::new(),
                save_status: None,
            });
    }

    pub(super) fn render_database_tools(&mut self, ctx: &egui::Context) {
        let connected = self.active_session_id.clone();
        let available = self.active_sessions.clone();
        let read_only = self
            .active_session()
            .is_none_or(|session| session.read_only);
        let ids = self
            .workspace
            .database_tools
            .forms
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        let mut run = None;
        for id in ids {
            let Some(definition) = tools::definition(&id) else {
                continue;
            };
            let form = self.workspace.database_tools.forms.get_mut(&id).unwrap();
            let mut open = true;
            let mut start = None;
            egui::Window::new(definition.title)
                .id(egui::Id::unique(("database-operation",&connected,&id)))
                .open(&mut open).default_size([760.,620.]).resizable(true)
                .show(ctx,|ui|{
                    ui.add_enabled_ui(!form.running,|ui|{
                        let mut edited=false;
                        egui::ScrollArea::vertical().max_height(280.).id_salt("fields").show(ui,|ui|{
                            egui::Grid::new("parameters").num_columns(2).spacing([12.,10.]).show(ui,|ui|{
                                for field in &definition.fields {
                                    ui.label(field.label);
                                    let value=form.values.entry(field.key.into()).or_default();
                                    match field.kind {
                                        FieldKind::Choice(choices)=>{
                                            egui::ComboBox::from_id_salt(field.key).selected_text(value.as_str()).show_ui(ui,|ui|{
                                                for choice in choices {edited|=ui.selectable_value(value,(*choice).into(),*choice).changed();}
                                            });
                                        }
                                        FieldKind::Sql=>{edited|=ui.add(egui::TextEdit::multiline(value).code_editor().desired_rows(3).desired_width(420.)).changed();}
                                        FieldKind::Password=>{edited|=ui.add(theme::text_field(value).password(true).desired_width(420.)).changed();}
                                        FieldKind::Text=>{edited|=ui.add(theme::text_field(value).desired_width(420.)).changed();}
                                    }
                                    ui.end_row();
                                }
                                if id=="mCompareDatabases" {
                                    ui.label("Target connection");
                                    let selected=form.values.entry("target_session".into()).or_default();
                                    let label=available.iter().find(|session|&session.session_id==selected)
                                        .map(|session|format!("{}@{}",session.user,session.database)).unwrap_or_else(||"Choose a connection".into());
                                    egui::ComboBox::from_id_salt("target-session").selected_text(label).show_ui(ui,|ui|{
                                        for session in &available {
                                            if Some(&session.session_id)!=connected.as_ref() {
                                                edited|=ui.selectable_value(selected,session.session_id.clone(),format!("{}@{}",session.user,session.database)).changed();
                                            }
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                        });
                        ui.horizontal_wrapped(|ui|{
                            egui::ComboBox::from_id_salt("operation").selected_text(&form.operation).show_ui(ui,|ui|{
                                for operation in definition.operations {edited|=ui.selectable_value(&mut form.operation,(*operation).into(),*operation).changed();}
                            });
                            if edited {form.pending=None;form.result=None;form.save_status=None;}
                            if ui.add_enabled(connected.is_some(),theme::primary_button(ui,"Run")).clicked() {
                                match definition.build(&form.values,&form.operation) {
                                    Ok(plan) if read_only && plan.mutates()=>form.result=Some(Err("This operation requires a writable connection.".into())),
                                    Ok(plan) if plan.mutates()=>{form.result=None;form.pending=Some(plan);},
                                    Ok(plan)=>start=Some(plan),
                                    Err(error)=>form.result=Some(Err(error.to_string())),
                                }
                            }
                            if form.running {ui.spinner();ui.label("Running…");}
                        });
                        if let Some(plan)=form.pending.as_ref() {
                            ui.separator();
                            ui.strong("Review database changes");
                            ui.label("Oracle DDL can commit the current transaction. Multi-step operations can complete partially.");
                            egui::ScrollArea::vertical().id_salt("review-sql").max_height(150.).show(ui,|ui|{let mut preview=plan.preview();
                            for field in &definition.fields {
                                if matches!(field.kind,FieldKind::Password) && let Some(secret)=form.values.get(field.key) && !secret.is_empty() {
                                    preview=preview.replace(secret,"[redacted]");
                                }
                            }
                            ui.code(preview);});
                            let mut confirm=false;let mut cancel=false;
                            ui.horizontal(|ui|{confirm=ui.button("Confirm and execute").clicked();cancel=ui.button("Cancel").clicked();});
                            if confirm {start=form.pending.take();}
                            if cancel {form.pending=None;}
                        }
                    });
                    if form.running && ui.button("Cancel operation").clicked()
                        && let Some(cancel)=&form.cancel {cancel.send_replace(true);}
                    ui.separator();
                    if let Some(result)=&form.result {
                        match result {
                            Err(error)=>theme::error_banner(ui,error),
                            Ok(output)=>{
                                if id=="dxbbProjectLucy" && ui.button("Open Spotlight Cloud").clicked() {
                                    ctx.open_url(egui::OpenUrl::new_tab(output.text.clone()));
                                }
                                egui::ScrollArea::both().id_salt("operation-results").max_height(240.).show(ui,|ui|{
                                    if !output.text.is_empty() {ui.monospace(&output.text);}
                                    for (index,(caption,result)) in output.grids.iter().enumerate() {
                                        ui.strong(caption);
                                        let columns=result.columns.iter().map(|column|column.name.clone()).collect::<Vec<_>>();
                                        render_toad_grid(ui,&format!("database-{id}-{index}"),&columns,&result.rows,&mut self.workspace.grid_sorts,None);
                                    }
                                });
                                if let Some(document)=&output.document {
                                    ui.horizontal(|ui|{
                                        ui.add(theme::text_field(&mut form.save_path).hint_text("Output file path").desired_width(300.));
                                        if ui.add_enabled(!form.save_path.trim().is_empty(),egui::Button::new("Save new file")).clicked(){
                                            form.save_status=Some(match tools::save_new(&form.save_path,document.as_bytes()){
                                                Ok(())=>"File saved.".into(),Err(error)=>error.to_string(),
                                            });
                                        }
                                        if ui.button("Copy").clicked(){ctx.copy_text(document.clone());}
                                    });
                                    if let Some(status)=&form.save_status {ui.label(status);}
                                }
                            }
                        }
                    }
                });
            if let Some(plan) = start {
                static REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                form.request = REQUEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                form.running = true;
                form.result = None;
                let (sender, cancel) = tokio::sync::watch::channel(false);
                form.cancel = Some(sender);
                run = Some((
                    id.clone(),
                    form.request,
                    form.values.get("target_session").cloned(),
                    plan,
                    cancel,
                ));
            }
            if !open {
                self.workspace.database_tools.forms.remove(&id);
            }
        }
        if let Some((id, request, target, plan, cancel)) = run
            && let Some(sid) = connected
        {
            let (sessions, tx, ctx) = (self.sessions.clone(), self.tx.clone(), ctx.clone());
            let store = self.store.clone();
            self.rt.spawn(async move {
                let result = tools::with_cancel(cancel, async {
                    let source = sessions.get(&sid).await?;
                    let read_only = source.info.read().await.read_only;
                    let mut result = if let Plan::CompareDatabases(kinds) = plan {
                        let target =
                            target.ok_or_else(|| anyhow::anyhow!("Select a target connection"))?;
                        anyhow::ensure!(target != sid, "Select two different connections");
                        let target = sessions.get(&target).await?;
                        tools::compare_databases(
                            source.backend.as_ref(),
                            target.backend.as_ref(),
                            &kinds,
                        )
                        .await?
                    } else {
                        tools::run(source.backend.as_ref(), plan, read_only).await?
                    };
                    if id == "bbCXMetricsHistory"
                        && let Some((_, grid)) = result.grids.first_mut()
                    {
                        let mut history: Vec<Vec<serde_json::Value>> =
                            store.load_tool_setting("code_metrics_history");
                        history.extend(grid.rows.clone());
                        if history.len() > 1000 {
                            history = history.split_off(history.len() - 1000);
                        }
                        store.save_tool_setting("code_metrics_history", &history)?;
                        grid.rows = history;
                    }
                    Ok::<_, anyhow::Error>(result)
                })
                .await
                .map_err(|error| format!("{error:#}"));
                let _ = tx.send(AsyncMsg::Workspace(
                    sid,
                    WorkspaceMsg::DatabaseTool(id, request, result),
                ));
                ctx.request_repaint();
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn all_workflow_forms_render_and_reject_stale_results() {
        let (mut app, ctx) = super::super::tests::make_app();
        app.show_login_modal = false;
        let inventory = include_str!("../../docs/toad_database_menu_inventory.tsv");
        let ids = inventory
            .lines()
            .skip(1)
            .filter_map(|row| {
                let fields = row.split('\t').collect::<Vec<_>>();
                tools::definition(fields[2]).is_some().then_some(fields[2])
            })
            .collect::<Vec<_>>();
        assert_eq!(ids.len(), 97);
        for dark in [true, false] {
            theme::apply_theme(&ctx, dark);
            for id in &ids {
                app.workspace.database_tools.forms.clear();
                app.open_database_tool(id);
                let form = app.workspace.database_tools.forms.get_mut(*id).unwrap();
                form.request = 12;
                app.workspace
                    .database_tools
                    .receive(id, 11, Err("stale".into()));
                assert!(app.workspace.database_tools.forms[*id].result.is_none());
                for size in [egui::vec2(680., 480.), egui::vec2(1440., 900.)] {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            ..Default::default()
                        },
                        |ui| app.render_database_tools(ui.ctx()),
                    );
                    output.textures_delta.clear();
                    assert!(!output.shapes.is_empty(), "{id}");
                    assert!(
                        output
                            .shapes
                            .iter()
                            .all(|shape| shape.clip_rect.is_finite()),
                        "{id}"
                    );
                }
                app.workspace
                    .database_tools
                    .receive(id, 12, Err("current error".into()));
                assert!(
                    app.workspace.database_tools.forms[*id]
                        .result
                        .as_ref()
                        .unwrap()
                        .is_err()
                );
            }
        }
    }
}
