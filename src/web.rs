use crate::error::{Error, Result};
use std::fs;
use std::path::Path;

pub const INDEX_HTML: &str = include_str!("web/assets/index.html");
pub const LAB_CSS: &str = include_str!("web/assets/lab.css");
pub const LAB_JS: &str = include_str!("web/assets/lab.js");

pub fn export_standalone(path: &Path) -> Result<()> {
    let html = standalone_html();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(path, html)?;
    Ok(())
}

pub fn standalone_html() -> String {
    INDEX_HTML
        .replace("<link rel=\"stylesheet\" href=\"/lab.css\">", "")
        .replace("<script src=\"/lab.js\"></script>", "")
        .replace("/*__LAB_CSS__*/", LAB_CSS)
        .replace("/*__LAB_JS__*/", LAB_JS)
}

pub fn served_index() -> String {
    INDEX_HTML.to_string()
}

pub fn ensure_assets_present() -> Result<()> {
    if !INDEX_HTML.contains("SSTV-CRT") && !INDEX_HTML.contains("sstv-crt")
        || !LAB_JS.contains("encodeImage")
        || !LAB_CSS.contains("#c0c0c0")
    {
        return Err(Error::msg("embedded lab assets are missing"));
    }
    Ok(())
}
