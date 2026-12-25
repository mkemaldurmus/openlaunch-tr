//! Parse the local VW36X vehicle-info ODX file with the existing ODX parser.
//!
//! `data/vag/odx/VI_VW36X_001001.odx` is an ASAM ODX `VEHICLE-INFO-SPEC`
//! document (no diagnostic layer); this smoke test only proves the existing
//! `OdxDatabase::parse` accepts the real XML and yields an empty diagnostic
//! database. It skips cleanly when the gitignored local data tree is absent.

use openlaunch_core::odx::OdxDatabase;
use std::path::PathBuf;

#[test]
fn parses_local_vw36x_vehicle_info_odx_if_present() {
    let mut found: Option<PathBuf> = None;
    for base in [
        "../../data/vag/odx/VI_VW36X_001001.odx",
        "data/vag/odx/VI_VW36X_001001.odx",
        "../data/vag/odx/VI_VW36X_001001.odx",
        "../../../data/vag/odx/VI_VW36X_001001.odx",
    ] {
        let path = PathBuf::from(base);
        if path.is_file() {
            found = Some(path);
            break;
        }
    }
    let Some(path) = found else {
        eprintln!("odx local-file smoke skipped: data/vag/odx/VI_VW36X_001001.odx missing");
        return;
    };
    let text = std::fs::read_to_string(&path).expect("read VI_VW36X_001001.odx");
    let db = OdxDatabase::parse(&text).expect("parse VI_VW36X_001001.odx as ODX XML");
    assert_eq!(db.ecu_name, "");
    assert!(db.data_objects.is_empty());
    assert!(db.requests.is_empty());
    assert!(db.responses.is_empty());
    assert!(db.services.is_empty());
    assert!(db.dtc_dops.is_empty());
    assert!(db.variants().is_empty());
    assert_eq!(db.can_request_id, None);
    assert_eq!(db.can_response_id, None);
}
