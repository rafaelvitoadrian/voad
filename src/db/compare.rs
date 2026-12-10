use crate::models::{ColumnMeta, DataCompareResult};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) fn rows(
    source: (&str, &[ColumnMeta], Vec<Vec<Value>>),
    target: (&str, &[ColumnMeta], Vec<Vec<Value>>),
    key_columns: &[String],
) -> Result<DataCompareResult> {
    let (source_table, source_columns, source_rows) = source;
    let (target_table, target_columns, target_rows) = target;
    let source_types: BTreeSet<_> = source_columns
        .iter()
        .map(|c| (&c.name, &c.data_type))
        .collect();
    let target_types: BTreeSet<_> = target_columns
        .iter()
        .map(|c| (&c.name, &c.data_type))
        .collect();
    ensure!(
        !source_types.is_empty() && source_types == target_types,
        "Compare Data requires the same column names and types. Compare the schemas first."
    );

    let key_positions = |columns: &[ColumnMeta]| -> Result<Vec<usize>> {
        key_columns
            .iter()
            .map(|name| {
                columns
                    .iter()
                    .position(|c| c.name == *name)
                    .ok_or_else(|| anyhow::anyhow!("Key column {name} is missing"))
            })
            .collect()
    };
    let mut target_by_key = index(target_columns, target_rows, &key_positions(target_columns)?)?;
    let source_by_key = index(source_columns, source_rows, &key_positions(source_columns)?)?;
    let mut result = DataCompareResult {
        source_table: source_table.into(),
        target_table: target_table.into(),
        source_count: source_by_key.values().map(VecDeque::len).sum(),
        target_count: target_by_key.values().map(VecDeque::len).sum(),
        matches_count: 0,
        source_only: vec![],
        target_only: vec![],
        differences: vec![],
        sync_script: String::new(),
    };

    for (key, entries) in source_by_key {
        for source_row in entries {
            match target_by_key.get_mut(&key).and_then(VecDeque::pop_front) {
                None => result.source_only.push(source_row),
                Some(target_row) if source_row == target_row => result.matches_count += 1,
                Some(target_row) => result.differences.push(json!({
                    "key": serde_json::from_str::<Value>(&key)?,
                    "source": source_row,
                    "target": target_row,
                })),
            }
        }
    }
    result.target_only = target_by_key.into_values().flatten().collect();
    Ok(result)
}

fn index(
    columns: &[ColumnMeta],
    rows: Vec<Vec<Value>>,
    key_columns: &[usize],
) -> Result<BTreeMap<String, VecDeque<Value>>> {
    let mut indexed = BTreeMap::<String, VecDeque<Value>>::new();
    for row in rows {
        ensure!(
            row.len() == columns.len(),
            "Incomplete row received from the database"
        );
        let primary_key = if key_columns.is_empty() {
            None
        } else {
            Some(serde_json::to_string(
                &key_columns.iter().map(|&i| &row[i]).collect::<Vec<_>>(),
            )?)
        };
        let object: Value = columns
            .iter()
            .map(|c| c.name.clone())
            .zip(row)
            .collect::<serde_json::Map<_, _>>()
            .into();
        let key = primary_key.unwrap_or_else(|| object.to_string());
        let entries = indexed.entry(key).or_default();
        ensure!(
            key_columns.is_empty() || entries.is_empty(),
            "Duplicate primary key encountered in Compare Data"
        );
        entries.push_back(object);
    }
    Ok(indexed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(names: &[&str]) -> Vec<ColumnMeta> {
        names
            .iter()
            .map(|name| ColumnMeta {
                name: (*name).into(),
                data_type: "NUMBER".into(),
                nullable: false,
            })
            .collect()
    }

    #[test]
    fn compares_all_values_with_reordered_columns_and_composite_keys() {
        let source = columns(&["A", "B", "V"]);
        let target = columns(&["V", "B", "A"]);
        let s = (0..240)
            .map(|i| vec![json!(i / 3), json!(i % 3), json!(i)])
            .collect();
        let t = (0..240)
            .map(|i| {
                vec![
                    json!(if i == 230 { -1 } else { i }),
                    json!(i % 3),
                    json!(i / 3),
                ]
            })
            .collect();
        let diff = rows(
            ("S", &source, s),
            ("T", &target, t),
            &["A".into(), "B".into()],
        )
        .unwrap();
        assert_eq!(diff.matches_count, 239);
        assert_eq!(diff.differences[0]["target"]["V"], -1);
        assert!(diff.source_only.is_empty());
    }

    #[test]
    fn full_row_mode_preserves_duplicates_and_rejects_incompatible_columns() {
        let source = columns(&["A"]);
        let diff = rows(
            ("S", &source, vec![vec![json!(1)]; 2]),
            ("T", &source, vec![vec![json!(1)], vec![json!(2)]]),
            &[],
        )
        .unwrap();
        assert_eq!(diff.matches_count, 1);
        assert_eq!(diff.source_only, vec![json!({"A": 1})]);
        assert_eq!(diff.target_only, vec![json!({"A": 2})]);
        assert!(rows(("S", &source, vec![]), ("T", &columns(&["B"]), vec![]), &[]).is_err());
        assert!(
            rows(
                ("S", &source, vec![vec![json!(1)]; 2]),
                ("T", &source, vec![]),
                &["A".into()]
            )
            .is_err()
        );
    }
}
