//! Privilege previews live only in the originating connection. Oracle DDL
//! commits independently, so never replay a failed or interrupted batch.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Default, Debug)]
pub(super) struct Progress {
    applied: AtomicUsize,
    stop: AtomicBool,
}

#[derive(Default, Debug)]
pub(super) struct Batch {
    statements: Vec<String>,
    open: bool,
    cloning: bool,
    pub refresh_accounts: bool,
    running: bool,
    progress: Arc<Progress>,
    outcome: Option<Result<(), String>>,
    pub refresh: bool,
}

impl Batch {
    pub fn can_clone(&self) -> bool {
        self.statements.is_empty() && !self.running
    }
    pub fn review_clone(&mut self, plan: Vec<String>) {
        if self.can_clone() && !plan.is_empty() {
            self.cloning = true;
            self.open = true;
            self.statements = plan;
        }
    }
    pub fn locked(&self) -> bool {
        self.running || ((self.open || self.cloning) && self.outcome.is_none())
    }
    pub fn review(&mut self, statements: Vec<String>) {
        if self.running || (self.cloning && self.outcome.is_none()) {
            return;
        }
        if self.outcome.is_some() {
            let refresh = self.refresh;
            *self = Self::default();
            self.refresh = refresh;
        }
        for sql in statements {
            if self.statements.last() != Some(&sql) {
                self.statements.push(sql);
            }
        }
        self.open = true;
    }

    pub fn toolbar(&mut self, ui: &mut egui::Ui) {
        if self.statements.is_empty() {
            return;
        }
        let label = if self.running {
            "Applying"
        } else if self.outcome.is_some() {
            "Results"
        } else {
            "Review SQL"
        };
        if ui
            .button(format!("{label} ({})", self.statements.len()))
            .clicked()
        {
            self.open = true;
        }
    }

    pub fn finish(&mut self, outcome: Result<(), String>) -> String {
        self.running = false;
        self.outcome = Some(outcome);
        self.refresh = true;
        self.refresh_accounts = self.cloning;
        self.summary()
    }

    fn summary(&self) -> String {
        let done = self.progress.applied.load(Ordering::Acquire);
        let count = self.statements.len();
        let status = if matches!(self.outcome, Some(Err(_))) {
            "Stopped on error"
        } else if done == count {
            "Completed"
        } else if self.outcome.is_some() {
            "Cancelled"
        } else if self.progress.stop.load(Ordering::Acquire) {
            "Stopping after current statement"
        } else {
            "Applying changes"
        };
        format!("{status} · {done} of {count} applied")
    }

    fn preview(&mut self, ctx: &egui::Context, sid: &str, editable: bool) -> bool {
        if !self.open {
            return false;
        }
        let mut open = true;
        let mut clear = false;
        let mut apply = false;
        let mut remove = None;
        let finished = self.outcome.is_some();
        let done = self.progress.applied.load(Ordering::Acquire);
        super::design::window(if self.cloning{"Clone account or role"}else{"Object privileges"})
            .id(egui::Id::unique(("privilege_batch",sid)))
            .open(&mut open)
            .default_width(ctx.content_rect().width().min(720.)*0.85)
            .show(ctx,|ui|{
                if self.running || finished {ui.strong(self.summary());}
                else {ui.strong("Review SQL before applying");}
                ui.label("Oracle commits DDL separately, including pending work on this connection. Stopping skips the remaining statements.");
                ui.separator();
                egui::ScrollArea::vertical().max_height(ctx.content_rect().height()*0.48).show(ui,|ui|{
                    for (i,sql) in self.statements.iter().enumerate(){
                        ui.horizontal(|ui|{
                            ui.strong(format!("{}.",i+1));
                            if i<done {ui.label("Applied");}
                            else if i==done && matches!(self.outcome,Some(Err(_))) {ui.label("Error · check grants before retrying");}
                            else if finished {ui.label("Not run");}
                            else if self.running {ui.label(if i==done{"Running"}else{"Waiting"});}
                            else if !self.cloning && ui.small_button("Remove").clicked(){remove=Some(i);}
                        });
                        ui.add(egui::Label::new(egui::RichText::new(sql).monospace()).wrap().selectable(true));
                        if i==done && let Some(Err(error))=&self.outcome {ui.colored_label(ui.visuals().error_fg_color,error);}
                        ui.separator();
                    }
                });
                ui.horizontal_wrapped(|ui|{
                    if self.running {
                        if ui.add_enabled(!self.progress.stop.load(Ordering::Acquire),egui::Button::new("Stop after current")).clicked(){
                            self.progress.stop.store(true,Ordering::Release);
                        }
                    } else if finished {
                        clear=ui.button("Done").clicked();
                    } else {
                        apply=ui.add_enabled(editable,egui::Button::new(format!("Apply ({})",self.statements.len()))).clicked();
                        if !self.cloning && ui.button("Add more").clicked(){self.open=false;}
                        clear=ui.button("Cancel").clicked();
                    }
                    if ui.button("Copy SQL").clicked(){
                        ctx.copy_text(self.statements.iter().map(|s|if s.ends_with(';'){format!("{s}\n/")}else{format!("{s};")}).collect::<Vec<_>>().join("\n"));
                    }
                });
            });
        if let Some(i) = remove {
            self.statements.remove(i);
            apply = false;
        }
        if clear || self.statements.is_empty() {
            *self = Self::default();
            return false;
        }
        if !open && self.cloning && !self.running && !finished {
            *self = Self::default();
            return false;
        }
        self.open &= open;
        apply && self.open && editable && !self.running && !finished
    }
}

async fn execute(
    db: &dyn crate::db::OracleBackend,
    sql: &[String],
    progress: &Progress,
    mut notify: impl FnMut(),
) -> Result<(), String> {
    for statement in sql {
        if progress.stop.load(Ordering::Acquire) {
            break;
        }
        db.execute_statement(statement, 1)
            .await
            .map_err(|e| format!("{e:#}"))?;
        progress.applied.fetch_add(1, Ordering::Release);
        notify();
    }
    Ok(())
}

impl VoadApp {
    pub(super) fn privilege_preview(&mut self, ctx: &egui::Context) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        let editable = self
            .active_session()
            .is_some_and(|s| !s.read_only && !s.is_sandbox)
            && !self.workspace.busy
            && self.workspace.sb_confirmation.is_none()
            && self.workspace.sb_manage.is_none();
        let batch = &mut self.workspace.sb_batch;
        if !batch.preview(ctx, &sid, editable) {
            return;
        }
        batch.running = true;
        self.workspace.busy = true;
        let progress = batch.progress.clone();
        let statements = batch.statements.clone();
        let sessions = self.sessions.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let result = async {
                let live = sessions.get(&sid).await.map_err(|e| e.to_string())?;
                {
                    let info = live.info.read().await;
                    if info.read_only || info.is_sandbox {
                        return Err("A writable Oracle connection is required.".into());
                    }
                }
                execute(live.backend.as_ref(), &statements, &progress, || {
                    ctx.request_repaint()
                })
                .await
            }
            .await;
            let _ = tx.send(AsyncMsg::Workspace(
                sid,
                WorkspaceMsg::PrivilegesDone(result),
            ));
            ctx.request_repaint();
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn review_buttons_in_compact_and_wide_windows() {
        for (width, theme) in [
            (680., egui::Visuals::light()),
            (1240., egui::Visuals::dark()),
        ] {
            let ctx = egui::Context::default();
            ctx.set_visuals(theme);
            let mut batch = Batch::default();
            let frame = |batch: &mut Batch, events, editable| {
                let mut apply = false;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 480.),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        apply = batch.preview(ui.ctx(), "qa", editable);
                    },
                );
                out.textures_delta.clear();
                let visible = out
                    .shapes
                    .into_iter()
                    .filter_map(|s| {
                        if let egui::Shape::Text(t) = s.shape {
                            let p = t.visual_bounding_rect().center();
                            if s.clip_rect.contains(p) {
                                return Some((t.galley.text().to_owned(), p));
                            }
                        }
                        None
                    })
                    .collect::<Vec<_>>();
                (apply, visible)
            };
            let click = |batch: &mut Batch, label: &str, editable: bool| {
                for _ in 0..3 {
                    frame(batch, vec![], editable);
                }
                let (_, visible) = frame(batch, vec![], editable);
                let pos = visible
                    .iter()
                    .find(|(name, _)| name == label)
                    .unwrap_or_else(|| panic!("{label} not visible: {visible:?}"))
                    .1;
                let pointer = |pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(
                    batch,
                    vec![egui::Event::PointerMoved(pos), pointer(true)],
                    editable,
                );
                frame(batch, vec![pointer(false)], editable).0
            };
            let pair = vec![
                "GRANT UPDATE ON A TO Q".to_string(),
                "GRANT UPDATE ON B TO Q".to_string(),
            ];
            batch.review(pair.clone());
            assert!(!click(&mut batch, "Apply (2)", false));
            assert!(!click(&mut batch, "Remove", true));
            assert_eq!(batch.statements, [pair[1].clone()]);
            assert!(!click(&mut batch, "Add more", true));
            assert!(!batch.open);
            batch.review(vec![pair[0].clone()]);
            assert!(click(&mut batch, "Apply (2)", true));
            batch.running = true;
            assert!(!click(&mut batch, "Stop after current", true));
            assert!(batch.progress.stop.load(Ordering::Acquire));
            batch.finish(Ok(()));
            assert!(!click(&mut batch, "Done", true));
            batch.review(pair);
            assert!(!click(&mut batch, "Cancel", true));
            assert!(batch.statements.is_empty());
            let clone_plan = vec![
                "CREATE ROLE R".to_string(),
                "GRANT CREATE SESSION TO R".to_string(),
            ];
            batch.review_clone(clone_plan.clone());
            batch.review(vec!["GRANT DELETE ON T TO R".into()]);
            assert_eq!(batch.statements, clone_plan);
            let (_, visible) = frame(&mut batch, vec![], true);
            assert!(
                !visible
                    .iter()
                    .any(|(name, _)| matches!(name.as_str(), "Remove" | "Add more"))
            );
            assert!(!click(&mut batch, "Cancel", true));
            assert!(batch.can_clone());
        }
    }
    use super::*;
    #[test]
    fn batch_is_connection_local_and_never_replays_results() {
        let mut a = Batch::default();
        let b = Batch::default();
        a.review(vec!["A".into(), "B".into()]);
        a.review(vec!["B".into()]);
        assert_eq!(a.statements, ["A", "B"]);
        a.running = true;
        a.review(vec!["C".into()]);
        assert_eq!(a.statements.len(), 2);
        a.progress.applied.store(1, Ordering::Release);
        assert_eq!(
            a.finish(Err("ORA-00942".into())),
            "Stopped on error · 1 of 2 applied"
        );
        assert!(b.statements.is_empty());
        a.review(vec!["C".into()]);
        assert_eq!(a.statements, ["C"]);
        assert_eq!(a.progress.applied.load(Ordering::Acquire), 0);
    }

    #[tokio::test]
    #[ignore = "Disposable VOAD_QA with VOAD_AUX and nested VOAD_PARENT"]
    async fn oracle_schema_batch_verified() -> anyhow::Result<()> {
        let (app, _) = super::super::tests::make_app();
        let mut req = super::super::tests::oracle_request()?;
        assert_eq!(req.user, "VOAD_QA");
        req.read_only = false;
        let session = app.sessions.connect(req).await?;
        let live = app.sessions.get(&session.session_id).await?;
        let db = live.backend.as_ref();
        let tables = ["VOAD_BATCH_43A", "VOAD_BATCH_43B"];
        let cols = (1..=520).map(|i| format!("C{i}")).collect::<Vec<_>>();
        let role = db
            .get_browser_detail("VOAD_QA", "ROLE", "VOAD_PARENT")
            .await?;
        let grants = role
            .tabs
            .iter()
            .find(|t| t.tab_id == "role_grants")
            .unwrap();
        assert!(
            grants
                .rows
                .iter()
                .any(|r| r[5] == "VOAD_CHILD → VOAD_GRANDCHILD"),
            "{:?}",
            grants.rows
        );
        let reverse = db
            .get_browser_detail("VOAD_QA", "ROLE", "VOAD_GRANDCHILD")
            .await?;
        let to = reverse
            .tabs
            .iter()
            .find(|t| t.tab_id == "granted_to")
            .unwrap();
        anyhow::ensure!(
            to.rows
                .iter()
                .any(|r| r[5] == "VOAD_CHILD → VOAD_PARENT → VOAD_LIMITED"),
            "{:?}",
            to.rows
        );
        for a in super::super::schema_actions::object_actions("VOAD_QA", "ROLE", "VOAD_PARENT") {
            if let super::super::schema_actions::Action::Query("Inherited system privileges", sql) =
                a
            {
                let rows = db.execute_statement(&sql, 100).await?.rows;
                anyhow::ensure!(
                    rows.iter()
                        .any(|r| r[0] == "VOAD_GRANDCHILD" && r[1] == "CREATE PROCEDURE")
                );
            }
        }
        for t in tables {
            db.execute_statement(
                &format!(
                    "CREATE TABLE {t} ({})",
                    cols.iter()
                        .map(|n| format!("{n} NUMBER"))
                        .collect::<Vec<_>>()
                        .join(",")
                ),
                1,
            )
            .await?;
        }
        let grant = tables.map(|t| format!("GRANT SELECT, INSERT ON {t} TO VOAD_AUX"));
        let revoke = tables.map(|t| format!("REVOKE SELECT, INSERT ON {t} FROM VOAD_AUX"));
        let count = "SELECT TABLE_NAME,PRIVILEGE FROM USER_TAB_PRIVS_MADE WHERE GRANTEE='VOAD_AUX' AND TABLE_NAME IN ('VOAD_BATCH_43A','VOAD_BATCH_43B')";
        let progress = Progress::default();
        let broken = [
            grant[0].clone(),
            "GRANT SELECT ON VOAD_MISSING_43 TO VOAD_AUX".into(),
            grant[1].clone(),
        ];
        let error = execute(db, &broken, &progress, || {}).await.unwrap_err();
        assert!(error.contains("00942"), "{error}");
        assert_eq!(progress.applied.load(Ordering::Acquire), 1);
        assert_eq!(db.execute_statement(count, 10).await?.rows.len(), 2);
        execute(db, &grant, &Progress::default(), || {})
            .await
            .unwrap();
        assert_eq!(db.execute_statement(count, 10).await?.rows.len(), 4);
        let stop = Progress::default();
        execute(db, &revoke, &stop, || {
            stop.stop.store(true, Ordering::Release)
        })
        .await
        .unwrap();
        let left = db.execute_statement(count, 10).await?.rows;
        assert_eq!(left.len(), 2);
        assert!(left.iter().all(|row| row[0] == tables[1]));
        execute(db, &revoke[1..], &Progress::default(), || {})
            .await
            .unwrap();
        assert!(db.execute_statement(count, 10).await?.rows.is_empty());
        db.execute_statement(
            &format!(
                "GRANT UPDATE ({}) ON {} TO VOAD_AUX",
                cols.join(","),
                tables[0]
            ),
            1,
        )
        .await?;
        let detail = db.get_browser_detail("VOAD_QA", "TABLE", tables[0]).await?;
        for id in ["columns", "grants"] {
            let page = detail.tabs.iter().find(|t| t.tab_id == id).unwrap();
            assert_eq!(page.rows.len(), 520, "{id} {:?}", page.text);
            let index = page
                .columns
                .iter()
                .position(|c| c.name == "COLUMN_NAME")
                .unwrap();
            assert!(page.rows.iter().any(|r| r[index] == "C520"));
        }
        for t in tables {
            db.execute_statement(&format!("DROP TABLE {t} PURGE"), 1)
                .await?;
        }
        Ok(())
    }
}
