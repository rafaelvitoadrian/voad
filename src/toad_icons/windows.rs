// Original Icon.Data from the named tool DFM resources.
use super::Icon;

pub fn icon(id: &str) -> Option<Icon> {
    Some(match id {
        "AuditObjects1" => (
            "bytes://toad-form-AuditObjects1.png",
            include_bytes!("../../assets/toad/icons/forms/AuditObjects1.png"),
        ),
        "AuditSQL1" => (
            "bytes://toad-form-AuditSQL1.png",
            include_bytes!("../../assets/toad/icons/forms/AuditSQL1.png"),
        ),
        "mMultipleObjectPrivs" => (
            "bytes://toad-form-mMultipleObjectPrivs.png",
            include_bytes!("../../assets/toad/icons/forms/mMultipleObjectPrivs.png"),
        ),
        "NLSParameters1" => (
            "bytes://toad-form-NLSParameters1.png",
            include_bytes!("../../assets/toad/icons/forms/NLSParameters1.png"),
        ),
        "OracleParameters1" => (
            "bytes://toad-form-OracleParameters1.png",
            include_bytes!("../../assets/toad/icons/forms/OracleParameters1.png"),
        ),
        "RedoLogManager1" => (
            "bytes://toad-form-RedoLogManager1.png",
            include_bytes!("../../assets/toad/icons/forms/RedoLogManager1.png"),
        ),
        "mDataCompare" => (
            "bytes://toad-form-mDataCompare.png",
            include_bytes!("../../assets/toad/icons/forms/mDataCompare.png"),
        ),
        "mCompareMultipleTables" => (
            "bytes://toad-form-mCompareMultipleTables.png",
            include_bytes!("../../assets/toad/icons/forms/mCompareMultipleTables.png"),
        ),
        "mCompareDatabases" => (
            "bytes://toad-form-mCompareDatabases.png",
            include_bytes!("../../assets/toad/icons/forms/mCompareDatabases.png"),
        ),
        "bbCompareMultipleSchemas" => (
            "bytes://toad-form-bbCompareMultipleSchemas.png",
            include_bytes!("../../assets/toad/icons/forms/bbCompareMultipleSchemas.png"),
        ),
        "mSingleObjectCompare" => (
            "bytes://toad-form-mSingleObjectCompare.png",
            include_bytes!("../../assets/toad/icons/forms/mSingleObjectCompare.png"),
        ),
        "mLogSwitchFrequencyMap" => (
            "bytes://toad-form-mLogSwitchFrequencyMap.png",
            include_bytes!("../../assets/toad/icons/forms/mLogSwitchFrequencyMap.png"),
        ),
        "dxbbProjectLucy" => (
            "bytes://toad-form-dxbbProjectLucy.png",
            include_bytes!("../../assets/toad/icons/forms/dxbbProjectLucy.png"),
        ),
        "TablespaceMap1" => (
            "bytes://toad-form-TablespaceMap1.png",
            include_bytes!("../../assets/toad/icons/forms/TablespaceMap1.png"),
        ),
        "dxBarButton17" => (
            "bytes://toad-form-dxBarButton17.png",
            include_bytes!("../../assets/toad/icons/forms/dxBarButton17.png"),
        ),
        "bbExportDDL" => (
            "bytes://toad-form-bbExportDDL.png",
            include_bytes!("../../assets/toad/icons/forms/bbExportDDL.png"),
        ),
        "dxExportFileBrowser" => (
            "bytes://toad-form-dxExportFileBrowser.png",
            include_bytes!("../../assets/toad/icons/forms/dxExportFileBrowser.png"),
        ),
        "mExportWizard" => (
            "bytes://toad-form-mExportWizard.png",
            include_bytes!("../../assets/toad/icons/forms/mExportWizard.png"),
        ),
        "mGenerateDatabaseScript" => (
            "bytes://toad-form-mGenerateDatabaseScript.png",
            include_bytes!("../../assets/toad/icons/forms/mGenerateDatabaseScript.png"),
        ),
        "dxBarButton18" => (
            "bytes://toad-form-dxBarButton18.png",
            include_bytes!("../../assets/toad/icons/forms/dxBarButton18.png"),
        ),
        "bbGenerateData" => (
            "bytes://toad-form-bbGenerateData.png",
            include_bytes!("../../assets/toad/icons/forms/bbGenerateData.png"),
        ),
        "ImportTableData" => (
            "bytes://toad-form-ImportTableData.png",
            include_bytes!("../../assets/toad/icons/forms/ImportTableData.png"),
        ),
        "ImportUtilityWizard1" => (
            "bytes://toad-form-ImportUtilityWizard1.png",
            include_bytes!("../../assets/toad/icons/forms/ImportUtilityWizard1.png"),
        ),
        "InstanceMonitor1" => (
            "bytes://toad-form-InstanceMonitor1.png",
            include_bytes!("../../assets/toad/icons/forms/InstanceMonitor1.png"),
        ),
        "dxBarButton10" => (
            "bytes://toad-form-dxBarButton10.png",
            include_bytes!("../../assets/toad/icons/forms/dxBarButton10.png"),
        ),
        "mIndexMonitoring" => (
            "bytes://toad-form-mIndexMonitoring.png",
            include_bytes!("../../assets/toad/icons/forms/mIndexMonitoring.png"),
        ),
        "DatabaseMonitor1" => (
            "bytes://toad-form-DatabaseMonitor1.png",
            include_bytes!("../../assets/toad/icons/forms/DatabaseMonitor1.png"),
        ),
        "TraceOptimization1" => (
            "bytes://toad-form-TraceOptimization1.png",
            include_bytes!("../../assets/toad/icons/forms/TraceOptimization1.png"),
        ),
        "mTopSessionFinder" => (
            "bytes://toad-form-mTopSessionFinder.png",
            include_bytes!("../../assets/toad/icons/forms/mTopSessionFinder.png"),
        ),
        "bbAnalyzeObjects" => (
            "bytes://toad-form-bbAnalyzeObjects.png",
            include_bytes!("../../assets/toad/icons/forms/bbAnalyzeObjects.png"),
        ),
        "bbSingleStatementTuner" => (
            "bytes://toad-form-bbSingleStatementTuner.png",
            include_bytes!("../../assets/toad/icons/forms/bbSingleStatementTuner.png"),
        ),
        "dxBarButton19" => (
            "bytes://toad-form-dxBarButton19.png",
            include_bytes!("../../assets/toad/icons/forms/dxBarButton19.png"),
        ),
        "bbOracleTuningAdvisor" => (
            "bytes://toad-form-bbOracleTuningAdvisor.png",
            include_bytes!("../../assets/toad/icons/forms/bbOracleTuningAdvisor.png"),
        ),
        "ProfilerAnalysis1" => (
            "bytes://toad-form-ProfilerAnalysis1.png",
            include_bytes!("../../assets/toad/icons/forms/ProfilerAnalysis1.png"),
        ),
        "mRebuildMultipleIndexes" => (
            "bytes://toad-form-mRebuildMultipleIndexes.png",
            include_bytes!("../../assets/toad/icons/forms/mRebuildMultipleIndexes.png"),
        ),
        "mAnalyzeChainedRows" => (
            "bytes://toad-form-mAnalyzeChainedRows.png",
            include_bytes!("../../assets/toad/icons/forms/mAnalyzeChainedRows.png"),
        ),
        "dxBarButton15" => (
            "bytes://toad-form-dxBarButton15.png",
            include_bytes!("../../assets/toad/icons/forms/dxBarButton15.png"),
        ),
        "CodeRoadMap" => (
            "bytes://toad-form-CodeRoadMap.png",
            include_bytes!("../../assets/toad/icons/forms/CodeRoadMap.png"),
        ),
        "dxBarButton4" => (
            "bytes://toad-form-dxBarButton4.png",
            include_bytes!("../../assets/toad/icons/forms/dxBarButton4.png"),
        ),
        "dxBarButton1" => (
            "bytes://toad-form-dxBarButton1.png",
            include_bytes!("../../assets/toad/icons/forms/dxBarButton1.png"),
        ),
        "DataBrowser1" => (
            "bytes://toad-form-DataBrowser1.png",
            include_bytes!("../../assets/toad/icons/forms/DataBrowser1.png"),
        ),
        "dxBarButton20" => (
            "bytes://toad-form-dxBarButton20.png",
            include_bytes!("../../assets/toad/icons/forms/dxBarButton20.png"),
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn tool_window_images_match_the_original_form_resources() {
        let manifest: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../assets/toad/icons/forms/manifest.json"))
                .unwrap();
        assert_eq!(manifest.len(), 42);
        for source in manifest {
            let (_, bytes) = icon(source["component"].as_str().unwrap()).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(bytes)),
                source["png_sha256"].as_str().unwrap()
            );
            let image = image::load_from_memory(bytes).unwrap();
            assert_eq!(image.width(), source["size"][0].as_u64().unwrap() as u32);
            assert_eq!(image.height(), source["size"][1].as_u64().unwrap() as u32);
            assert!(source["dfm"].as_str().unwrap().starts_with("dfms/"));
        }
        assert!(icon("unmapped-tool").is_none());
    }
}
