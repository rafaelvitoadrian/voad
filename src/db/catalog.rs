use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Column {
    pub name: String,
    pub data_type: String,
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ForeignKey {
    pub name: String,
    pub from: String,
    pub to: String,
    pub columns: Vec<(String, String)>,
}

#[derive(Default, Clone)]
pub(crate) struct Catalog {
    pub owner: String,
    pub tables: BTreeMap<String, Vec<Column>>,
    pub relations: Vec<ForeignKey>,
}
