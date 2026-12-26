use std::process::Command;

pub(crate) fn runs(pid: &str, any_of: &[&str]) -> bool {
    let output = Command::new("ps")
        .args(["-ww", "-o", "stat=,args=", "-p", pid.trim()])
        .output()
        .unwrap();
    let line = String::from_utf8_lossy(&output.stdout);
    let line = line.trim();
    !line.is_empty() && !line.starts_with('Z') && any_of.iter().any(|part| line.contains(part))
}
