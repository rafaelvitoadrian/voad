//! Copy direct grants only. Never promote a delegated privilege or an inherited role.
use super::*;

enum Item {
    Role(String, bool),
    System(String),
    Object(String, String, String, String),
    Quota(String, i64),
    Proxy(String, bool, bool),
    LimitedProxy(String, bool, bool, Vec<String>),
    Column(String, String, String, String),
}

impl Item {
    fn sql(&self, to: &str) -> Option<String> {
        let user = ident(to);
        Some(match self {
            Self::Role(r, _) if valid(r) && r != to => format!("GRANT {} TO {user}", ident(r)),
            Self::System(p) if schema_privileges::system_choices("USER").any(|v| v == p) => {
                format!("GRANT {p} TO {user}")
            }
            Self::Object(kind, owner, name, p) => {
                schema_privileges::object_sql(kind, owner, name, p, &[to.into()], "", false)?
            }
            Self::Column(owner, table, column, right)
                if [owner, table, column].iter().all(|s| valid(s))
                    && matches!(right.as_str(), "INSERT" | "UPDATE" | "REFERENCES") =>
            {
                format!(
                    "GRANT {right} ({}) ON {}.{} TO {user}",
                    ident(column),
                    ident(owner),
                    ident(table)
                )
            }
            Self::LimitedProxy(proxy, require, except, roles)
                if valid(proxy)
                    && proxy != to
                    && drop_object_ddl("USER", &ident(proxy)).is_some()
                    && !roles.is_empty()
                    && roles.iter().all(|s| valid(s)) =>
            {
                let list = roles
                    .iter()
                    .map(|s| ident(s))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "ALTER USER {user} GRANT CONNECT THROUGH {} WITH ROLE {}{}{}",
                    ident(proxy),
                    if *except { "ALL EXCEPT " } else { "" },
                    list,
                    if *require {
                        " AUTHENTICATION REQUIRED"
                    } else {
                        ""
                    }
                )
            }
            Self::Quota(space, bytes) if valid(space) && *bytes >= -1 => {
                let amount = if *bytes < 0 {
                    "UNLIMITED".into()
                } else {
                    bytes.to_string()
                };
                format!("ALTER USER {user} QUOTA {amount} ON {}", ident(space))
            }
            Self::Proxy(proxy, auth, no_roles)
                if valid(proxy)
                    && proxy != to
                    && drop_object_ddl("USER", &ident(proxy)).is_some() =>
            {
                format!(
                    "ALTER USER {user} GRANT CONNECT THROUGH {}{}{}",
                    ident(proxy),
                    if *no_roles { " WITH NO ROLES" } else { "" },
                    if *auth {
                        " AUTHENTICATION REQUIRED"
                    } else {
                        ""
                    }
                )
            }
            _ => return None,
        })
    }
}

#[derive(Default)]
pub(super) struct Copies {
    role: bool,
    items: Vec<(bool, String, Item)>,
    options: Vec<(&'static str, bool)>,
    missing: Vec<String>,
}
impl Copies {
    pub(super) fn read(d: &ObjectDetailResponse) -> Self {
        let mut result = Self {
            role: d.object_type == "ROLE",
            ..Default::default()
        };
        for id in [
            "role_grants",
            "system_privileges",
            "object_grants",
            "column_grants",
            "quotas",
            "proxies",
        ] {
            if result.role && matches!(id, "quotas" | "proxies") {
                continue;
            }
            let Some(t) = d.tabs.iter().find(|t| {
                t.tab_id == id && t.kind == "grid" && t.rows.len() < crate::db::SCHEMA_DETAIL_LIMIT
            }) else {
                result.missing.push(id.replace('_', " "));
                continue;
            };
            let mut skipped = false;
            let mut processed = std::collections::HashSet::new();
            for row in &t.rows {
                let get = |i: usize| row.get(i).and_then(|v| v.as_str()).unwrap_or_default();
                let item = match id {
                    "role_grants" => {
                        if let Some(i) = t.columns.iter().position(|c| c.name == "GRANT_DEPTH")
                            && !row.get(i).is_some_and(|v| json_cell_to_string(v) == "1")
                        {
                            continue;
                        }
                        Item::Role(get(0).into(), get(2) == "YES")
                    }
                    "column_grants" => {
                        Item::Column(get(0).into(), get(1).into(), get(2).into(), get(3).into())
                    }
                    "object_grants" if result.role => {
                        Item::Object(get(5).into(), get(0).into(), get(1).into(), get(2).into())
                    }
                    "system_privileges" if result.role && get(0) == "UNLIMITED TABLESPACE" => {
                        continue;
                    }
                    "system_privileges" => Item::System(get(0).into()),
                    "object_grants" if get(0) == "Received" && get(4) == d.name => {
                        Item::Object(get(7).into(), get(1).into(), get(2).into(), get(3).into())
                    }
                    "object_grants" => continue,
                    "quotas" => {
                        let Some(n) = row
                            .get(2)
                            .and_then(|v| json_cell_to_string(v).parse::<i64>().ok())
                        else {
                            skipped = true;
                            continue;
                        };
                        Item::Quota(get(0).into(), n)
                    }
                    "proxies" if get(1) != d.name => continue,
                    "proxies" if !processed.insert(get(0)) => continue,
                    "proxies"
                        if matches!(get(2), "YES" | "NO")
                            && matches!(
                                get(3),
                                "PROXY MAY ACTIVATE ROLE" | "PROXY MAY NOT ACTIVATE ROLE"
                            ) =>
                    {
                        let rows = t
                            .rows
                            .iter()
                            .filter(|r| r.first() == row.first() && r.get(1) == row.get(1));
                        let roles = rows
                            .map(|r| {
                                if r.get(2..4) == row.get(2..4) {
                                    Some(r.get(4)?.as_str()?.to_string())
                                } else {
                                    None
                                }
                            })
                            .collect::<Option<Vec<_>>>();
                        let Some(roles) = roles else {
                            skipped = true;
                            continue;
                        };
                        Item::LimitedProxy(
                            get(0).into(),
                            get(2) == "YES",
                            get(3).contains("NOT"),
                            roles,
                        )
                    }
                    "proxies"
                        if matches!(get(2), "YES" | "NO")
                            && matches!(
                                get(3),
                                "PROXY MAY ACTIVATE ALL CLIENT ROLES"
                                    | "NO CLIENT ROLES MAY BE ACTIVATED"
                            ) =>
                    {
                        Item::Proxy(get(0).into(), get(2) == "YES", get(3).starts_with("NO "))
                    }
                    _ => {
                        skipped = true;
                        continue;
                    }
                };
                let Some(mut label) = item.sql(if result.role { "NEW_ROLE" } else { "NEW_USER" })
                else {
                    skipped = true;
                    continue;
                };
                if !result.role
                    && let Item::Role(_, default) = item
                {
                    label.push_str(if default {
                        " (default)"
                    } else {
                        " (not default)"
                    });
                }
                let flag = match id {
                    "role_grants" | "system_privileges" if get(1) == "YES" => "ADMIN",
                    "role_grants"
                        if !result.role
                            && t.columns
                                .iter()
                                .position(|c| c.name == "DELEGATE_OPTION")
                                .is_some_and(|i| get(i) == "YES") =>
                    {
                        "DELEGATE"
                    }
                    "object_grants" if !result.role && get(6) == "YES" && get(7) != "QUEUE" => {
                        "GRANT"
                    }
                    "column_grants" if !result.role && get(4) == "YES" => "GRANT",
                    _ => "",
                };
                result.options.push((flag, false));
                result.items.push((false, label, item));
            }
            if skipped {
                result.missing.push(t.label.clone());
            }
        }
        result
    }
    #[cfg(test)]
    pub(super) fn select_all(&mut self) {
        for (on, _, _) in &mut self.items {
            *on = true;
        }
    }
    #[cfg(test)]
    pub(super) fn include_available_options(&mut self) {
        for (name, enabled) in &mut self.options {
            *enabled = !name.is_empty();
        }
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui) {
        if self.role {
            ui.label("Select direct grants for a new role without a password. Members are excluded. Options are off by default.");
        } else {
            ui.label("Copies profile and tablespaces to a schema without login. Choose direct grants, quotas or proxy access. Privilege options are off by default.");
        }
        if !self.missing.is_empty() {
            ui.label(format!(
                "Unavailable or incomplete: {}",
                self.missing.join(", ")
            ));
        }
        egui::ScrollArea::vertical()
            .id_salt("copy_items")
            .max_height(156.)
            .show(ui, |ui| {
                for ((on, label, _), (flag, copy)) in self.items.iter_mut().zip(&mut self.options) {
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(on, label.as_str());
                        if !*on {
                            *copy = false;
                        }
                        if !flag.is_empty() {
                            ui.add_enabled(
                                *on,
                                egui::Checkbox::new(copy, format!("With {flag} option")),
                            );
                        }
                    });
                }
            });
    }
    pub(super) fn plan(&self, name: &str, create: String) -> Option<Vec<String>> {
        let mut plan = vec![create];
        let mut roles = false;
        let mut defaults = Vec::new();
        let mut proxies = Vec::new();
        for ((selected, _, item), (flag, copy)) in self.items.iter().zip(&self.options) {
            if !selected {
                continue;
            }
            let mut stmt = item.sql(name)?;
            if *copy && !flag.is_empty() {
                stmt.push_str(&format!(" WITH {flag} OPTION"));
            }
            if matches!(item, Item::Proxy(..) | Item::LimitedProxy(..)) {
                proxies.push(stmt);
            } else {
                plan.push(stmt);
            }
            if let Item::Role(role, default) = item {
                roles = true;
                if *default {
                    defaults.push(ident(role));
                }
            }
        }
        if roles && !self.role {
            plan.push(format!(
                "ALTER USER {} DEFAULT ROLE {}",
                ident(name),
                if defaults.is_empty() {
                    "NONE".into()
                } else {
                    defaults.join(", ")
                }
            ));
        }
        plan.extend(proxies);
        Some(plan)
    }
}
