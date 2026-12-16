use std::path::Path;

pub(super) fn test_profile(executable: &Path) -> Option<&Path> {
    let directory = executable.parent()?;
    match directory.file_name()?.to_str()? {
        "deps" => directory.parent(),
        // Newer Cargo versions use <profile>/build/<package>/<hash>/out.
        "out" => {
            let build = directory.ancestors().nth(3)?;
            if build.file_name()? == "build" {
                build.parent()
            } else {
                None
            }
        }
        _ => None,
    }
}
