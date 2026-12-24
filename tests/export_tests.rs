use sstv_crt::web;
use std::process::Command;

#[test]
fn export_web_is_standalone() {
    let html = web::standalone_html();
    assert!(html.contains("<html"));
    assert!(html.contains("SSTV-CRT"));
    assert!(html.contains("TRANSMIT"));
    assert!(!html.contains("http://"));
    assert!(!html.contains("https://"));
    assert!(!html.contains("src=\"/lab.js\""));
    assert!(!html.contains("href=\"/lab.css\""));
    let start = html.find("<script>").expect("script");
    let end = html.rfind("</script>").expect("script end");
    let js = &html[start + 8..end];
    assert!(js.contains("function encodeImage"));
    let tmp = std::env::temp_dir().join("sstv-crt-export-check.js");
    std::fs::write(&tmp, js).expect("write js");
    if Command::new("node").arg("--version").output().is_ok() {
        let status = Command::new("node")
            .arg("--check")
            .arg(&tmp)
            .status()
            .expect("node check");
        assert!(status.success(), "exported JS failed node --check");
    }
}
