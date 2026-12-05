use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TomcatServer {
    pub id: String,
    pub name: String,
    pub tomcat_home: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub major_version: u32,
    #[serde(default)]
    pub is_tomee: bool,
    #[serde(default = "default_http_port")]
    pub default_http_port: u16,
    #[serde(default = "default_admin_port")]
    pub default_admin_port: u16,
    #[serde(default)]
    pub is_default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BeforeLaunchBuild {
    Auto,
    None,
    MavenCompile,
    GradleClasses,
}

impl Default for BeforeLaunchBuild {
    fn default() -> Self {
        Self::Auto
    }
}

impl BeforeLaunchBuild {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::None => "none",
            Self::MavenCompile => "maven-compile",
            Self::GradleClasses => "gradle-classes",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim() {
            "none" => Self::None,
            "maven-compile" => Self::MavenCompile,
            "gradle-classes" => Self::GradleClasses,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartTomcatConfig {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub project_root: String,
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub catalina_base: String,
    #[serde(default)]
    pub deployment_dir: String,
    #[serde(default)]
    pub module_path: String,
    #[serde(default = "default_context_path")]
    pub context_path: String,
    #[serde(default = "default_http_port")]
    pub http_port: u16,
    #[serde(default = "default_admin_port")]
    pub admin_port: u16,
    #[serde(default)]
    pub ajp_enabled: bool,
    #[serde(default = "default_ajp_port")]
    pub ajp_port: u16,
    #[serde(default = "default_ssl_port")]
    pub ssl_port: u16,
    #[serde(default)]
    pub ssl_enabled: bool,
    #[serde(default)]
    pub ssl_keystore_path: String,
    #[serde(default)]
    pub ssl_keystore_pass: String,
    #[serde(default = "default_uri_encoding")]
    pub uri_encoding: String,
    #[serde(default = "default_vm_options")]
    pub vm_options: String,
    #[serde(default)]
    pub env_vars: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub pass_parent_envs: bool,
    #[serde(default)]
    pub extra_classpath: Vec<String>,
    #[serde(default)]
    pub context_xml_path: String,
    #[serde(default = "default_true")]
    pub reloadable: bool,
    #[serde(default)]
    pub allow_linking: bool,
    #[serde(default = "default_true")]
    pub caching_allowed: bool,
    #[serde(default = "default_cache_max_size")]
    pub cache_max_size: u32,
    #[serde(default)]
    pub open_browser: bool,
    #[serde(default)]
    pub deploy_tomcat_apps: bool,
    #[serde(default)]
    pub clean_work_dir: bool,
    #[serde(default)]
    pub include_provided: bool,
    #[serde(default)]
    pub preserve_custom_conf: bool,
    #[serde(default)]
    pub jre_home: String,
    #[serde(default)]
    pub before_launch_build: BeforeLaunchBuild,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedWebapp {
    pub module_path: String,
    pub module_name: String,
    #[serde(default)]
    pub module_key: String,
    pub deployment_dir: String,
    pub suggested_context_path: String,
    pub build_tool: String,
    pub has_web_xml: bool,
    pub packaging: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyCoord {
    pub group: String,
    pub artifact: String,
    pub version: String,
    pub scope: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningSession {
    pub operation_id: String,
    pub config_id: String,
    pub config_name: String,
    pub project_root: String,
    pub http_port: u16,
    pub admin_port: u16,
    pub ssl_enabled: bool,
    pub ssl_port: u16,
    pub context_path: String,
    pub debug: bool,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSpec {
    pub config_id: String,
    pub config_name: String,
    pub project_root: String,
    pub tomcat_home: String,
    pub major_version: u32,
    pub catalina_base: String,
    pub deployment_dir: String,
    pub module_path: String,
    pub context_path: String,
    pub http_port: u16,
    pub admin_port: u16,
    #[serde(default)]
    pub ajp_enabled: bool,
    #[serde(default = "default_ajp_port")]
    pub ajp_port: u16,
    pub ssl_port: u16,
    pub ssl_enabled: bool,
    #[serde(default)]
    pub ssl_keystore_path: String,
    #[serde(default)]
    pub ssl_keystore_pass: String,
    pub uri_encoding: String,
    pub vm_options_list: Vec<String>,
    pub extra_classpath: Vec<String>,
    pub context_xml_path: String,
    pub reloadable: bool,
    #[serde(default)]
    pub allow_linking: bool,
    #[serde(default = "default_true")]
    pub caching_allowed: bool,
    #[serde(default = "default_cache_max_size")]
    pub cache_max_size: u32,
    pub deploy_tomcat_apps: bool,
    pub clean_work_dir: bool,
    pub include_provided: bool,
    pub preserve_custom_conf: bool,
    pub jre_home: String,
    pub before_launch_build: String,
    #[serde(default)]
    pub open_idea_data_dir: String,
    pub dependencies: Vec<DependencyCoord>,
    pub sibling_modules: Vec<String>,
    #[serde(default)]
    pub env_vars: BTreeMap<String, String>,
    #[serde(default = "default_true")]
    pub pass_parent_envs: bool,
    #[serde(default)]
    pub apply_env_in_child: bool,
    #[serde(default)]
    pub debug_child: bool,
    #[serde(default)]
    pub open_browser: bool,
    #[serde(default)]
    pub app_url: String,
    pub child_env_overrides: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub name: String,
    pub tomcat_home: String,
    #[serde(default)]
    pub server_info: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub major_version: u32,
    #[serde(default)]
    pub is_tomee: bool,
    #[serde(default = "default_http_port")]
    pub default_http_port: u16,
    #[serde(default = "default_admin_port")]
    pub default_admin_port: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClasspathResult {
    #[serde(default)]
    pub classes_dirs: Vec<String>,
    #[serde(default)]
    pub jar_files: Vec<String>,
    #[serde(default)]
    pub missing_artifacts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewResult {
    #[serde(default)]
    pub server_xml: String,
    #[serde(default)]
    pub context_xml: String,
    #[serde(default)]
    pub context_file_name: String,
    #[serde(default)]
    pub catalina_base: String,
    #[serde(default)]
    pub classes_dirs: Vec<String>,
    #[serde(default)]
    pub jar_files: Vec<String>,
    #[serde(default)]
    pub missing_artifacts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterializeResult {
    #[serde(default)]
    pub catalina_base: String,
    #[serde(default)]
    pub server_xml_path: String,
    #[serde(default)]
    pub context_xml_path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildResult {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub output: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogsResult {
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub selected_file: String,
    #[serde(default)]
    pub content: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedJdk {
    pub name: String,
    pub home: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub major_version: u32,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub is_project_default: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectScan {
    pub project_root: String,
    pub project_name: String,
    pub webapps: Vec<DetectedWebapp>,
    pub module_paths: Vec<String>,
    pub build_tool: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportedIdeaConfig {
    pub name: String,
    pub server_hint: String,
    pub deployment_dir: String,
    pub module_hint: String,
    pub context_path: String,
    pub catalina_base: String,
    pub http_port: Option<u16>,
    pub admin_port: Option<u16>,
    pub ajp_port: Option<u16>,
    pub ssl_port: Option<u16>,
    pub vm_options: String,
    pub extra_classpath: Vec<String>,
    pub env_vars: BTreeMap<String, String>,
    pub pass_parent_envs: bool,
}

fn default_http_port() -> u16 {
    8080
}
fn default_admin_port() -> u16 {
    8005
}
fn default_ajp_port() -> u16 {
    8009
}
fn default_ssl_port() -> u16 {
    8443
}
fn default_cache_max_size() -> u32 {
    102400
}
fn default_context_path() -> String {
    "/".to_owned()
}
fn default_uri_encoding() -> String {
    "UTF-8".to_owned()
}
fn default_vm_options() -> String {
    "-Dfile.encoding=UTF-8".to_owned()
}
fn default_true() -> bool {
    true
}

pub fn validate_port(port: u16, label: &str) -> Result<u16, String> {
    if port == 0 {
        return Err(format!("{label} must be between 1 and 65535"));
    }
    Ok(port)
}

pub fn normalize_context_path(raw: &str) -> String {
    let mut trimmed = raw.trim().to_owned();
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_owned();
    }
    while trimmed.ends_with('/') && trimmed.len() > 1 {
        trimmed.pop();
    }
    if !trimmed.starts_with('/') {
        trimmed.insert(0, '/');
    }
    trimmed
}

pub fn context_xml_filename(context_path: &str) -> String {
    let norm = normalize_context_path(context_path);
    if norm == "/" {
        "ROOT.xml".to_owned()
    } else {
        format!("{}.xml", norm[1..].replace('/', "#"))
    }
}

pub fn build_app_url(cfg: &SmartTomcatConfig) -> String {
    let ctx = normalize_context_path(&cfg.context_path);
    let suffix = if ctx == "/" {
        "/".to_owned()
    } else {
        format!("{ctx}/")
    };
    if cfg.ssl_enabled && cfg.ssl_port > 0 {
        format!("https://localhost:{}{}", cfg.ssl_port, suffix)
    } else {
        format!("http://localhost:{}{}", cfg.http_port, suffix)
    }
}

/// Ensures `cfg-<sanitized>` always satisfies OpenIDEA `validate_item_id` (`[a-z0-9][a-z0-9._-]*`, <= 64 chars).
pub fn sanitize_config_id(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || matches!(lower, '.' | '_' | '-') {
            out.push(lower);
        } else if !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == '-' || c == '.' || c == '_');
    if trimmed.is_empty() {
        "default".to_owned()
    } else if !trimmed.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) {
        format!("c{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

pub fn stable_hash_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Splits JVM VM options respecting single/double quotes and backslash escapes.
pub fn parse_vm_options(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = raw.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\\' if !in_single => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn is_commonly_inherited_env(name: &str) -> bool {
    let upper = name.trim().to_ascii_uppercase();
    if upper.is_empty()
        || upper.starts_with("LC_")
        || upper.starts_with("XDG_")
        || matches!(
            upper.as_str(),
            "LD_PRELOAD"
                | "LD_AUDIT"
                | "LD_LIBRARY_PATH"
                | "DYLD_INSERT_LIBRARIES"
                | "DYLD_LIBRARY_PATH"
                | "DYLD_FRAMEWORK_PATH"
                | "DYLD_FALLBACK_LIBRARY_PATH"
                | "DYLD_FALLBACK_FRAMEWORK_PATH"
        )
    {
        return true;
    }
    matches!(
        upper.as_str(),
        "PATH"
            | "HOME"
            | "USER"
            | "LOGNAME"
            | "SHELL"
            | "TMPDIR"
            | "TEMP"
            | "TMP"
            | "LANG"
            | "LANGUAGE"
            | "JAVA_HOME"
            | "JRE_HOME"
            | "JDK_HOME"
            | "CATALINA_HOME"
            | "CATALINA_BASE"
            | "CLASSPATH"
            | "JAVA_TOOL_OPTIONS"
            | "PWD"
            | "OLDPWD"
            | "SHLVL"
            | "TERM"
            | "TZ"
            | "DISPLAY"
            | "WAYLAND_DISPLAY"
            | "HOMEBREW_PREFIX"
            | "COMSPEC"
            | "SYSTEMROOT"
            | "WINDIR"
            | "APPDATA"
            | "LOCALAPPDATA"
            | "USERPROFILE"
            | "PROGRAMFILES"
            | "PROGRAMFILES(X86)"
            | "OS"
            | "NUMBER_OF_PROCESSORS"
            | "COMPUTERNAME"
            | "USERNAME"
            | "SSH_AUTH_SOCK"
            | "__CF_USER_TEXT_ENCODING"
    )
}

pub fn filter_safe_launch_env(
    env_vars: &BTreeMap<String, String>,
) -> (Vec<(String, String)>, BTreeMap<String, String>) {
    let mut safe = Vec::new();
    let mut child_overrides = BTreeMap::new();
    for (k, v) in env_vars {
        let key = k.trim();
        if key.is_empty() || key.len() > 256 || key.contains('=') || key.contains('\0') {
            continue;
        }
        if v.len() > 4096 || v.contains('\0') {
            continue;
        }
        if is_commonly_inherited_env(key) || safe.len() >= 64 {
            child_overrides.insert(key.to_owned(), v.clone());
        } else {
            safe.push((key.to_owned(), v.clone()));
        }
    }
    (safe, child_overrides)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_path_and_filename_normalization() {
        assert_eq!(normalize_context_path(""), "/");
        assert_eq!(normalize_context_path("/"), "/");
        assert_eq!(normalize_context_path("demo/"), "/demo");
        assert_eq!(normalize_context_path("/api/v1/"), "/api/v1");
        assert_eq!(context_xml_filename("/"), "ROOT.xml");
        assert_eq!(context_xml_filename("demo"), "demo.xml");
        assert_eq!(context_xml_filename("/api/v1/"), "api#v1.xml");
    }

    #[test]
    fn sanitize_id_matches_host_rules() {
        let id = sanitize_config_id("My App / Admin (Dev)");
        assert!(!id.is_empty());
        assert!(id.len() <= 48);
        assert!(id.chars().next().unwrap().is_ascii_alphanumeric());
        assert!(id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-')));
    }

    #[test]
    fn vm_options_splitting_handles_quotes() {
        let opts = parse_vm_options(r#"-Xmx1024m -Dapp.name="My Web App" -Dfoo='bar baz'"#);
        assert_eq!(opts, vec!["-Xmx1024m", "-Dapp.name=My Web App", "-Dfoo=bar baz"]);
    }

    #[test]
    fn env_filtering_separates_inherited_vars() {
        let mut map = BTreeMap::new();
        map.insert("PATH".into(), "/custom/bin".into());
        map.insert("SPRING_PROFILES_ACTIVE".into(), "dev".into());
        let (safe, overrides) = filter_safe_launch_env(&map);
        assert_eq!(safe, vec![("SPRING_PROFILES_ACTIVE".to_owned(), "dev".to_owned())]);
        assert_eq!(overrides.get("PATH").map(String::as_str), Some("/custom/bin"));
    }
}
