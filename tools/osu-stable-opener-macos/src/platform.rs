//! Host platform detection and compatibility checks used by the macOS
//! opener. Pure parsing helpers are unit-tested; command wrappers are
//! read-only probes.

use std::process::Command;

/// Result of probing the host platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostInfo {
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub apple_silicon: bool,
    pub rosetta_available: bool,
    pub x86_64_execution: bool,
    pub logical_cpus: Option<u32>,
    pub memory_bytes: Option<u64>,
}

/// Parse `sw_vers -productVersion` output.
pub fn parse_macos_version(raw: &str) -> String {
    raw.trim().to_owned()
}

/// Whether the given Rust target arch / uname string is Apple Silicon.
pub fn is_apple_silicon(arch: &str) -> bool {
    matches!(arch.trim(), "arm64" | "aarch64")
}

/// Determine whether a host architecture requires Rosetta 2 to run
/// Wine (which is x86_64 in the verified macOS distributions).
pub fn needs_rosetta(host_arch: &str) -> bool {
    is_apple_silicon(host_arch)
}

/// Parse `sysctl -n hw.memsize`.
pub fn parse_memsize(raw: &str) -> Option<u64> {
    raw.trim().parse::<u64>().ok()
}

/// Parse `sysctl -n hw.ncpu`.
pub fn parse_cpu_count(raw: &str) -> Option<u32> {
    raw.trim().parse::<u32>().ok()
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    crate::util::capture(&mut cmd, std::time::Duration::from_secs(10)).map(|s| s.trim().to_owned())
}

/// Detect x86_64 execution support. On Apple Silicon this exercises
/// Rosetta 2 without creating user state.
pub fn x86_64_execution_available() -> bool {
    Command::new("arch")
        .args(["-x86_64", "/usr/bin/true"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Probe the running host without modifying it.
pub fn detect_host() -> HostInfo {
    let os = command_output("uname", &["-s"]).unwrap_or_else(|| "unknown".to_owned());
    let os_version =
        command_output("sw_vers", &["-productVersion"]).unwrap_or_else(|| "unknown".to_owned());
    let arch =
        command_output("uname", &["-m"]).unwrap_or_else(|| std::env::consts::ARCH.to_owned());
    let apple_silicon = needs_rosetta(&arch);
    let logical_cpus =
        command_output("sysctl", &["-n", "hw.ncpu"]).and_then(|s| parse_cpu_count(&s));
    let memory_bytes =
        command_output("sysctl", &["-n", "hw.memsize"]).and_then(|s| parse_memsize(&s));
    let x86_64_execution = x86_64_execution_available();
    HostInfo {
        os,
        os_version: parse_macos_version(&os_version),
        arch,
        apple_silicon,
        rosetta_available: if apple_silicon {
            x86_64_execution
        } else {
            true
        },
        x86_64_execution,
        logical_cpus,
        memory_bytes,
    }
}

/// True when the host is macOS on a supported architecture (Apple
/// Silicon or Intel x86_64).
pub fn supported_host(host: &HostInfo) -> bool {
    host.os == "Darwin" && (is_apple_silicon(&host.arch) || host.arch == "x86_64")
}

/// Human-readable architecture classification of a Mach-O binary via
/// `lipo -archs` (or `file` fallback), used to reject 32-bit-only Wine.
pub fn wine_binary_architectures(wine: &std::path::Path) -> Option<String> {
    let out = Command::new("lipo")
        .args(["-archs"])
        .arg(wine)
        .output()
        .ok()?;
    if out.status.success() {
        let text = String::from_utf8(out.stdout).ok()?;
        let t = text.trim();
        if !t.is_empty() {
            return Some(t.to_owned());
        }
    }
    let out = Command::new("file").arg(wine).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    if text.contains("arm64") {
        Some("arm64".to_owned())
    } else if text.contains("x86_64") {
        Some("x86_64".to_owned())
    } else {
        Some(text.trim().to_owned())
    }
}

/// Whether the architecture string describes an x86_64-capable Wine
/// binary (the verified route on Apple Silicon uses Rosetta 2).
pub fn supports_x86_64_windows_binaries(arch: &str) -> bool {
    arch.split_whitespace().any(|a| a == "x86_64")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_apple_silicon_and_rosetta_requirement() {
        assert!(is_apple_silicon("arm64"));
        assert!(is_apple_silicon("aarch64"));
        assert!(!is_apple_silicon("x86_64"));
        assert!(needs_rosetta("arm64"));
        assert!(!needs_rosetta("x86_64"));
    }

    #[test]
    fn parses_sysctl_values_strictly() {
        assert_eq!(parse_memsize("17179869184\n"), Some(17_179_869_184));
        assert_eq!(parse_memsize("abc"), None);
        assert_eq!(parse_cpu_count("10\n"), Some(10));
        assert_eq!(parse_cpu_count(""), None);
    }

    #[test]
    fn parses_version_and_arch_strings() {
        assert_eq!(parse_macos_version(" 27.2.1 \n"), "27.2.1");
        assert!(supports_x86_64_windows_binaries("x86_64"));
        assert!(supports_x86_64_windows_binaries("x86_64 arm64"));
        assert!(!supports_x86_64_windows_binaries("arm64"));
    }

    #[test]
    fn supported_host_requires_darwin_and_known_arch() {
        let base = HostInfo {
            os: "Darwin".into(),
            os_version: "27.2.1".into(),
            arch: "arm64".into(),
            apple_silicon: true,
            rosetta_available: true,
            x86_64_execution: true,
            logical_cpus: Some(10),
            memory_bytes: Some(16),
        };
        assert!(supported_host(&base));
        let mut linux = base.clone();
        linux.os = "Linux".into();
        assert!(!supported_host(&linux));
        let mut other = base.clone();
        other.arch = "riscv64".into();
        assert!(!supported_host(&other));
    }
}
