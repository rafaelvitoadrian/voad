use super::{AsyncMsg, VoadApp, egui, theme, tns, toad_icons};
use crate::models::{
    ConnectAs, ConnectMethod, ConnectRequest, DirectProtocol, DirectTargetType, SavedConnection,
    TnsEntry,
};
use egui_extras::{Column, TableBuilder};
use std::collections::BTreeSet;

const HEADERS: [&str; 7] = [
    "User",
    "Database",
    "Last Connect",
    "Auto Connect",
    "Save Pwd",
    "Alias",
    "Favorite",
];
const ROLES: [ConnectAs; 7] = [
    ConnectAs::Normal,
    ConnectAs::SysASM,
    ConnectAs::SysBackup,
    ConnectAs::SysDBA,
    ConnectAs::SysDG,
    ConnectAs::SysKM,
    ConnectAs::SysOper,
];

#[derive(Default)]
pub(super) struct LoginUi {
    pub testing: bool,
    pub status_is_error: bool,
    initialized: bool,
    auto_queue: std::collections::VecDeque<String>,
    aliases: Vec<TnsEntry>,
    more: bool,
    sort: Option<(usize, bool)>,
    group: Option<usize>,
    dialog: Option<LoginDialog>,
}

enum LoginRowAction {
    Connect,
    Test,
    Edit,
    Delete,
    Copy,
}

enum LoginDialog {
    Record(Box<Record>),
    Bulk(Box<Bulk>),
    Delete(String),
    Transfer {
        export: bool,
        path: String,
        passphrase: String,
        include_passwords: bool,
    },
    Order(Vec<SavedConnection>),
}

struct Record {
    req: ConnectRequest,
    more: bool,
    connect: bool,
    details: LoginDetails,
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
struct LoginDetails {
    fields: Vec<(String, String)>,
    run_action: bool,
    action: String,
    parameters: String,
}

impl LoginDetails {
    fn read(notes: &str) -> Self {
        serde_json::from_str(notes).unwrap_or_else(|_| Self {
            fields: serde_json::from_str(notes).unwrap_or_default(),
            ..Self::default()
        })
    }
}

pub(super) struct LoginAction {
    sql: String,
    settings: crate::db::editor::Settings,
}

impl LoginAction {
    fn from_details(details: LoginDetails) -> anyhow::Result<Self> {
        let path = std::path::PathBuf::from(details.action.trim());
        anyhow::ensure!(
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("sql")),
            "Select a .sql action file."
        );
        let sql = std::fs::read_to_string(&path)?;
        anyhow::ensure!(!sql.trim().is_empty(), "The SQL action file is empty.");
        let mut settings = crate::db::editor::Settings {
            script_path: Some(path),
            ..Default::default()
        };
        if !details.parameters.trim().is_empty() {
            let params = std::fs::File::open(details.parameters.trim())?;
            settings.substitutions =
                serde_json::from_reader::<_, std::collections::BTreeMap<String, String>>(params)?
                    .into_iter()
                    .map(|(name, value)| (name.to_ascii_uppercase(), value))
                    .collect();
        }
        Ok(Self { sql, settings })
    }

    pub(super) async fn run(self, backend: &dyn crate::db::OracleBackend) -> String {
        let (_sender, cancel) = tokio::sync::watch::channel(false);
        let (report, _) =
            crate::db::editor::run_script(backend, &self.sql, &self.settings, cancel).await;
        format!(
            "Login action finished. {} statements, {} errors.",
            report.statements.len(),
            report.error_count
        )
    }
}

struct Bulk {
    req: ConnectRequest,
    filter: String,
    hide_saved: bool,
    selected: BTreeSet<String>,
    from: Option<String>,
    to: Option<String>,
}

pub(super) fn blank_login(save_password: bool) -> ConnectRequest {
    let mut saved = SavedConnection::default();
    saved.user.clear();
    saved.database.clear();
    saved.alias.clear();
    saved.host.clear();
    saved.service_name.clear();
    saved.sid.clear();
    saved.color.clear();
    saved.save_password = save_password;
    let mut req = ConnectRequest::from(saved);
    req.connection_id = None;
    req
}

macro_rules! login_icon {
    ($name:literal) => {
        (
            concat!("bytes://login_", $name, ".png"),
            include_bytes!(concat!("../../assets/toad/icons/login_", $name, ".png")) as &[u8],
        )
    };
}

fn icon(ui: &mut egui::Ui, asset: (&'static str, &'static [u8]), tip: &str) -> egui::Response {
    ui.add(
        egui::Button::image(toad_icons::img(asset, 16.))
            .frame(false)
            .min_size(egui::vec2(22., 21.)),
    )
    .on_hover_text(tip)
}

fn arrow(
    ui: &mut egui::Ui,
    along: egui::Vec2,
    count: usize,
    enabled: bool,
    label: &str,
) -> egui::Response {
    let response = ui.add_enabled(
        enabled,
        egui::Button::new("").min_size(egui::vec2(21., 20.)),
    );
    let across = egui::vec2(-along.y, along.x);
    for index in 0..count {
        let center =
            response.rect.center() + along * (index as f32 * 5. - (count - 1) as f32 * 2.5);
        let color = ui.style().interact(&response).fg_stroke.color;
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                center - along * 2. + across * 3.,
                center + along * 2.,
                center - along * 2. - across * 3.,
            ],
            color,
            egui::Stroke::NONE,
        ));
    }
    response.on_hover_text(label)
}

fn text(ui: &mut egui::Ui, label: &str, value: &mut String, password: bool) {
    let label = ui.label(label);
    ui.add(
        theme::text_field(value)
            .password(password)
            .desired_width(f32::INFINITY),
    )
    .labelled_by(label.id);
    ui.add_space(6.);
}

fn box_frame(ui: &egui::Ui) -> egui::Frame {
    let palette = theme::ThemeTokens::of(ui);
    egui::Frame::new()
        .fill(palette.bg_chrome)
        .stroke(egui::Stroke::new(1., palette.border_hairline))
        .inner_margin(9)
        .corner_radius(6)
}

fn login_form(ui: &mut egui::Ui, req: &mut ConnectRequest, aliases: &[TnsEntry], more: &mut bool) {
    text(ui, "User:", &mut req.user, false);
    text(ui, "Password:", &mut req.password, true);
    ui.add_space(3.);
    ui.horizontal(|ui| {
        for (method, label) in [
            (ConnectMethod::Tns, "TNS"),
            (ConnectMethod::Direct, "Direct"),
            (ConnectMethod::Ldap, "LDAP"),
        ] {
            ui.selectable_value(&mut req.method, method, label);
        }
    });
    box_frame(ui).show(ui, |ui| {
        match req.method {
            ConnectMethod::Tns => {
                ui.label("Database:");
                ui.horizontal(|ui| {
                    ui.add(
                        theme::text_field(&mut req.database)
                            .desired_width((ui.available_width() - 26.).max(30.)),
                    );
                    egui::ComboBox::from_id_salt("tns-aliases")
                        .width(16.)
                        .selected_text("")
                        .show_ui(ui, |ui| {
                            for entry in aliases {
                                ui.selectable_value(
                                    &mut req.database,
                                    entry.alias.clone(),
                                    &entry.alias,
                                );
                            }
                        });
                });
                if let Some(entry) = aliases
                    .iter()
                    .find(|entry| entry.alias.eq_ignore_ascii_case(&req.database))
                    && ui.link("Send to Direct tab").clicked()
                {
                    req.host.clone_from(&entry.host);
                    req.port = entry.port;
                    req.service_name.clone_from(&entry.service_name);
                    req.sid.clone_from(&entry.sid);
                    req.target_type = if entry.service_name.is_empty() {
                        DirectTargetType::Sid
                    } else {
                        DirectTargetType::ServiceName
                    };
                    req.protocol = if entry.protocol.eq_ignore_ascii_case("TCPS") {
                        DirectProtocol::TCPS
                    } else {
                        DirectProtocol::TCP
                    };
                    req.method = ConnectMethod::Direct;
                }
            }
            ConnectMethod::Direct => {
                ui.horizontal_top(|ui| {
                    let host_width = (ui.available_width() - 73.).max(66.);
                    ui.vertical(|ui| {
                        ui.label("Host:");
                        ui.add(theme::text_field(&mut req.host).desired_width(host_width));
                    });
                    ui.vertical(|ui| {
                        ui.label("Port:");
                        ui.add_sized(
                            [60., theme::CONTROL_HEIGHT],
                            egui::DragValue::new(&mut req.port).range(1..=65535),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.radio_value(
                        &mut req.target_type,
                        DirectTargetType::ServiceName,
                        "Service Name:",
                    );
                    ui.radio_value(&mut req.target_type, DirectTargetType::Sid, "SID:");
                });
                let target = if req.target_type == DirectTargetType::ServiceName {
                    &mut req.service_name
                } else {
                    &mut req.sid
                };
                ui.horizontal(|ui| {
                    ui.add(
                        theme::text_field(target)
                            .desired_width((ui.available_width() - 37.).max(55.)),
                    );
                    if ui.link(if *more { "less" } else { "more" }).clicked() {
                        *more = !*more;
                    }
                });
                if *more {
                    ui.horizontal(|ui| {
                        ui.label("Protocol:");
                        ui.selectable_value(&mut req.protocol, DirectProtocol::TCP, "TCP");
                        ui.selectable_value(&mut req.protocol, DirectProtocol::TCPS, "TCPS");
                    });
                    text(ui, "Instance Name:", &mut req.instance_name, false);
                    if req.protocol == DirectProtocol::TCPS {
                        text(ui, "Wallet Path:", &mut req.wallet_path, false);
                    }
                }
            }
            ConnectMethod::Ldap => {
                text(ui, "Database:", &mut req.ldap_descriptor, false);
                ui.label("Alias from ldap.ora or host:port/service");
            }
            ConnectMethod::Sandbox => {
                ui.label("ORCL_SANDBOX");
            }
        }
    });
    ui.add_space(6.);
    ui.label("Connect as:");
    ui.horizontal(|ui| {
        roles(ui, &mut req.connect_as);
        ui.add_enabled(
            false,
            egui::Button::image_and_text(toad_icons::img(toad_icons::NEW_CONN, 16.), "SSH…"),
        )
        .on_disabled_hover_text("SSH tunneling is unavailable in the native Thin client.");
    });
}

fn roles(ui: &mut egui::Ui, role: &mut ConnectAs) {
    egui::ComboBox::from_id_salt("connect-role")
        .width(132.)
        .selected_text(role.as_str())
        .show_ui(ui, |ui| {
            for candidate in ROLES {
                ui.selectable_value(role, candidate, candidate.as_str());
            }
        });
}

fn color_picker(ui: &mut egui::Ui, color: &mut String) {
    ui.horizontal(|ui| {
        let swatch = if color.is_empty() {
            "None"
        } else {
            color.as_str()
        };
        egui::ComboBox::from_id_salt("record-color")
            .width(119.)
            .selected_text(swatch)
            .show_ui(ui, |ui| {
                for (label, value) in [
                    ("None", ""),
                    ("Blue", "#0078d7"),
                    ("Green", "#16823a"),
                    ("Yellow", "#bd7b00"),
                    ("Red", "#bf3333"),
                    ("Purple", "#7052a4"),
                ] {
                    ui.selectable_value(color, value.into(), label);
                }
            });
        if ui.button("Suggest").clicked() {
            let colors = ["#0078d7", "#16823a", "#bd7b00", "#bf3333", "#7052a4"];
            let next = colors
                .iter()
                .position(|c| *c == color)
                .map_or(0, |i| (i + 1) % colors.len());
            *color = colors[next].into();
        }
    });
}

fn value(row: &SavedConnection, column: usize) -> &str {
    match column {
        0 => &row.user,
        1 => &row.database,
        2 => row.last_connect.as_deref().unwrap_or_default(),
        3 => {
            if row.auto_connect {
                "Yes"
            } else {
                "No"
            }
        }
        4 => {
            if row.save_password {
                "Yes"
            } else {
                "No"
            }
        }
        5 => &row.alias,
        _ => {
            if row.favorite {
                "Yes"
            } else {
                "No"
            }
        }
    }
}

fn validate(req: &ConnectRequest) -> anyhow::Result<()> {
    anyhow::ensure!(!req.user.trim().is_empty(), "User is required.");
    match req.method {
        ConnectMethod::Tns => anyhow::ensure!(
            !req.database.trim().is_empty(),
            "Select or enter a TNS database."
        ),
        ConnectMethod::Direct => {
            anyhow::ensure!(
                !req.host.trim().is_empty() && req.port > 0,
                "Enter a host and a port from 1 to 65535."
            );
            let target = if req.target_type == DirectTargetType::Sid {
                &req.sid
            } else {
                &req.service_name
            };
            anyhow::ensure!(!target.trim().is_empty(), "Enter a Service Name or SID.");
        }
        ConnectMethod::Ldap => anyhow::ensure!(
            !req.ldap_descriptor.trim().is_empty(),
            "Enter the LDAP connect descriptor."
        ),
        ConnectMethod::Sandbox => {}
    }
    Ok(())
}

impl VoadApp {
    pub(super) fn sort_login_connections(&mut self) {
        self.active_sessions.sort_by_key(|session| {
            self.saved_connections
                .iter()
                .position(|record| {
                    record.user.eq_ignore_ascii_case(&session.user)
                        && record.database.eq_ignore_ascii_case(&session.database)
                })
                .unwrap_or(usize::MAX)
        });
    }

    pub(super) fn refresh_logins(&mut self) {
        match self.store.list_connections() {
            Ok(rows) => self.saved_connections = rows,
            Err(e) => self.set_login_status(e.to_string(), true),
        }
        self.login_ui.aliases = tns::load_tns_entries();
    }

    pub(super) fn select_login(&mut self, id: &str) {
        self.set_login_status(String::new(), false);
        match self.store.get_connection(id) {
            Ok(Some(record)) => self.login_req = record.into(),
            Ok(None) => self.set_login_status("The login record no longer exists.".into(), true),
            Err(e) => {
                if let Some(record) = self.saved_connections.iter().find(|r| r.id == id) {
                    self.login_req = record.clone().into();
                }
                self.set_login_status(e.to_string(), true);
            }
        }
    }

    fn save_login(
        &mut self,
        req: &ConnectRequest,
        details: &LoginDetails,
    ) -> anyhow::Result<SavedConnection> {
        validate(req)?;
        let mut record = req.saved_record();
        if let Some(existing) = self.saved_connections.iter().find(|r| r.id == record.id) {
            record.last_connect.clone_from(&existing.last_connect);
            record.relative_position = existing.relative_position;
            if record.password.is_empty()
                && existing.user == record.user
                && existing.database.eq_ignore_ascii_case(&record.database)
                && existing.method == record.method
                && existing.protocol == record.protocol
            {
                record
                    .encrypted_password
                    .clone_from(&existing.encrypted_password);
            }
        }
        record.custom_notes = serde_json::to_string(details)?;
        let saved = self.store.upsert_connection(record)?;
        self.refresh_logins();
        self.select_login(&saved.id);
        self.set_login_status("Login record saved.".into(), false);
        Ok(saved)
    }

    pub(super) fn set_login_status(&mut self, message: String, is_error: bool) {
        self.login_status = message;
        self.login_ui.status_is_error = is_error;
    }

    fn test_login(&mut self, ctx: &egui::Context, req: ConnectRequest) {
        if self.login_ui.testing {
            return;
        }
        if let Err(e) = validate(&req) {
            self.set_login_status(e.to_string(), true);
            return;
        }
        self.login_ui.testing = true;
        self.set_login_status("Testing connection…".into(), false);
        let tx = self.tx.clone();
        let sessions = self.sessions.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let message = sessions.test_connection(req).await
                .map(|info| format!("Connection test passed for {}@{}", info.user, info.database))
                .map_err(|e| format!("Connection test failed. {e}"));
            let _ = tx.send(AsyncMsg::LoginTestDone(message));
            ctx.request_repaint();
        });
    }

    fn ping_login(&mut self, ctx: &egui::Context) {
        let req = &self.login_req;
        let (target, host, port) = match req.method {
            ConnectMethod::Direct => (
                req.direct_database(),
                Some(req.host.clone()),
                Some(req.port),
            ),
            ConnectMethod::Ldap => {
                self.set_login_status("Use Test Connections for LDAP descriptors.".into(), false);
                return;
            }
            _ => (req.database.clone(), None, None),
        };
        self.set_login_status(format!("Pinging {target}…"), false);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let result = tns::tnsping(&target, host.as_deref(), port).await;
            let _ = tx.send(AsyncMsg::TnsPingDone(result.message));
            ctx.request_repaint();
        });
    }

    fn launch_login(&mut self, ctx: &egui::Context, req: ConnectRequest) {
        match validate(&req) {
            Ok(()) => self.connect_request(ctx, req),
            Err(e) => self.set_login_status(e.to_string(), true),
        }
    }

    pub(super) fn login_action(&self, req: &ConnectRequest) -> anyhow::Result<Option<LoginAction>> {
        let record = req.saved_record();
        self.saved_connections
            .iter()
            .find(|saved| {
                saved.id == record.id
                    && saved.user == record.user
                    && saved.method == record.method
                    && saved.database.eq_ignore_ascii_case(&record.database)
            })
            .map(|saved| LoginDetails::read(&saved.custom_notes))
            .filter(|details| details.run_action)
            .map(LoginAction::from_details)
            .transpose()
    }

    pub(super) fn render_database_login(&mut self, ctx: &egui::Context) {
        if !self.login_ui.initialized {
            self.login_ui.initialized = true;
            self.refresh_logins();
            self.login_ui.auto_queue = self
                .saved_connections
                .iter()
                .filter(|r| r.auto_connect && r.save_password && r.encrypted_password.is_some())
                .map(|r| r.id.clone())
                .collect();
            if let Some(recent) = self
                .saved_connections
                .iter()
                .filter(|r| r.last_connect.is_some())
                .max_by_key(|r| &r.last_connect)
                .map(|r| r.id.clone())
            {
                self.select_login(&recent);
            } else if self.login_req.connection_id.is_none() {
                self.login_req = blank_login(self.options.save_passwords_default);
            }
        }
        if !self.connecting
            && let Some(id) = self.login_ui.auto_queue.pop_front()
        {
            self.select_login(&id);
            if self.login_req.connection_id.as_deref() == Some(&id)
                && !self.login_req.password.is_empty()
            {
                self.launch_login(ctx, self.login_req.clone());
            }
        }
        if !self.show_login_modal {
            return;
        }
        let mut open = true;
        let size = ctx.content_rect().size();
        let width = (size.x - 32.).clamp(300., 920.);
        let height = (size.y - 40.).clamp(270., 625.);
        egui::Window::new("Toad for Oracle Database Login")
            .id(egui::Id::unique("database-login"))
            .title_bar(false)
            .fixed_size(egui::vec2(width, height))
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = egui::vec2(6., 4.);
                ui.horizontal(|ui| {
                    ui.add(toad_icons::img(toad_icons::NEW_CONN, 16.));
                    ui.heading("Database Login");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new("×").frame(false))
                            .on_hover_text("Close")
                            .clicked()
                        {
                            open = false;
                        }
                    });
                });
                ui.add_enabled_ui(!self.connecting && self.login_ui.dialog.is_none(), |ui| {
                    self.login_toolbar(ctx, ui);
                    ui.separator();
                    let feedback = if self.login_ui.status_is_error { 35. } else { 0. };
                    let body_height = (ui.available_height() - 44. - feedback).max(140.);
                    if width >= 700. {
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(width - 240., body_height),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(width - 240.);
                                    self.login_table(ctx, ui, body_height - 12.);
                                },
                            );
                            ui.allocate_ui_with_layout(
                                egui::vec2(230., body_height),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_width(230.);
                                    self.login_details(ui, body_height);
                                },
                            );
                        });
                    } else {
                        let table_height = (body_height * 0.3).max(75.);
                        self.login_table(ctx, ui, table_height);
                        self.login_details(ui, (body_height - table_height - 14.).max(64.));
                    }
                });
                ui.separator();
                if self.login_ui.status_is_error {
                    theme::inline_error(ui, &self.login_status);
                }
                ui.horizontal(|ui| {
                    let status = if self.login_ui.status_is_error || self.login_status.is_empty() {
                        "Oracle Home: Voad Thin"
                    } else {
                        &self.login_status
                    };
                    let status_width = ui.available_width() - 170.;
                    ui.allocate_ui_with_layout(
                        egui::vec2(status_width.max(60.), 22.),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(status_width.max(60.));
                            ui.add(egui::Label::new(status).truncate())
                                .on_hover_text(status);
                        },
                    );
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && !ctx.egui_wants_keyboard_input();
                    if ui
                        .add_enabled(
                            !self.connecting && self.login_ui.dialog.is_none(),
                            theme::primary_button(ui, "Connect").min_size(egui::vec2(83., theme::CONTROL_HEIGHT)),
                        )
                        .clicked()
                        || (enter && self.login_ui.dialog.is_none())
                    {
                        self.launch_login(ctx, self.login_req.clone());
                    }
                    if ui
                        .add_enabled(
                            !self.connecting,
                            egui::Button::new("Close").min_size(egui::vec2(65., theme::CONTROL_HEIGHT)),
                        )
                        .clicked()
                    {
                        self.show_login_modal = false;
                    }
                });
            });
        self.show_login_modal &= open;
        if self.show_login_modal {
            self.render_login_dialog(ctx);
        }
    }

    fn login_details(&mut self, ui: &mut egui::Ui, height: f32) {
        egui::ScrollArea::vertical().id_salt("login-fields")
            .max_height(height).auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                login_form(ui, &mut self.login_req, &self.login_ui.aliases, &mut self.login_ui.more);
                ui.label("Color:");
                color_picker(ui, &mut self.login_req.color);
                let kind = if self.login_req.method == ConnectMethod::Ldap { "ldap" } else { "sqlnet" };
                if ui.button(if kind == "ldap" { "LDAP Editor" } else { "SQLNET Editor" }).clicked() {
                    self.open_login_network_editor(kind);
                }
            });
    }

    fn open_login_network_editor(&mut self, kind: &str) {
        self.tns_kind = kind.to_owned();
        self.tns_content = tns::read_network_file(kind)
            .map(|(_, contents)| contents)
            .unwrap_or_default();
        self.show_tns_editor = true;
    }

    fn login_toolbar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if icon(ui, login_icon!("add"), "Add Login Record").clicked() {
                self.login_ui.dialog = Some(LoginDialog::Record(Box::new(Record {
                    req: blank_login(self.options.save_passwords_default),
                    more: false,
                    connect: false,
                    details: LoginDetails::default(),
                })));
            }
            let dropdown = arrow(ui, egui::Vec2::Y, 1, true, "Add multiple login records");
            egui::Popup::menu(&dropdown).show(|ui| {
                if ui.button("Add Login Records").clicked() {
                    self.login_ui.dialog = Some(LoginDialog::Bulk(Box::new(Bulk {
                        req: blank_login(self.options.save_passwords_default),
                        filter: String::new(),
                        hide_saved: false,
                        selected: BTreeSet::new(),
                        from: None,
                        to: None,
                    })));
                    ui.close();
                }
            });
            ui.add_enabled_ui(self.login_req.connection_id.is_some(), |ui| {
                if icon(ui, login_icon!("edit"), "Edit Login Record").clicked()
                    || icon(ui, login_icon!("fields"), "Edit Custom Columns").clicked()
                {
                    let details = self
                        .saved_connections
                        .iter()
                        .find(|r| Some(&r.id) == self.login_req.connection_id.as_ref())
                        .map(|r| LoginDetails::read(&r.custom_notes))
                        .unwrap_or_default();
                    self.login_ui.dialog = Some(LoginDialog::Record(Box::new(Record {
                        req: self.login_req.clone(),
                        more: false,
                        connect: false,
                        details,
                    })));
                }
                if icon(ui, login_icon!("delete"), "Delete Login Record").clicked()
                    && let Some(id) = self.login_req.connection_id.clone()
                {
                    self.login_ui.dialog = Some(LoginDialog::Delete(id));
                }
            });
            ui.separator();
            if icon(ui, login_icon!("test"), "Test Connections").clicked() {
                self.test_login(ctx, self.login_req.clone());
            }
            if icon(ui, login_icon!("view"), "Change Grid Grouping").clicked() {
                self.login_ui.group = match self.login_ui.group {
                    None => Some(0),
                    Some(0) => Some(1),
                    _ => None,
                };
            }
            if icon(ui, login_icon!("order"), "Connection Bar Button Order").clicked() {
                self.login_ui.dialog = Some(LoginDialog::Order(self.saved_connections.clone()));
            }
            for (export, asset, tip) in [
                (true, login_icon!("export"), "Export Login Records…"),
                (false, login_icon!("import"), "Import Login Records…"),
            ] {
                if icon(ui, asset, tip).clicked() {
                    self.login_ui.dialog = Some(LoginDialog::Transfer {
                        export,
                        path: String::new(),
                        passphrase: String::new(),
                        include_passwords: false,
                    });
                }
            }
            ui.separator();
            if icon(ui, login_icon!("ping"), "TNSPing Server").clicked() {
                self.ping_login(ctx);
            }
            if icon(ui, toad_icons::ED_SQL, "TNSNames Editor").clicked() {
                self.open_login_network_editor("tnsnames");
            }
            if icon(ui, login_icon!("refresh"), "Refresh").clicked() {
                self.refresh_logins();
            }
        });
    }

    fn login_table(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, height: f32) {
        let filter = self.login_filter.to_lowercase();
        let mut records: Vec<_> = self
            .saved_connections
            .iter()
            .filter(|r| {
                [&r.user, &r.database, &r.alias]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&filter))
            })
            .collect();
        if let Some((column, asc)) = self.login_ui.sort {
            records.sort_by(|a, b| {
                let ordering = value(a, column)
                    .to_lowercase()
                    .cmp(&value(b, column).to_lowercase());
                if asc { ordering } else { ordering.reverse() }
            });
        }
        if let Some(column) = self.login_ui.group {
            records.sort_by_key(|r| value(r, column).to_lowercase());
        }
        let mut picked = None;
        let mut connect = false;
        let mut row_action = None;
        let mut flags = None;
        let mut drop_rect = None;
        let mut entries = Vec::new();
        let mut previous_group = None;
        for record in records {
            if let Some(column) = self.login_ui.group {
                let label = value(record, column);
                if previous_group != Some(label) {
                    entries.push((Some(label), None));
                }
                previous_group = Some(label);
            }
            entries.push((None, Some(record)));
        }
        box_frame(ui).inner_margin(1).show(ui, |ui| {
            ui.horizontal(|ui| {
                let label = self.login_ui.group.map_or("Drag a column header here to group", |idx| HEADERS[idx]);
                let search = (ui.available_width() * 0.35).clamp(108., 185.);
                let area = ui.add_sized([(ui.available_width() - search - 37.).max(40.), 27.], egui::Label::new(label).truncate().sense(egui::Sense::click()))
                    .on_hover_text(label);
                drop_rect = Some(area.rect);
                area.context_menu(|ui| {
                    if ui.button("Clear grouping").clicked() { self.login_ui.group = None; ui.close(); }
                });
                ui.add(theme::text_field(&mut self.login_filter).desired_width(search).hint_text("Search logins…"));
                if icon(ui, toad_icons::OBJECT_SEARCH, "Clear search").clicked() { self.login_filter.clear(); }
            });
            egui::Frame::new().fill(ui.visuals().extreme_bg_color).show(ui, |ui| {
                egui::ScrollArea::horizontal().id_salt("login-columns")
                    .auto_shrink([false, true]).show(ui, |ui| {
                    ui.set_min_width(785.);
                    TableBuilder::new(ui).striped(true)
                        .column(Column::exact(17.))
                        .column(Column::initial(90.).at_least(54.).resizable(true))
                        .column(Column::initial(160.).at_least(115.).resizable(true))
                        .column(Column::initial(149.).at_least(125.).resizable(true))
                        .column(Column::exact(101.))
                        .column(Column::exact(72.))
                        .column(Column::initial(110.).resizable(true))
                        .column(Column::exact(63.))
                        .min_scrolled_height(height - 22.).max_scroll_height(height - 22.)
                        .header(28., |mut row| {
                            row.col(|ui| { ui.label("="); });
                            for (column, label) in HEADERS.iter().enumerate() {
                                row.col(|ui| {
                                    let label = match self.login_ui.sort {
                                        Some((idx, up)) if idx == column => format!("{label} {}", if up { "▵" } else { "▿" }),
                                        _ => label.to_string(),
                                    };
                                    let text = egui::RichText::new(label).font(theme::heading_font(12.));
                                    let response = ui.add(egui::Label::new(text).truncate().sense(egui::Sense::click_and_drag()))
                                        .on_hover_text(HEADERS[column]);
                                    if response.clicked() { self.login_ui.sort = Some((column, self.login_ui.sort != Some((column, true)))); }
                                    if response.drag_stopped() && response.interact_pointer_pos().zip(drop_rect).is_some_and(|(p, r)| r.contains(p)) {
                                        self.login_ui.group = Some(column);
                                    }
                                });
                            }
                        }).body(|body| body.rows(25., entries.len(), |mut row| {
                            let (group, record) = entries[row.index()];
                            let selected = record.is_some_and(|r| Some(&r.id) == self.login_req.connection_id.as_ref());
                            row.set_selected(selected);
                            row.col(|ui| {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(16., 19.), egui::Sense::hover());
                                if selected {
                                    let center = rect.center();
                                    ui.painter().add(egui::Shape::convex_polygon(vec![center + egui::vec2(-2., -4.), center + egui::vec2(3., 0.), center + egui::vec2(-2., 4.)], ui.visuals().text_color(), egui::Stroke::NONE));
                                }
                            });
                            for column in 0..HEADERS.len() {
                                row.col(|ui| {
                                    if !ui.is_rect_visible(ui.max_rect()) { return; }
                                    if let Some(r) = record {
                                        if matches!(column, 3 | 4) {
                                            let mut state = if column == 3 { r.auto_connect } else { r.save_password };
                                            if ui.checkbox(&mut state, "").changed() {
                                                flags = Some((r.id.clone(), if column == 4 { state } else { r.save_password }, if column == 3 { state } else { r.auto_connect }));
                                            }
                                        } else {
                                            let caption = if column == 2 {
                                                r.last_connect.as_deref().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                                                    .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M:%S").to_string()).unwrap_or_default()
                                            } else { value(r, column).to_string() };
                                            let response = ui.add_sized([ui.available_width(), 19.], egui::Label::new(&caption).truncate().sense(egui::Sense::click()))
                                                .on_hover_text(caption);
                                            if response.clicked() { picked = Some(r.id.clone()); }
                                            if response.double_clicked() { picked = Some(r.id.clone()); connect = true; }
                                            response.context_menu(|ui| {
                                                for (label, action) in [
                                                    ("Connect", LoginRowAction::Connect),
                                                    ("Test Connection", LoginRowAction::Test),
                                                    ("Edit Login Record…", LoginRowAction::Edit),
                                                    ("Delete Login Record…", LoginRowAction::Delete),
                                                    ("Copy User and Database", LoginRowAction::Copy),
                                                ] {
                                                    if ui.button(label).clicked() {
                                                        row_action = Some((r.id.clone(), action));
                                                        ui.close();
                                                    }
                                                }
                                            });
                                        }
                                    } else if column == 0 {
                                        ui.strong(group.filter(|g| !g.is_empty()).unwrap_or("(empty)"));
                                    }
                                });
                            }
                        }));
                });
            });
        });
        if let Some(id) = picked {
            self.select_login(&id);
            if connect {
                self.launch_login(ctx, self.login_req.clone());
            }
        }
        if let Some((id, action)) = row_action {
            self.select_login(&id);
            match action {
                LoginRowAction::Connect => self.launch_login(ctx, self.login_req.clone()),
                LoginRowAction::Test => self.test_login(ctx, self.login_req.clone()),
                LoginRowAction::Edit => {
                    let details = self.saved_connections.iter().find(|r| r.id == id)
                        .map(|r| LoginDetails::read(&r.custom_notes)).unwrap_or_default();
                    self.login_ui.dialog = Some(LoginDialog::Record(Box::new(Record {
                        req: self.login_req.clone(), more: false, connect: false, details,
                    })));
                }
                LoginRowAction::Delete => self.login_ui.dialog = Some(LoginDialog::Delete(id)),
                LoginRowAction::Copy => ctx.copy_text(format!("{}@{}", self.login_req.user, self.login_req.database)),
            }
        }
        if let Some((id, save, auto)) = flags {
            match self.store.update_login_flags(&id, save, auto) {
                Ok(()) => {
                    self.refresh_logins();
                    if self.login_req.connection_id.as_deref() == Some(&id) {
                        self.login_req.save_password = save;
                        self.login_req.auto_connect = auto;
                    }
                    self.login_status = if save {
                        "Save Password enabled. Connect or Post to save an entered password."
                    } else {
                        "Saved password removed."
                    }
                    .into();
                }
                Err(e) => self.set_login_status(e.to_string(), true),
            }
        }
    }

    fn render_login_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.login_ui.dialog.take() else {
            return;
        };
        let mut keep = true;
        let response = egui::Modal::new(egui::Id::unique("login-subdialog")).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 42.).max(180.))
                .show(ui, |ui| {
            match &mut dialog {
                LoginDialog::Record(record) => keep = self.render_login_record(ctx, ui, record),
                LoginDialog::Bulk(record) => keep = self.render_bulk_logins(ui, record),
                LoginDialog::Delete(id) => {
                    ui.heading("Delete Login Record");
                    ui.label("Remove the selected login record and its saved password?");
                    ui.horizontal(|ui| {
                        if ui.add(theme::destructive_button(ui, "Delete")).clicked() {
                            match self.store.delete_connection(id) {
                                Ok(()) => {
                                    self.login_req =
                                        blank_login(self.options.save_passwords_default);
                                    self.refresh_logins();
                                    self.set_login_status("Login record deleted.".into(), false);
                                    keep = false;
                                }
                                Err(e) => self.set_login_status(e.to_string(), true),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                LoginDialog::Transfer {
                    export,
                    path,
                    passphrase,
                    include_passwords,
                } => {
                    ui.set_width(390.);
                    ui.heading(if *export {
                        "Export Login Records"
                    } else {
                        "Import Login Records"
                    });
                    text(ui, "File:", path, false);
                    if *export {
                        ui.checkbox(include_passwords, "Include encrypted passwords");
                    }
                    if !*export || *include_passwords {
                        text(ui, "Passphrase:", passphrase, true);
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .button(if *export { "Export" } else { "Import" })
                            .clicked()
                        {
                            match self.transfer_logins(
                                *export,
                                path,
                                passphrase,
                                *include_passwords,
                            ) {
                                Ok(count) => {
                                    self.login_status = format!(
                                        "{count} login records {}.",
                                        if *export { "exported" } else { "imported" }
                                    );
                                    keep = false;
                                }
                                Err(e) => self.set_login_status(e.to_string(), true),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                LoginDialog::Order(records) => {
                    ui.set_width(370.);
                    ui.heading("Connection Bar Button Order");
                    let mut swap = None;
                    egui::ScrollArea::vertical()
                        .max_height(300.)
                        .show(ui, |ui| {
                            for (i, row) in records.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    if ui.add_enabled(i > 0, egui::Button::new("↑")).clicked() {
                                        swap = Some((i, i - 1));
                                    }
                                    if ui
                                        .add_enabled(i + 1 < records.len(), egui::Button::new("↓"))
                                        .clicked()
                                    {
                                        swap = Some((i, i + 1));
                                    }
                                    ui.label(format!("{}@{}", row.user, row.database));
                                });
                            }
                        });
                    if let Some((a, b)) = swap {
                        records.swap(a, b);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("OK").clicked() {
                            let ids: Vec<_> = records.iter().map(|r| r.id.clone()).collect();
                            match self.store.reorder_connections(&ids) {
                                Ok(()) => {
                                    self.refresh_logins();
                                    self.sort_login_connections();
                                    keep = false;
                                }
                                Err(e) => self.set_login_status(e.to_string(), true),
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
            }
                });
            if self.login_ui.status_is_error {
                theme::inline_error(ui, &self.login_status);
            } else if !self.login_status.is_empty() {
                theme::status_label(ui, &self.login_status);
            }
        });
        if keep && !response.should_close() {
            self.login_ui.dialog = Some(dialog);
        }
    }

    fn render_login_record(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        record: &mut Record,
    ) -> bool {
        let width = (ctx.content_rect().width() - 44.).clamp(510., 724.);
        ui.set_width(width);
        ui.heading(if record.req.connection_id.is_some() {
            "Edit Login Record"
        } else {
            "Add Login Record"
        });
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(226.);
                login_form(
                    ui,
                    &mut record.req,
                    &self.login_ui.aliases,
                    &mut record.more,
                );
                ui.add_space(6.);
                ui.label("Connect Using:");
                ui.add_enabled(false, egui::Button::new("Voad Oracle Thin"));
                text(ui, "Alias:", &mut record.req.alias, false);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut record.req.save_password, "Save Password");
                    ui.checkbox(&mut record.req.favorite, "Favorite");
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut record.req.auto_connect, "Auto Connect");
                    ui.checkbox(&mut record.req.read_only, "Read Only");
                });
            });
            ui.vertical(|ui| {
                let width = width - 238.;
                ui.set_width(width);
                box_frame(ui).show(ui, |ui| {
                    ui.set_min_height(88.);
                    ui.checkbox(
                        &mut record.details.run_action,
                        "Execute action upon connection",
                    );
                    ui.add_enabled_ui(record.details.run_action, |ui| {
                        text(ui, "Action (.sql):", &mut record.details.action, false);
                        text(
                            ui,
                            "Parameter file (JSON):",
                            &mut record.details.parameters,
                            false,
                        );
                    });
                });
                box_frame(ui).show(ui, |ui| {
                    ui.label("Custom Columns");
                    let mut remove = None;
                    egui::Frame::new()
                        .fill(ui.visuals().extreme_bg_color)
                        .stroke(ui.visuals().widgets.inactive.bg_stroke)
                        .show(ui, |ui| {
                            let field_width = ((ui.available_width() - 35.) * 0.5).max(75.);
                            ui.set_min_height(143.);
                            egui::ScrollArea::vertical()
                                .max_height(133.)
                                .min_scrolled_height(114.)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add_sized([field_width, 20.], egui::Label::new("Name"));
                                        ui.label("Value");
                                    });
                                    for (idx, (name, value)) in
                                        record.details.fields.iter_mut().enumerate()
                                    {
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                theme::text_field(name)
                                                    .desired_width(field_width)
                                                    .hint_text("Name"),
                                            );
                                            ui.add(
                                                theme::text_field(value)
                                                    .desired_width(field_width)
                                                    .hint_text("Value"),
                                            );
                                            if ui
                                                .small_button("×")
                                                .on_hover_text("Remove column")
                                                .clicked()
                                            {
                                                remove = Some(idx);
                                            }
                                        });
                                    }
                                });
                        });
                    if let Some(idx) = remove {
                        record.details.fields.remove(idx);
                    }
                    if ui
                        .small_button("+")
                        .on_hover_text("Add custom column")
                        .clicked()
                    {
                        record.details.fields.push(Default::default());
                    }
                });
                box_frame(ui).show(ui, |ui| {
                    ui.label("Color");
                    color_picker(ui, &mut record.req.color);
                });
            });
        });
        ui.separator();
        let mut keep = true;
        ui.horizontal(|ui| {
            let post = ui.button("Post").clicked();
            if ui
                .add_enabled(!self.login_ui.testing, egui::Button::new("Test"))
                .clicked()
            {
                self.test_login(ctx, record.req.clone());
            }
            ui.add_space((ui.available_width() - 210.).max(0.));
            ui.checkbox(&mut record.connect, "Connect");
            let ok = ui.add(theme::primary_button(ui, "Save")).clicked();
            if ui.button("Cancel").clicked() {
                keep = false;
            }
            if post || ok {
                match self.save_login(&record.req, &record.details) {
                    Ok(saved) => {
                        record.req.connection_id = Some(saved.id);
                        if ok {
                            keep = false;
                            if record.connect {
                                self.launch_login(ctx, record.req.clone());
                            }
                        }
                    }
                    Err(e) => self.set_login_status(e.to_string(), true),
                }
            }
        });
        keep
    }

    fn render_bulk_logins(&mut self, ui: &mut egui::Ui, bulk: &mut Bulk) -> bool {
        ui.set_width(520.);
        ui.heading("Add Login Records");
        let filter = bulk.filter.trim_matches('*').to_lowercase();
        let available: Vec<_> = self
            .login_ui
            .aliases
            .iter()
            .filter(|entry| {
                !bulk.selected.contains(&entry.alias)
                    && entry.alias.to_lowercase().contains(&filter)
                    && !(bulk.hide_saved
                        && self.saved_connections.iter().any(|r| {
                            r.user.eq_ignore_ascii_case(&bulk.req.user)
                                && r.database.eq_ignore_ascii_case(&entry.alias)
                        }))
            })
            .map(|entry| entry.alias.clone())
            .collect();
        let mut keep = true;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(226.);
                text(ui, "User:", &mut bulk.req.user, false);
                text(ui, "Password:", &mut bulk.req.password, true);
                text(ui, "Available Databases:", &mut bulk.filter, false);
                ui.checkbox(&mut bulk.hide_saved, "Hide databases with login records");
                box_frame(ui)
                    .fill(ui.visuals().extreme_bg_color)
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(215., 161.));
                        ui.label("Name");
                        egui::ScrollArea::vertical()
                            .id_salt("available")
                            .max_height(150.)
                            .min_scrolled_height(130.)
                            .show(ui, |ui| {
                                for name in &available {
                                    let response =
                                        ui.selectable_label(bulk.from.as_ref() == Some(name), name);
                                    if response.clicked() {
                                        bulk.from = Some(name.clone());
                                    }
                                    if response.double_clicked() {
                                        bulk.selected.insert(name.clone());
                                    }
                                }
                            });
                    });
            });
            ui.vertical(|ui| {
                ui.add_space(172.);
                if arrow(
                    ui,
                    egui::Vec2::X,
                    1,
                    bulk.from.is_some(),
                    "Move selected database",
                )
                .clicked()
                    && let Some(name) = bulk.from.take()
                    && available.contains(&name)
                {
                    bulk.selected.insert(name);
                }
                if arrow(
                    ui,
                    egui::Vec2::X,
                    2,
                    !available.is_empty(),
                    "Move all available databases",
                )
                .clicked()
                {
                    bulk.selected.extend(available.iter().cloned());
                    bulk.from = None;
                }
                if arrow(
                    ui,
                    -egui::Vec2::X,
                    1,
                    bulk.to.is_some(),
                    "Remove selected database",
                )
                .clicked()
                    && let Some(name) = bulk.to.take()
                {
                    bulk.selected.remove(&name);
                }
                if arrow(
                    ui,
                    -egui::Vec2::X,
                    2,
                    !bulk.selected.is_empty(),
                    "Remove all selected databases",
                )
                .clicked()
                {
                    bulk.selected.clear();
                    bulk.to = None;
                }
            });
            ui.vertical(|ui| {
                ui.set_width(240.);
                ui.label("Connect as:");
                roles(ui, &mut bulk.req.connect_as);
                color_picker(ui, &mut bulk.req.color);
                ui.label("Connect Using:");
                ui.add_enabled(false, egui::Button::new("Voad Oracle Thin"));
                ui.label("Selected Databases:");
                box_frame(ui)
                    .fill(ui.visuals().extreme_bg_color)
                    .show(ui, |ui| {
                        ui.set_min_size(egui::vec2(225., 183.));
                        ui.label("Name");
                        let mut remove = None;
                        egui::ScrollArea::vertical()
                            .id_salt("selected")
                            .max_height(167.)
                            .min_scrolled_height(147.)
                            .show(ui, |ui| {
                                for name in &bulk.selected {
                                    let response =
                                        ui.selectable_label(bulk.to.as_ref() == Some(name), name);
                                    if response.clicked() {
                                        bulk.to = Some(name.clone());
                                    }
                                    if response.double_clicked() {
                                        remove = Some(name.clone());
                                    }
                                }
                            });
                        if let Some(name) = remove {
                            bulk.selected.remove(&name);
                        }
                    });
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.checkbox(&mut bulk.req.save_password, "Save passwords");
            ui.add_space((ui.available_width() - 113.).max(0.));
            if ui.button("OK").clicked() {
                match self.save_bulk_logins(bulk) {
                    Ok(count) => {
                        self.set_login_status(format!("{count} login records added."), false);
                        keep = false;
                    }
                    Err(e) => self.set_login_status(e.to_string(), true),
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
        keep
    }

    fn save_bulk_logins(&mut self, bulk: &Bulk) -> anyhow::Result<usize> {
        anyhow::ensure!(!bulk.req.user.trim().is_empty(), "User is required.");
        anyhow::ensure!(!bulk.selected.is_empty(), "Select at least one database.");
        let records: Vec<_> = bulk
            .selected
            .iter()
            .filter(|alias| {
                !self.saved_connections.iter().any(|r| {
                    r.user.eq_ignore_ascii_case(&bulk.req.user)
                        && r.database.eq_ignore_ascii_case(alias)
                        && r.connect_as == bulk.req.connect_as
                })
            })
            .map(|alias| {
                let mut req = bulk.req.clone();
                req.database.clone_from(alias);
                req.saved_record()
            })
            .collect();
        let count = self.store.upsert_connections(records)?.len();
        self.refresh_logins();
        Ok(count)
    }

    fn transfer_logins(
        &mut self,
        export: bool,
        path: &str,
        passphrase: &str,
        include_passwords: bool,
    ) -> anyhow::Result<usize> {
        anyhow::ensure!(!path.trim().is_empty(), "Enter a file path.");
        if export {
            anyhow::ensure!(
                !include_passwords || !passphrase.is_empty(),
                "Enter a passphrase to export passwords."
            );
            let items = if include_passwords {
                self.store.export_connections(Some(passphrase))?
            } else {
                self.store
                    .list_connections()?
                    .into_iter()
                    .map(|mut record| {
                        record.encrypted_password = None;
                        record.save_password = false;
                        record
                    })
                    .collect()
            };
            let file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(path.trim())?;
            serde_json::to_writer_pretty(file, &items)?;
            Ok(items.len())
        } else {
            let mut items: Vec<SavedConnection> =
                serde_json::from_reader(std::fs::File::open(path.trim())?)?;
            for record in &mut items {
                let mut details = LoginDetails::read(&record.custom_notes);
                details.run_action = false;
                record.custom_notes = serde_json::to_string(&details)?;
            }
            let count = self
                .store
                .import_connections(items, (!passphrase.is_empty()).then_some(passphrase))?;
            self.refresh_logins();
            Ok(count)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_direct_service_and_sid_validate_independently() {
        let mut req = blank_login(true);
        req.method = ConnectMethod::Direct;
        assert!(validate(&req).is_err());
        req.user = "otter".into();
        req.host = "127.0.0.1".into();
        req.service_name = "XEPDB1".into();
        assert!(validate(&req).is_ok());
        assert_eq!(req.saved_record().database, "127.0.0.1:1521/XEPDB1");
        req.target_type = DirectTargetType::Sid;
        assert!(validate(&req).is_err());
        req.sid = "XE".into();
        assert!(validate(&req).is_ok());
        assert_eq!(req.saved_record().database, "127.0.0.1:1521:XE");
    }
}
