//! Laboratory TLS certificate generation and per-prefix CA trust.
//!
//! Verification is never disabled: the stable client validates the
//! laboratory certificate like any other CA-issued certificate. The CA
//! is trusted only inside the isolated laboratory prefix's root store;
//! no macOS trust-store modification is performed.

use std::path::Path;
use std::process::Command;

use crate::paths::LabPaths;
use crate::runtime::RuntimeCandidate;

const SAN_EXT: &str = "subjectAltName=DNS:localhost,DNS:*.localhost,DNS:c.localhost,DNS:osu.localhost,DNS:a.localhost,DNS:b.localhost,DNS:ce.localhost,DNS:c1.localhost,DNS:c2.localhost,DNS:c3.localhost,DNS:c4.localhost,DNS:c5.localhost,DNS:c6.localhost,DNS:c7.localhost,DNS:s.localhost,DNS:i.localhost,DNS:assets.localhost\nbasicConstraints=CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectKeyIdentifier=hash\nauthorityKeyIdentifier=keyid,issuer\n";

const CA_EXT: &str = "basicConstraints=critical,CA:TRUE\nkeyUsage=critical,keyCertSign,cRLSign\nsubjectKeyIdentifier=hash\nauthorityKeyIdentifier=keyid:always,issuer\n";

pub const LAB_CA_REG_KEY: &str = "NAGOYALABCA000000000000000000000000000001";

/// Locate an OpenSSL CLI. Homebrew's OpenSSL 3 is preferred on macOS
/// because it emits Subject/Authority Key Identifier extensions that
/// Python/OpenSSL 3 strict verification requires; LibreSSL is fallback.
pub fn openssl_program() -> std::path::PathBuf {
    if let Ok(explicit) = std::env::var("NAGOYA_OPENSSL") {
        if !explicit.trim().is_empty() {
            return std::path::PathBuf::from(explicit);
        }
    }
    for candidate in [
        "/opt/homebrew/opt/openssl@3/bin/openssl",
        "/opt/homebrew/opt/openssl@4/bin/openssl",
        "/usr/local/opt/openssl@3/bin/openssl",
        "/usr/local/opt/openssl@4/bin/openssl",
        "/opt/homebrew/bin/openssl",
        "/usr/local/bin/openssl",
    ] {
        let p = std::path::Path::new(candidate);
        if p.is_file() {
            return p.to_path_buf();
        }
    }
    std::path::PathBuf::from("openssl")
}

fn run(args: &[&str]) -> Result<(), String> {
    let status = Command::new(openssl_program())
        .args(args)
        .status()
        .map_err(|e| format!("failed to run openssl: {e}"))?;
    if !status.success() {
        return Err(format!("openssl {args:?} failed ({status})"));
    }
    Ok(())
}

fn openssl_capture(args: &[&str]) -> Option<String> {
    let out = Command::new(openssl_program()).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn cert_not_expired(path: &Path) -> bool {
    Command::new(openssl_program())
        .args(["x509", "-in"])
        .arg(path)
        .args(["-noout", "-checkend", "0"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Validate the existing certificate chain and hostname using commands
/// available in macOS's LibreSSL as well as OpenSSL 3.
pub fn lab_certs_valid(paths: &LabPaths) -> bool {
    if !paths.ca_cert().is_file()
        || !paths.server_cert().is_file()
        || !paths.server_key().is_file()
        || !paths.backup_ca_key().is_file()
        || !cert_not_expired(&paths.ca_cert())
        || !cert_not_expired(&paths.server_cert())
    {
        return false;
    }
    let chain_ok = Command::new(openssl_program())
        .args(["verify", "-CAfile"])
        .arg(paths.ca_cert())
        .arg(paths.server_cert())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !chain_ok {
        return false;
    }
    let text = openssl_capture(&[
        "x509",
        "-in",
        &paths.server_cert().to_string_lossy(),
        "-noout",
        "-text",
    ])
    .unwrap_or_default();
    let lower = text.to_ascii_lowercase();
    lower.contains("dns:c.localhost")
        && !lower.contains("ca:true")
        && lower.contains("authority key identifier")
        && lower.contains("subject key identifier")
}

fn ca_valid(paths: &LabPaths) -> bool {
    if !paths.ca_cert().is_file()
        || !paths.backup_ca_key().is_file()
        || !cert_not_expired(&paths.ca_cert())
    {
        return false;
    }
    let text = openssl_capture(&[
        "x509",
        "-in",
        &paths.ca_cert().to_string_lossy(),
        "-noout",
        "-text",
    ])
    .unwrap_or_default();
    let lower = text.to_ascii_lowercase();
    if !lower.contains("ca:true") || !lower.contains("subject key identifier") {
        return false;
    }
    let self_ok = Command::new(openssl_program())
        .args(["verify", "-CAfile"])
        .arg(paths.ca_cert())
        .arg(paths.ca_cert())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let marker_ok = std::fs::read_to_string(ca_marker(paths))
        .map(|m| {
            ca_fingerprint(&paths.ca_cert())
                .map(|fp| m.trim() == fp)
                .unwrap_or(false)
        })
        .unwrap_or(false);
    // If trust was not yet imported (fresh setup) the marker is absent,
    // which is fine; a *mismatched* marker means CA rotation requires a
    // new server certificate/signature check.
    self_ok && (marker_ok || !ca_marker(paths).is_file())
}

fn generate_ca(paths: &LabPaths) -> Result<(), String> {
    let ca_crt = paths.ca_cert();
    let ca_key = paths.backup_ca_key();
    let _ = std::fs::remove_file(&ca_crt);
    let _ = std::fs::remove_file(&ca_key);
    let ca_csr = paths.certs_dir().join("lab-ca.csr");
    let ca_ext = paths.certs_dir().join("lab-ca.ext");
    std::fs::write(&ca_ext, CA_EXT).map_err(|e| e.to_string())?;
    run(&["genrsa", "-out", &ca_key.to_string_lossy(), "4096"])?;
    run(&[
        "req",
        "-new",
        "-key",
        &ca_key.to_string_lossy(),
        "-subj",
        "/CN=Nagoya macOS Lab CA/O=Nagoya Client Lab",
        "-out",
        &ca_csr.to_string_lossy(),
    ])?;
    run(&[
        "x509",
        "-req",
        "-in",
        &ca_csr.to_string_lossy(),
        "-signkey",
        &ca_key.to_string_lossy(),
        "-sha256",
        "-days",
        "3650",
        "-extfile",
        &ca_ext.to_string_lossy(),
        "-out",
        &ca_crt.to_string_lossy(),
    ])?;
    let _ = std::fs::remove_file(&ca_csr);
    Ok(())
}

fn generate_server(paths: &LabPaths) -> Result<(), String> {
    let ca_crt = paths.ca_cert();
    let ca_key = paths.backup_ca_key();
    let srv_crt = paths.server_cert();
    let srv_key = paths.server_key();
    let _ = std::fs::remove_file(&srv_crt);
    let _ = std::fs::remove_file(&srv_key);
    let csr = paths.certs_dir().join("lab-server.csr");
    let ext = paths.certs_dir().join("lab-server.ext");
    std::fs::write(&ext, SAN_EXT).map_err(|e| e.to_string())?;
    run(&["genrsa", "-out", &srv_key.to_string_lossy(), "2048"])?;
    run(&[
        "req",
        "-new",
        "-key",
        &srv_key.to_string_lossy(),
        "-subj",
        "/CN=c.localhost/O=Nagoya Client Lab",
        "-out",
        &csr.to_string_lossy(),
    ])?;
    run(&[
        "x509",
        "-req",
        "-in",
        &csr.to_string_lossy(),
        "-CA",
        &ca_crt.to_string_lossy(),
        "-CAkey",
        &ca_key.to_string_lossy(),
        "-CAcreateserial",
        "-out",
        &srv_crt.to_string_lossy(),
        "-days",
        "825",
        "-sha256",
        "-extfile",
        &ext.to_string_lossy(),
    ])?;
    let _ = std::fs::remove_file(&csr);
    Ok(())
}

/// Generate the lab CA and wildcard `.localhost` server certificate when
/// missing or invalid. Only files inside the isolated laboratory certs
/// directory are replaced.
pub fn ensure_lab_certs(paths: &LabPaths) -> Result<(), String> {
    std::fs::create_dir_all(paths.certs_dir()).map_err(|e| e.to_string())?;
    if !ca_valid(paths) {
        generate_ca(paths)?;
        // A new CA invalidates any server certificate signed by the old
        // one; regenerate it unconditionally and require re-import.
        generate_server(paths)?;
    } else if !lab_certs_valid(paths) {
        generate_server(paths)?;
    }
    restrict(&paths.backup_ca_key());
    restrict(&paths.server_key());
    Ok(())
}

/// Fingerprint of the lab CA PEM file used to detect CA rotation.
pub fn ca_fingerprint(ca_cert: &Path) -> Option<String> {
    let bytes = std::fs::read(ca_cert).ok()?;
    Some(crate::manifest::sha256_bytes(&bytes))
}

pub fn ca_marker(paths: &LabPaths) -> std::path::PathBuf {
    paths.prefix().join(".nagoya-lab-ca-sha256")
}

fn restrict(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Build the registry patch that adds the DER CA blob to the prefix
/// LocalMachine Root store.
pub fn ca_reg_content(der: &[u8]) -> String {
    let hex = der
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "Windows Registry Editor Version 5.00\r\n\r\n[-HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\SystemCertificates\\ROOT\\Certificates\\{LAB_CA_REG_KEY}]\r\n\r\n[HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\SystemCertificates\\ROOT\\Certificates\\{LAB_CA_REG_KEY}]\r\n\"Blob\"=hex:{hex}\r\n"
    )
}

fn ca_reg_key_present(paths: &LabPaths) -> bool {
    ["system.reg", "user.reg"].iter().any(|name| {
        std::fs::read_to_string(paths.prefix().join(name))
            .map(|text| text.contains(LAB_CA_REG_KEY))
            .unwrap_or(false)
    })
}

/// Returns true when the isolated prefix registry contains the
/// laboratory CA key *and* its marker matches the current CA.
pub fn ca_trusted_in_prefix(paths: &LabPaths) -> bool {
    if !ca_reg_key_present(paths) {
        return false;
    }
    let marker = std::fs::read_to_string(ca_marker(paths))
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    match ca_fingerprint(&paths.ca_cert()) {
        Some(fp) => !marker.is_empty() && marker == fp,
        None => false,
    }
}

/// Import the laboratory CA into the isolated prefix root store via
/// Wine's own regedit. Only the dedicated prefix is touched.
pub fn import_ca_into_prefix(
    paths: &LabPaths,
    runtime: &RuntimeCandidate,
    ca_cert: &Path,
) -> Result<bool, String> {
    if !ca_cert.is_file() {
        return Err(format!("CA certificate not found: {}", ca_cert.display()));
    }
    if ca_trusted_in_prefix(paths) {
        return Ok(false);
    }
    let der_path = paths.certs_dir().join("lab-ca.der");
    let status = Command::new(openssl_program())
        .args(["x509", "-in"])
        .arg(ca_cert)
        .args(["-outform", "DER", "-out"])
        .arg(&der_path)
        .status()
        .map_err(|e| format!("openssl failed: {e}"))?;
    if !status.success() {
        return Err("openssl failed to convert CA to DER".into());
    }
    let der = std::fs::read(&der_path).map_err(|e| e.to_string())?;
    let reg_path = paths.certs_dir().join("lab-ca-reg.reg");
    std::fs::write(&reg_path, ca_reg_content(&der)).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(&runtime.wine);
    cmd.arg("regedit")
        .arg(&reg_path)
        .env("WINEPREFIX", paths.prefix())
        .env("WINEDEBUG", "-all")
        .env_remove("WINEARCH");
    for (k, v) in &runtime.env {
        cmd.env(k, v);
    }
    let log = paths.logs_dir().join("ca-import.log");
    let res = crate::util::run_bounded(&mut cmd, &log, std::time::Duration::from_secs(120))
        .map_err(|e| format!("failed to run wine regedit: {e}"))?;
    if res.timed_out {
        return Err("timed out importing CA into prefix".into());
    }
    if !res.status.map(|s| s.success()).unwrap_or(false) {
        return Err(format!(
            "wine regedit failed importing CA (see {})",
            log.display()
        ));
    }
    // Wine's registry may be flushed by wineserver shortly after regedit
    // returns; poll briefly before declaring failure.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !ca_reg_key_present(paths) && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if !ca_reg_key_present(paths) {
        return Err("CA registry key not present after import".into());
    }
    let fp =
        ca_fingerprint(ca_cert).ok_or_else(|| "cannot fingerprint CA certificate".to_owned())?;
    std::fs::write(ca_marker(paths), format!("{fp}\n")).map_err(|e| e.to_string())?;
    // Shut down the helper services started by regedit so setup/repair
    // leave no stray prefix processes and registry writes stay settled.
    let _ = Command::new(&runtime.wineserver)
        .arg("-k")
        .env("WINEPREFIX", paths.prefix())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    std::thread::sleep(std::time::Duration::from_millis(400));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_blob_is_hex_encoded_and_well_formed() {
        let reg = ca_reg_content(&[0x30, 0x82, 0x00, 0xff]);
        assert!(reg.contains("Windows Registry Editor Version 5.00"));
        assert!(reg.contains(LAB_CA_REG_KEY));
        assert!(reg.contains("\"Blob\"=hex:30,82,00,ff"));
        assert!(reg.ends_with("\r\n"));
    }

    #[test]
    fn trust_detection_requires_registry_key_and_matching_ca_marker() {
        let dir = tempfile::tempdir().unwrap();
        let paths = LabPaths::new(dir.path());
        std::fs::create_dir_all(paths.prefix()).unwrap();
        std::fs::create_dir_all(paths.certs_dir()).unwrap();
        std::fs::write(
            paths.ca_cert(),
            "-----BEGIN CERTIFICATE-----\nfake\n-----END CERTIFICATE-----\n",
        )
        .unwrap();
        assert!(!ca_trusted_in_prefix(&paths));
        std::fs::write(
            paths.prefix().join("system.reg"),
            format!("[HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\SystemCertificates\\ROOT\\Certificates\\{LAB_CA_REG_KEY}]\n"),
        )
        .unwrap();
        assert!(!ca_trusted_in_prefix(&paths));
        let fp = ca_fingerprint(&paths.ca_cert()).unwrap();
        std::fs::write(ca_marker(&paths), fp).unwrap();
        assert!(ca_trusted_in_prefix(&paths));
        std::fs::write(paths.ca_cert(), "rotated\n").unwrap();
        assert!(!ca_trusted_in_prefix(&paths));
    }
}
