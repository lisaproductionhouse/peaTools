use std::fs;
use std::path::Path;
use std::sync::Arc;

use peamark_core::api::ApiClient;
use peamark_core::service::Service;
use peamark_core::testutil::{MockServer, Recorded, Reply};
use tempfile::tempdir;

use super::*;
use crate::domain::{JobRequest, PresetMode, PresetRequest};
use crate::services::{Backend, Billed, Processor, Server};

const COS: &str = r#"<?xml version="1.0"?>
<IMG><VAR Engine="1300"><DL><E K="Exposure" V="0.2" /><E K="WhiteBalance" V="2;1;1.5" /></DL></VAR></IMG>
"#;

const XMP: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:Temperature="5500" crs:Tint="+0" crs:Exposure2012="+0.50"></rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;

fn setup(dir: &Path) -> (MockServer, Arc<Server>, Billed) {
    let fake = MockServer::start(|request: &Recorded| {
        let body = if request.path.ends_with("app_config.json") {
            r#"{"latest_version":"0.0.1","costs":{"c1_xmp":3,"lr_c1":2}}"#
        } else if request.path.ends_with("login.php") {
            r#"{"status":"success","gold":100,"coin":0,"coin_expiry":"2999-01-31","auth_token":"tk"}"#
        } else if request.path.ends_with("deduct_balance.php") {
            r#"{"status":"success","new_gold":97,"gold_deducted":3}"#
        } else if request.path.ends_with("lr_xmp_to_c1.php") {
            r#"{"status":"success","costyle_content":"<costyle/>","new_gold":98,"gold_deducted":2}"#
        } else {
            "{}"
        };
        Reply::json(200, body)
    });
    let service = Service::with_api(ApiClient::new_no_proxy(fake.base.clone()));
    let server = Arc::new(Server::with(service, dir.join("config.json"), None));
    server.login("a@b.c", "pw", false).unwrap();
    let processor = Billed::new(server.clone());
    (fake, server, processor)
}

fn run(processor: &Billed, request: JobRequest) -> Result<JobReport, JobError> {
    processor.run(request, &ProgressHandle::new())
}

#[test]
fn lr_presets_are_converted_one_by_one_and_charged_by_the_server() {
    let dir = tempdir().unwrap();
    let (fake, server, processor) = setup(dir.path());
    let folder = dir.path().join("lr");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("Warm.xmp"), "<x/>").unwrap();
    fs::write(folder.join("Cold.lrtemplate"), "s = {}").unwrap();

    let request = JobRequest::Preset(PresetRequest {
        mode: PresetMode::LrToC1,
        source_dir: folder.clone(),
        offsets: Vec::new(),
    });
    let report = run(&processor, request).unwrap();

    assert_eq!((report.processed, report.skipped), (2, 0));
    assert!(matches!(&*report.payload, JobPayload::Log(log) if log.len() == 2));
    assert_eq!(fake.requests_to("/lr_xmp_to_c1.php").len(), 2);
    assert!(
        folder.join("Warm_Converted.costyle").exists()
            && folder.join("Cold_Converted.costyle").exists()
    );
    assert_eq!(server.snapshot().account.unwrap().wallet.gold, 98);
}

#[test]
fn c1_batches_charge_once_then_edit_in_place_with_a_backup() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let folder = dir.path().join("cos");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("IMG_1.ARW.cos"), COS).unwrap();
    fs::write(folder.join("IMG_2.ARW.cos"), COS).unwrap();

    let request = JobRequest::Preset(PresetRequest {
        mode: PresetMode::C1ToC1,
        source_dir: folder.clone(),
        offsets: vec![(Param::Exposure, 0.5)],
    });
    let report = run(&processor, request).unwrap();

    assert_eq!(report.processed, 2);
    assert_eq!(fake.requests_to("/deduct_balance.php").len(), 1);
    assert_ne!(
        fs::read_to_string(folder.join("IMG_1.ARW.cos")).unwrap(),
        COS
    );
    let backup = report.backup_dir.unwrap().join("IMG_1.ARW.cos");
    assert_eq!(fs::read_to_string(backup).unwrap(), COS);
}

#[test]
fn mix_writes_xmp_files_into_the_chosen_folder() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let (cos, out) = (dir.path().join("cos"), dir.path().join("raw"));
    fs::create_dir(&cos).unwrap();
    fs::write(cos.join("IMG_1.ARW.cos"), COS).unwrap();
    let template = dir.path().join("mau.xmp");
    fs::write(&template, XMP).unwrap();

    let request = JobRequest::C1XmpMix(MixRequest {
        cos_dir: cos,
        template_xmp: template,
        out_dir: out.clone(),
        params: vec![(Param::Exposure, 0.0)],
        rotation: true,
    });
    let report = run(&processor, request).unwrap();

    assert_eq!((report.processed, report.skipped), (1, 0));
    assert!(
        out.join("IMG_1.xmp").exists(),
        "{:?}",
        fs::read_dir(&out).unwrap().collect::<Vec<_>>()
    );
    assert!(fake.requests_to("/c1_to_xmp.php").is_empty());
}

#[test]
fn an_empty_folder_is_not_charged() {
    let dir = tempdir().unwrap();
    let (fake, _, processor) = setup(dir.path());
    let request = JobRequest::Preset(PresetRequest {
        mode: PresetMode::LrToLr,
        source_dir: dir.path().join("trong"),
        offsets: vec![(Param::Exposure, 0.1)],
    });
    fs::create_dir(dir.path().join("trong")).unwrap();
    assert_eq!(
        run(&processor, request).unwrap_err(),
        JobError::Known(Reason::NothingToScan)
    );
    assert!(fake.requests_to("/deduct_balance.php").is_empty());
}
