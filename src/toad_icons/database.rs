// ImageIndex from TFRMMAIN / TDMCOMMONACTIONS; bytes from the original image list.
type Icon = (&'static str, &'static [u8]);

pub fn menu_index(id: &str) -> Option<u16> {
    Some(match id {
        "mProcedureEditor" => 0,
        "Objects1" => 1,
        "ASMManager1" => 877,
        "AuditObjects1" => 273,
        "AuditSQL1" => 274,
        "mMultipleObjectPrivs" => 41,
        "NLSParameters1" => 337,
        "OracleParameters1" => 338,
        "RedoLogManager1" => 690,
        "TableSpaces1" => 286,
        "mDataCompare" => 261,
        "mCompareMultipleTables" => 896,
        "mCompareDatabases" => 232,
        "TableDuplicates1" => 878,
        "bbCompareMultipleSchemas" => 739,
        "mSingleObjectCompare" => 234,
        "mAlertLogViewer" => 880,
        "miRunCodeXpert" => 270,
        "HealthCheck1" => 159,
        "mLogMiner" => 888,
        "mLogSwitchFrequencyMap" => 689,
        "dxbbProjectLucy" => 726,
        "TablespaceMap1" => 164,
        "dxBarButton3" => 891,
        "bbTraceFileBrowser" => 890,
        "mUndoAdvisor" => 117,
        "dxBarButton17" => 280,
        "bbExportDDL" => 8,
        "dxExportFileBrowser" => 277,
        "mExportWizard" => 103,
        "mGenerateDatabaseScript" => 345,
        "mGenerateSchemaScript" => 501,
        "ExportTableasFlatFile1" => 855,
        "dxBarButton18" => 281,
        "bbGenerateData" => 447,
        "ImportTableData" => 423,
        "ImportUtilityWizard1" => 165,
        "dxBarButton8" => 221,
        "InstanceMonitor1" => 151,
        "dxBarButton10" => 334,
        "mIndexMonitoring" => 150,
        "DatabaseMonitor1" => 335,
        "dxBarButton14" => 244,
        "TraceOptimization1" => 160,
        "dxBarButton21" => 379,
        "mTopSessionFinder" => 336,
        "dxBarButton24" => 25,
        "bbAnalyzeObjects" => 884,
        "bbSingleStatementTuner" => 500,
        "bbAutoIndex" => 239,
        "dxBarButton19" => 860,
        "EstimateTableSize1" => 905,
        "ExplainPlanWindow1" => 4,
        "bbOracleTuningAdvisor" => 391,
        "PinnedCode1" => 906,
        "ProfilerAnalysis1" => 169,
        "mRebuildMultipleIndexes" => 420,
        "RebuildTable1" => 49,
        "mAnalyzeChainedRows" => 144,
        "dxBarButton15" => 243,
        "CodeRoadMap" => 226,
        "ERDiagram" => 224,
        "bbCXMetricsHistory" => 886,
        "dxBarButton4" => 699,
        "dxBarButton1" => 166,
        "DataBrowser1" => 163,
        "SQLBuilder1" => 3,
        "dxBarButton20" => 8,
        "dxBarButton29" => 155,
        _ => return None,
    })
}

pub fn menu_icon(id: &str) -> Option<Icon> {
    menu_index(id).and_then(indexed)
}

pub fn indexed(index: u16) -> Option<Icon> {
    Some(match index {
        26 => (
            "bytes://toad-index-26.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_026.png"),
        ),
        177 => (
            "bytes://toad-index-177.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_177.png"),
        ),
        652 => (
            "bytes://toad-index-652.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_652.png"),
        ),
        653 => (
            "bytes://toad-index-653.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_653.png"),
        ),
        703 => (
            "bytes://toad-index-703.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_703.png"),
        ),
        0 => (
            "bytes://toad-index-0.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_000.png"),
        ),
        1 => (
            "bytes://toad-index-1.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_001.png"),
        ),
        3 => (
            "bytes://toad-index-3.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_003.png"),
        ),
        4 => (
            "bytes://toad-index-4.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_004.png"),
        ),
        8 => (
            "bytes://toad-index-8.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_008.png"),
        ),
        17 => (
            "bytes://toad-index-17.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_017.png"),
        ),
        25 => (
            "bytes://toad-index-25.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_025.png"),
        ),
        41 => (
            "bytes://toad-index-41.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_041.png"),
        ),
        49 => (
            "bytes://toad-index-49.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_049.png"),
        ),
        88 => (
            "bytes://toad-index-88.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_088.png"),
        ),
        93 => (
            "bytes://toad-index-93.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_093.png"),
        ),
        103 => (
            "bytes://toad-index-103.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_103.png"),
        ),
        117 => (
            "bytes://toad-index-117.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_117.png"),
        ),
        144 => (
            "bytes://toad-index-144.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_144.png"),
        ),
        150 => (
            "bytes://toad-index-150.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_150.png"),
        ),
        151 => (
            "bytes://toad-index-151.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_151.png"),
        ),
        155 => (
            "bytes://toad-index-155.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_155.png"),
        ),
        159 => (
            "bytes://toad-index-159.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_159.png"),
        ),
        160 => (
            "bytes://toad-index-160.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_160.png"),
        ),
        163 => (
            "bytes://toad-index-163.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_163.png"),
        ),
        164 => (
            "bytes://toad-index-164.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_164.png"),
        ),
        165 => (
            "bytes://toad-index-165.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_165.png"),
        ),
        166 => (
            "bytes://toad-index-166.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_166.png"),
        ),
        169 => (
            "bytes://toad-index-169.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_169.png"),
        ),
        221 => (
            "bytes://toad-index-221.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_221.png"),
        ),
        224 => (
            "bytes://toad-index-224.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_224.png"),
        ),
        226 => (
            "bytes://toad-index-226.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_226.png"),
        ),
        232 => (
            "bytes://toad-index-232.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_232.png"),
        ),
        234 => (
            "bytes://toad-index-234.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_234.png"),
        ),
        239 => (
            "bytes://toad-index-239.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_239.png"),
        ),
        243 => (
            "bytes://toad-index-243.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_243.png"),
        ),
        244 => (
            "bytes://toad-index-244.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_244.png"),
        ),
        261 => (
            "bytes://toad-index-261.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_261.png"),
        ),
        270 => (
            "bytes://toad-index-270.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_270.png"),
        ),
        273 => (
            "bytes://toad-index-273.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_273.png"),
        ),
        274 => (
            "bytes://toad-index-274.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_274.png"),
        ),
        277 => (
            "bytes://toad-index-277.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_277.png"),
        ),
        280 => (
            "bytes://toad-index-280.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_280.png"),
        ),
        281 => (
            "bytes://toad-index-281.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_281.png"),
        ),
        286 => (
            "bytes://toad-index-286.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_286.png"),
        ),
        334 => (
            "bytes://toad-index-334.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_334.png"),
        ),
        335 => (
            "bytes://toad-index-335.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_335.png"),
        ),
        336 => (
            "bytes://toad-index-336.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_336.png"),
        ),
        337 => (
            "bytes://toad-index-337.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_337.png"),
        ),
        338 => (
            "bytes://toad-index-338.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_338.png"),
        ),
        345 => (
            "bytes://toad-index-345.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_345.png"),
        ),
        379 => (
            "bytes://toad-index-379.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_379.png"),
        ),
        391 => (
            "bytes://toad-index-391.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_391.png"),
        ),
        420 => (
            "bytes://toad-index-420.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_420.png"),
        ),
        423 => (
            "bytes://toad-index-423.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_423.png"),
        ),
        447 => (
            "bytes://toad-index-447.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_447.png"),
        ),
        500 => (
            "bytes://toad-index-500.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_500.png"),
        ),
        501 => (
            "bytes://toad-index-501.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_501.png"),
        ),
        689 => (
            "bytes://toad-index-689.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_689.png"),
        ),
        690 => (
            "bytes://toad-index-690.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_690.png"),
        ),
        699 => (
            "bytes://toad-index-699.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_699.png"),
        ),
        726 => (
            "bytes://toad-index-726.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_726.png"),
        ),
        739 => (
            "bytes://toad-index-739.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_739.png"),
        ),
        855 => (
            "bytes://toad-index-855.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_855.png"),
        ),
        860 => (
            "bytes://toad-index-860.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_860.png"),
        ),
        877 => (
            "bytes://toad-index-877.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_877.png"),
        ),
        878 => (
            "bytes://toad-index-878.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_878.png"),
        ),
        880 => (
            "bytes://toad-index-880.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_880.png"),
        ),
        884 => (
            "bytes://toad-index-884.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_884.png"),
        ),
        886 => (
            "bytes://toad-index-886.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_886.png"),
        ),
        888 => (
            "bytes://toad-index-888.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_888.png"),
        ),
        890 => (
            "bytes://toad-index-890.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_890.png"),
        ),
        891 => (
            "bytes://toad-index-891.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_891.png"),
        ),
        896 => (
            "bytes://toad-index-896.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_896.png"),
        ),
        905 => (
            "bytes://toad-index-905.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_905.png"),
        ),
        15 => (
            "bytes://toad-index-15.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_015.png"),
        ),
        16 => (
            "bytes://toad-index-16.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_016.png"),
        ),
        67 => (
            "bytes://toad-index-67.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_067.png"),
        ),
        68 => (
            "bytes://toad-index-68.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_068.png"),
        ),
        119 => (
            "bytes://toad-index-119.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_119.png"),
        ),
        120 => (
            "bytes://toad-index-120.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_120.png"),
        ),
        130 => (
            "bytes://toad-index-130.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_130.png"),
        ),
        131 => (
            "bytes://toad-index-131.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_131.png"),
        ),
        135 => (
            "bytes://toad-index-135.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_135.png"),
        ),
        241 => (
            "bytes://toad-index-241.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_241.png"),
        ),
        242 => (
            "bytes://toad-index-242.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_242.png"),
        ),
        245 => (
            "bytes://toad-index-245.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_245.png"),
        ),
        253 => (
            "bytes://toad-index-253.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_253.png"),
        ),
        724 => (
            "bytes://toad-index-724.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_724.png"),
        ),
        906 => (
            "bytes://toad-index-906.png",
            include_bytes!("../../assets/toad/icons/indexed/icon_906.png"),
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn database_images_match_declared_indexes_and_original_png_hashes() {
        let inventory = include_str!("../../docs/toad_database_menu_inventory.tsv");
        let mut count = 0;
        for row in inventory.lines().skip(1) {
            let fields = row.split('\t').collect::<Vec<_>>();
            let expected = fields[15].parse::<u16>().ok();
            assert_eq!(menu_index(fields[2]), expected, "{}", fields[0]);
            if let Some(index) = expected {
                assert!(indexed(index).is_some());
                count += 1;
            }
        }
        assert_eq!(count, 69);
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../assets/toad/icons/indexed/manifest.json"
        ))
        .unwrap();
        for icon in manifest["icons"].as_array().unwrap() {
            let (_, bytes) = indexed(icon["index"].as_u64().unwrap() as u16).unwrap();
            assert_eq!(
                format!("{:x}", Sha256::digest(bytes)),
                icon["sha256"].as_str().unwrap()
            );
            let image = image::load_from_memory(bytes).unwrap();
            assert_eq!((image.width(), image.height()), (16, 16));
        }
        assert!(indexed(945).is_none());
        assert!(menu_icon("unknown").is_none());
        assert!(menu_icon("mTable").is_none());
    }
}
