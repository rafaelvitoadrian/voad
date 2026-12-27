//! Menu and tool window commands use one VOAD model for each action.
use super::*;

pub fn menu_icon(id: &str) -> Option<Icon> {
    Some(match id {
        "mProcedureEditor" => EDITOR,
        "Objects1" => SCHEMA_BROWSER,
        "ASMManager1" => ASM,
        "AuditObjects1" => AUDIT_OBJECTS,
        "AuditSQL1" => AUDIT_SQL,
        "mMultipleObjectPrivs" => PRIVILEGES,
        "NLSParameters1" => NLS,
        "OracleParameters1" => PARAMETERS,
        "RedoLogManager1" => REDO,
        "TableSpaces1" => TABLESPACES,
        "mDataCompare" => DATA_COMPARE,
        "mCompareMultipleTables" => TABLE_COMPARE,
        "mCompareDatabases" => DATABASE_COMPARE,
        "TableDuplicates1" => DUPLICATES,
        "bbCompareMultipleSchemas" => SCHEMA_COMPARE,
        "mSingleObjectCompare" => OBJECT_COMPARE,
        "mAlertLogViewer" => ALERT,
        "miRunCodeXpert" => ANALYZE,
        "HealthCheck1" => HEALTH_CHECK,
        "mLogMiner" => LOG_MINER,
        "mLogSwitchFrequencyMap" => LOG_MAP,
        "dxbbProjectLucy" => CLOUD,
        "TablespaceMap1" => SPACE_MAP,
        "dxBarButton3" => TKPROF,
        "bbTraceFileBrowser" => TRACE_FILES,
        "mUndoAdvisor" => UNDO_ADVISOR,
        "dxBarButton17" => PUMP_EXPORT,
        "bbExportDDL" => EXPORT_DDL,
        "dxExportFileBrowser" => EXPORT_FILES,
        "mExportWizard" => EXPORT_WIZARD,
        "mGenerateDatabaseScript" => DB_SCRIPT,
        "mGenerateSchemaScript" => SCHEMA_SCRIPT,
        "ExportTableasFlatFile1" => FLAT_FILE,
        "dxBarButton18" => PUMP_IMPORT,
        "bbGenerateData" => GENERATE_DATA,
        "ImportTableData" => IMPORT_TABLE,
        "ImportUtilityWizard1" => IMPORT_WIZARD,
        "dxBarButton8" => DB_BROWSER,
        "InstanceMonitor1" => INSTANCE_MONITOR,
        "dxBarButton10" => PROBE,
        "mIndexMonitoring" => INDEX_MONITOR,
        "DatabaseMonitor1" => DATABASE_MONITOR,
        "dxBarButton14" => SESSION_BROWSER,
        "TraceOptimization1" => TRACE_OPT,
        "dxBarButton21" => SQL_TRACKER,
        "mTopSessionFinder" => TOP_SESSIONS,
        "dxBarButton24" => OPTIMIZATION,
        "bbAnalyzeObjects" => ANALYZE_OBJECTS,
        "bbSingleStatementTuner" => TUNER,
        "bbAutoIndex" => AUTO_INDEX,
        "dxBarButton19" => REDEFINE,
        "EstimateTableSize1" => ESTIMATE,
        "ExplainPlanWindow1" => EXPLAIN_PLAN,
        "bbOracleTuningAdvisor" => ADVISOR,
        "PinnedCode1" => PINNED,
        "ProfilerAnalysis1" => PROFILER,
        "mRebuildMultipleIndexes" => REBUILD_INDEXES,
        "RebuildTable1" => REBUILD_TABLE,
        "mAnalyzeChainedRows" => CHAINED_ROWS,
        "dxBarButton15" => RESOURCE_SCHEDULE,
        "CodeRoadMap" => CODE_ROADMAP,
        "ERDiagram" => ER_DIAGRAM,
        "bbCXMetricsHistory" => METRICS_HISTORY,
        "dxBarButton4" => SCHEMA_DOC,
        "dxBarButton1" => DATABASE_DOC,
        "DataBrowser1" => MASTER_DETAIL,
        "SQLBuilder1" => QUERY_BUILDER,
        "dxBarButton20" => REPORTS,
        "dxBarButton29" => SENSITIVE,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_mapped_menu_and_window_has_a_native_model() {
        let routes = include_str!("../../docs/voad_icon_routes.tsv")
            .lines()
            .skip(1)
            .map(|line| {
                let mut fields = line.split('\t');
                (
                    fields.next().unwrap(),
                    (fields.next().unwrap(), fields.next().unwrap()),
                )
            })
            .collect::<std::collections::HashMap<_, _>>();
        let mut count = 0;
        for row in include_str!("../../docs/toad_database_menu_inventory.tsv")
            .lines()
            .skip(1)
        {
            let f = row.split('\t').collect::<Vec<_>>();
            let icon = menu_icon(f[2]);
            assert_eq!(icon.is_some(), f[15].parse::<u16>().is_ok(), "{}", f[2]);
            if let Some(icon) = icon {
                assert_eq!(icon.name, routes[f[2]].0);
                count += 1;
            }
        }
        assert_eq!(count, 69);
        assert_eq!(routes.values().filter(|(_, form)| *form != "-").count(), 42);
        assert_ne!(
            menu_icon("dxBarButton20").unwrap().name,
            menu_icon("bbExportDDL").unwrap().name
        );
        assert!(menu_icon("unknown").is_none());
    }
}
