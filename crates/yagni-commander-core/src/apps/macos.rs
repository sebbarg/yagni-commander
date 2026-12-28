//! macOS: Launch Services' applications for a file, through `NSWorkspace`
//! (before macOS 12 only the default one). Started with `open -a`.

use std::io;
use std::path::{Path, PathBuf};

use objc2::available;
use objc2::rc::Retained;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSFileManager, NSString, NSURL};

use super::App;

pub(super) fn apps(file: &Path) -> io::Result<Vec<App>> {
    let text = file
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path is not UTF-8"))?;
    let workspace = NSWorkspace::sharedWorkspace();
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let default_url = workspace.URLForApplicationToOpenURL(&url);
    // The full list needs macOS 12: the call would end the app on macOS 11.
    let bundles: Vec<Retained<NSURL>> = if available!(macos = 12.0) {
        workspace.URLsForApplicationsToOpenURL(&url).to_vec()
    } else {
        default_url.iter().cloned().collect()
    };
    let default = default_url
        .and_then(|app| app.path())
        .map(|path| path.to_string());
    let manager = NSFileManager::defaultManager();
    let dir = file
        .parent()
        .map_or_else(|| PathBuf::from("/"), Path::to_path_buf);
    let apps = bundles
        .iter()
        .filter_map(|app| app.path().map(|path| path.to_string()))
        .map(|bundle| {
            // As Finder shows it: "Visual Studio Code", not the bundle's
            // file name.
            let name = manager
                .displayNameAtPath(&NSString::from_str(&bundle))
                .to_string();
            App {
                name: name.strip_suffix(".app").unwrap_or(&name).to_owned(),
                default: default.as_deref() == Some(bundle.as_str()),
                program: "open".into(),
                args: vec!["-a".into(), bundle.into(), file.as_os_str().to_owned()],
                dir: dir.clone(),
            }
        })
        .collect();
    Ok(apps)
}
