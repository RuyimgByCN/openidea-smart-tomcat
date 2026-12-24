use crate::model::{
    BuildResult, ClasspathResult, DetectedJdk, LaunchSpec, LogsResult, MaterializeResult,
    PreviewResult, ProbeResult, RunningSession, SmartTomcatConfig, TomcatServer, parse_vm_options,
    sanitize_config_id, stable_hash_hex,
};
use openidea_plugin::host::{Command, ProcessOptions};
use openidea_plugin::{CallBudget, Error, Project, host};

pub static LAUNCHER_JAR: &[u8] = include_bytes!("../launcher/smart-tomcat-launcher.jar");
const LAUNCHER_JAR_NAME: &str = concat!("smart-tomcat-launcher-", env!("CARGO_PKG_VERSION"), ".jar");
const RUST_LOG_READ_MAX_BYTES: u64 = 4 * 1024 * 1024;
pub const MIN_SCAN_BUDGET_MS: u32 = 300;
pub const MIN_COMMAND_BUDGET_MS: u32 = 500;
pub const MIN_BUILD_BUDGET_MS: u32 = 1000;

pub fn remaining_budget_ms(budget: CallBudget) -> u32 {
    match budget.answer_ms {
        Some(answer) => answer.min(budget.interrupt_ms),
        None => budget.interrupt_ms,
    }
}

pub fn has_call_budget(min_ms: u32) -> bool {
    remaining_budget_ms(host::call_budget()) >= min_ms
}

pub fn ensure_call_budget(min_ms: u32, operation: &str) -> Result<(), Error> {
    let remaining = remaining_budget_ms(host::call_budget());
    if remaining < min_ms {
        return Err(Error::Failed(format!(
            "Insufficient call budget ({remaining}ms remaining, need at least {min_ms}ms) to {operation}"
        )));
    }
    Ok(())
}

pub fn join_host_path(dir: &str, name: &str) -> String {
    let sep = if is_windows_path(dir) { '\\' } else { '/' };
    let trimmed = dir.trim_end_matches(['/', '\\']);
    format!("{trimmed}{sep}{name}")
}

pub fn is_windows_path(path: &str) -> bool {
    path.contains('\\')
        || (path.as_bytes().len() >= 2
            && path.as_bytes()[0].is_ascii_alphabetic()
            && path.as_bytes()[1] == b':')
}

pub fn default_catalina_base(plugin_dir: &str, project_root: &str, config_id: &str) -> String {
    let sep = if is_windows_path(plugin_dir) { '\\' } else { '/' };
    let trimmed = plugin_dir.trim_end_matches(['/', '\\']);
    let hash = stable_hash_hex(project_root);
    let safe_id = sanitize_config_id(config_id);
    format!("{trimmed}{sep}catalina-base{sep}{hash}-{safe_id}")
}

pub fn effective_catalina_base(
    plugin_dir: &str,
    cfg: &SmartTomcatConfig,
    project_root: &str,
) -> String {
    let custom = cfg.catalina_base.trim();
    if custom.is_empty() {
        default_catalina_base(plugin_dir, project_root, &cfg.id)
    } else if is_absolute_path(custom) || project_root.is_empty() {
        custom.to_owned()
    } else {
        join_host_path(project_root, custom)
    }
}

fn is_absolute_path(path: &str) -> bool {
    path.starts_with('/') || is_windows_path(path)
}

fn normalize_lexical_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let windows = is_windows_path(trimmed);
    let unified = trimmed.replace('\\', "/");
    let (prefix, rest) = if windows && unified.len() >= 2 && unified.as_bytes()[1] == b':' {
        (unified[..2].to_ascii_lowercase(), &unified[2..])
    } else if unified.starts_with('/') {
        ("/".to_owned(), &unified[1..])
    } else {
        (String::new(), unified.as_str())
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if let Some(last) = parts.last()
                    && *last != ".."
                {
                    parts.pop();
                } else if prefix.is_empty() {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let body = if windows {
        parts.join("/").to_ascii_lowercase()
    } else {
        parts.join("/")
    };
    if prefix == "/" {
        format!("/{body}")
    } else if !prefix.is_empty() {
        if rest.starts_with('/') || !body.is_empty() {
            format!("{prefix}/{body}")
        } else {
            prefix
        }
    } else {
        body
    }
}

fn is_same_or_nested_path(a: &str, b: &str) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    if a == "/" {
        return b.starts_with('/');
    }
    if b == "/" {
        return a.starts_with('/');
    }
    let a_prefix = format!("{a}/");
    let b_prefix = format!("{b}/");
    a.starts_with(&b_prefix) || b.starts_with(&a_prefix)
}

pub fn validate_catalina_base_not_home(catalina_base: &str, tomcat_home: &str) -> Result<(), String> {
    let base_norm = normalize_lexical_path(catalina_base);
    let home_norm = normalize_lexical_path(tomcat_home);
    if base_norm.is_empty() || home_norm.is_empty() {
        return Ok(());
    }
    if is_same_or_nested_path(&base_norm, &home_norm) {
        return Err(format!(
            "CATALINA_BASE ({catalina_base}) must be separate from CATALINA_HOME ({tomcat_home})."
        ));
    }
    Ok(())
}

pub fn ensure_launcher_jar() -> Result<(String, String), Error> {
    let dir = host::fs::plugin_dir()?;
    let jar_path = join_host_path(&dir, LAUNCHER_JAR_NAME);
    let needs_write = match host::fs::stat(&jar_path) {
        Ok(stat) => stat.size != LAUNCHER_JAR.len() as u64,
        Err(_) => true,
    };
    if needs_write {
        host::fs::write_bytes(&jar_path, LAUNCHER_JAR)?;
    }
    Ok((dir, jar_path))
}

pub fn write_launch_spec(plugin_dir: &str, spec: &LaunchSpec) -> Result<String, Error> {
    let hash = stable_hash_hex(&spec.project_root);
    let safe_id = sanitize_config_id(&spec.config_id);
    let file_name = format!("spec-{hash}-{safe_id}.json");
    let spec_path = join_host_path(plugin_dir, &file_name);
    let payload = serde_json::to_string_pretty(spec)
        .map_err(|e| Error::Failed(format!("Failed to serialize launch spec: {e}")))?;
    if let Ok(st) = host::fs::stat(&spec_path)
        && st.size == payload.len() as u64
        && host::fs::read_file(&spec_path).ok().as_deref() == Some(payload.as_str())
    {
        return Ok(spec_path);
    }
    host::fs::write_file(&spec_path, &payload)?;
    Ok(spec_path)
}

pub fn parse_java_major_version(output: &str) -> Option<u32> {
    for line in output.lines() {
        let Some(pos) = line.find("version \"") else {
            continue;
        };
        let rest = &line[pos + "version \"".len()..];
        let token = rest.split('"').next().unwrap_or("").trim();
        if token.is_empty() {
            continue;
        }
        if let Some(after_1dot) = token.strip_prefix("1.") {
            let digits: String = after_1dot
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(major) = digits.parse::<u32>() {
                return Some(major);
            }
        }
        let digits: String = token
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(major) = digits.parse::<u32>() {
            return Some(major);
        }
    }
    None
}

pub fn detect_java_major_version(project: Option<&Project>) -> Option<u32> {
    if !has_call_budget(MIN_COMMAND_BUDGET_MS) {
        return None;
    }
    let cmd = Command::new("java").arg("-version");
    let out = host::run_command(&cmd, project, None).ok()?;
    if out.status != Some(0) {
        return None;
    }
    parse_java_major_version(&out.stderr).or_else(|| parse_java_major_version(&out.stdout))
}

pub fn derive_openidea_data_dir(plugin_dir: &str) -> Option<String> {
    let trimmed = plugin_dir.trim();
    if trimmed.is_empty() {
        return None;
    }
    let windows = is_windows_path(trimmed);
    let sep = if windows { "\\" } else { "/" };
    let unified = trimmed.replace('\\', "/");
    let leading_slash = unified.starts_with('/');
    let parts: Vec<&str> = unified.split('/').filter(|s| !s.is_empty()).collect();
    for idx in 1..parts.len() {
        if parts[idx] == ".data" && parts[idx - 1] == "plugins" {
            let prefix_parts = &parts[..idx - 1];
            if prefix_parts.is_empty() {
                return None;
            }
            let joined = prefix_parts.join(sep);
            return Some(if leading_slash {
                format!("/{joined}")
            } else {
                joined
            });
        }
    }
    None
}

pub fn build_java_boot_args(
    launcher_jar: &str,
    server: &TomcatServer,
    cfg: &SmartTomcatConfig,
    catalina_base: &str,
    spec_path: &str,
    add_opens: bool,
) -> Vec<String> {
    let cp_sep = if is_windows_path(launcher_jar) || is_windows_path(&server.tomcat_home) {
        ";"
    } else {
        ":"
    };
    let bootstrap_jar = join_host_path(&join_host_path(&server.tomcat_home, "bin"), "bootstrap.jar");
    let juli_jar = join_host_path(&join_host_path(&server.tomcat_home, "bin"), "tomcat-juli.jar");
    let mut cp_parts = vec![
        launcher_jar.to_owned(),
        bootstrap_jar,
        juli_jar,
    ];
    for extra in &cfg.extra_classpath {
        let trimmed = extra.trim();
        if trimmed.is_empty() {
            continue;
        }
        let resolved = if is_absolute_path(trimmed) || cfg.project_root.trim().is_empty() {
            trimmed.to_owned()
        } else {
            join_host_path(cfg.project_root.trim(), trimmed)
        };
        if !cp_parts.contains(&resolved) {
            cp_parts.push(resolved);
        }
    }
    let classpath = cp_parts.join(cp_sep);

    let temp_dir = join_host_path(catalina_base, "temp");
    let logging_props = join_host_path(&join_host_path(catalina_base, "conf"), "logging.properties");

    let mut args = vec!["-XX:+IgnoreUnrecognizedVMOptions".to_owned()];
    if add_opens {
        args.extend([
            "--add-opens=java.base/java.lang=ALL-UNNAMED".to_owned(),
            "--add-opens=java.base/java.io=ALL-UNNAMED".to_owned(),
            "--add-opens=java.base/java.util=ALL-UNNAMED".to_owned(),
            "--add-opens=java.base/java.util.concurrent=ALL-UNNAMED".to_owned(),
            "--add-opens=java.rmi/sun.rmi.transport=ALL-UNNAMED".to_owned(),
        ]);
    }

    let mut vm_opts = parse_vm_options(&cfg.vm_options);
    if vm_opts.len() > 160 {
        vm_opts.truncate(160);
    }
    for opt in vm_opts {
        if !opt.is_empty() && opt.len() <= 4096 && !opt.contains('\0') {
            args.push(opt);
        }
    }

    args.push(format!("-Dcatalina.home={}", server.tomcat_home));
    args.push(format!("-Dcatalina.base={catalina_base}"));
    args.push(format!("-Djava.io.tmpdir={temp_dir}"));
    args.push(format!("-Djava.util.logging.config.file={logging_props}"));
    args.push("-Djava.util.logging.manager=org.apache.juli.ClassLoaderLogManager".to_owned());
    args.push("-cp".to_owned());
    args.push(classpath);
    args.push("io.openidea.smarttomcat.SmartTomcatLauncher".to_owned());
    args.push("--action".to_owned());
    args.push("boot".to_owned());
    args.push("--spec".to_owned());
    args.push(spec_path.to_owned());
    args
}

pub fn probe_server(tomcat_home: &str, project: Option<&Project>) -> Result<ProbeResult, Error> {
    ensure_call_budget(MIN_COMMAND_BUDGET_MS, "probe Tomcat server")?;
    let (_, jar_path) = ensure_launcher_jar()?;
    let cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("probe")
        .arg("--tomcat-home")
        .arg(tomcat_home);
    let out = host::run_command(&cmd, project, None)?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to probe Tomcat directory");
        return Err(Error::Failed(msg));
    }
    serde_json::from_str::<ProbeResult>(out.stdout.trim())
        .map_err(|e| Error::Failed(format!("Invalid probe JSON: {e}")))
}

pub fn detect_servers(project: Option<&Project>) -> Result<Vec<ProbeResult>, Error> {
    ensure_call_budget(MIN_COMMAND_BUDGET_MS, "detect Tomcat servers")?;
    let (_, jar_path) = ensure_launcher_jar()?;
    let cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("detect");
    let out = host::run_command(&cmd, project, None)?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to detect Tomcat servers");
        return Err(Error::Failed(msg));
    }
    serde_json::from_str::<Vec<ProbeResult>>(out.stdout.trim())
        .map_err(|e| Error::Failed(format!("Invalid detect JSON: {e}")))
}

pub fn detect_ide_jdks(project: &Project) -> Vec<DetectedJdk> {
    let Ok(sdks) = project.sdks(Some("jdk")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for sdk in sdks {
        let home = sdk
            .home
            .filter(|h| !h.trim().is_empty())
            .unwrap_or_else(|| sdk.path.clone());
        if home.trim().is_empty() {
            continue;
        }
        let version = sdk.version.unwrap_or_default();
        let major_version = parse_sdk_major_version(&version).unwrap_or(0);
        out.push(DetectedJdk {
            name: sdk.name,
            home,
            version,
            major_version,
            vendor: sdk.source.clone(),
            source: if sdk.active {
                "project".to_owned()
            } else {
                format!("openidea-{}", sdk.source)
            },
            is_project_default: sdk.active,
        });
    }
    out.sort_by_key(|d| !d.is_project_default);
    out
}

fn parse_sdk_major_version(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let token = trimmed.strip_prefix("1.").unwrap_or(trimmed);
    let digits: String = token.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u32>().ok()
}

pub fn is_path_inside_project(path: &str, project_root: &str) -> bool {
    let p = normalize_lexical_path(path);
    let r = normalize_lexical_path(project_root);
    !p.is_empty() && !r.is_empty() && (p == r || p.starts_with(&format!("{}/", r.trim_end_matches('/'))))
}

pub fn detect_jdks(
    project_root: Option<&str>,
    module_path: Option<&str>,
    project: Option<&Project>,
) -> Result<Vec<DetectedJdk>, Error> {
    detect_jdks_with_options(project_root, module_path, project, true)
}

pub fn detect_jdks_with_options(
    project_root: Option<&str>,
    module_path: Option<&str>,
    project: Option<&Project>,
    force_cli_scan: bool,
) -> Result<Vec<DetectedJdk>, Error> {
    let mut combined = project.map(detect_ide_jdks).unwrap_or_default();
    if !force_cli_scan && !combined.is_empty() {
        return Ok(combined);
    }
    if let Err(err) = ensure_call_budget(MIN_COMMAND_BUDGET_MS, "detect JDKs") {
        return if !combined.is_empty() {
            Ok(combined)
        } else {
            Err(err)
        };
    }
    let (plugin_dir, jar_path) = ensure_launcher_jar()?;
    let mut cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("detect-jdks");
    if let Some(root) = project_root.map(str::trim).filter(|s| !s.is_empty()) {
        cmd = cmd.arg("--project-root").arg(root);
    }
    if let Some(mod_path) = module_path.map(str::trim).filter(|s| !s.is_empty()) {
        cmd = cmd.arg("--module-path").arg(mod_path);
    }
    if let Some(data_dir) = derive_openidea_data_dir(&plugin_dir) {
        cmd = cmd.arg("--openidea-data-dir").arg(&data_dir);
    }
    match host::run_command(&cmd, project, None) {
        Ok(out) if out.status == Some(0) => {
            if let Ok(cli_jdks) = serde_json::from_str::<Vec<DetectedJdk>>(out.stdout.trim()) {
                for jdk in cli_jdks {
                    let norm_h = normalize_lexical_path(&jdk.home);
                    if !combined
                        .iter()
                        .any(|existing| normalize_lexical_path(&existing.home) == norm_h)
                    {
                        combined.push(jdk);
                    }
                }
            } else if combined.is_empty() {
                return Err(Error::Failed("Invalid detect-jdks JSON".into()));
            }
            Ok(combined)
        }
        Ok(out) => {
            if !combined.is_empty() {
                return Ok(combined);
            }
            let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to detect JDKs");
            Err(Error::Failed(msg))
        }
        Err(e) => {
            if !combined.is_empty() {
                Ok(combined)
            } else {
                Err(e)
            }
        }
    }
}

fn format_stop_arg(raw: &str) -> String {
    if !raw.is_empty()
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:=@,+".contains(c))
    {
        return raw.to_owned();
    }
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('"');
    for ch in raw.chars() {
        if ch == '\\' || ch == '"' {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

pub fn build_java_stop_command(
    launcher_jar: &str,
    admin_port: u16,
    wait_port: Option<u16>,
    catalina_base: &str,
) -> String {
    let mut parts = vec![
        "java".to_owned(),
        "-cp".to_owned(),
        format_stop_arg(launcher_jar),
        "io.openidea.smarttomcat.SmartTomcatLauncher".to_owned(),
        "--action".to_owned(),
        "stop".to_owned(),
        "--admin-port".to_owned(),
        admin_port.to_string(),
    ];
    if let Some(wp) = wait_port.filter(|&p| p > 0) {
        parts.push("--wait-port".to_owned());
        parts.push(wp.to_string());
    }
    if !catalina_base.trim().is_empty() {
        parts.push("--catalina-base".to_owned());
        parts.push(format_stop_arg(catalina_base.trim()));
    }
    parts.join(" ")
}

pub fn resolve_classpath(spec: &LaunchSpec, project: Option<&Project>) -> Result<ClasspathResult, Error> {
    ensure_call_budget(MIN_COMMAND_BUDGET_MS, "resolve classpath")?;
    let (plugin_dir, jar_path) = ensure_launcher_jar()?;
    let spec_path = write_launch_spec(&plugin_dir, spec)?;
    let cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("resolve-classpath")
        .arg("--spec")
        .arg(&spec_path);
    let out = host::run_command(&cmd, project, None)?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to resolve classpath");
        return Err(Error::Failed(msg));
    }
    serde_json::from_str::<ClasspathResult>(out.stdout.trim())
        .map_err(|e| Error::Failed(format!("Invalid classpath JSON: {e}")))
}

pub fn preview_config(spec: &LaunchSpec, project: Option<&Project>) -> Result<PreviewResult, Error> {
    ensure_call_budget(MIN_COMMAND_BUDGET_MS, "preview Tomcat configuration")?;
    let (plugin_dir, jar_path) = ensure_launcher_jar()?;
    let spec_path = write_launch_spec(&plugin_dir, spec)?;
    let cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("preview")
        .arg("--spec")
        .arg(&spec_path);
    let out = host::run_command(&cmd, project, None)?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to generate Tomcat preview");
        return Err(Error::Failed(msg));
    }
    serde_json::from_str::<PreviewResult>(out.stdout.trim())
        .map_err(|e| Error::Failed(format!("Invalid preview JSON: {e}")))
}

pub fn materialize_config(spec: &LaunchSpec, project: Option<&Project>) -> Result<MaterializeResult, Error> {
    ensure_call_budget(MIN_COMMAND_BUDGET_MS, "materialize CATALINA_BASE")?;
    let (plugin_dir, jar_path) = ensure_launcher_jar()?;
    let spec_path = write_launch_spec(&plugin_dir, spec)?;
    let cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("materialize")
        .arg("--spec")
        .arg(&spec_path);
    let out = host::run_command(&cmd, project, None)?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to materialize CATALINA_BASE");
        return Err(Error::Failed(msg));
    }
    serde_json::from_str::<MaterializeResult>(out.stdout.trim())
        .map_err(|e| Error::Failed(format!("Invalid materialize JSON: {e}")))
}

pub fn build_module(spec: &LaunchSpec, project: Option<&Project>) -> Result<BuildResult, Error> {
    ensure_call_budget(MIN_BUILD_BUDGET_MS, "build module")?;
    let (plugin_dir, jar_path) = ensure_launcher_jar()?;
    let spec_path = write_launch_spec(&plugin_dir, spec)?;
    let cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("build")
        .arg("--spec")
        .arg(&spec_path);
    let out = host::run_captured(
        &cmd,
        project,
        None,
        Some(ProcessOptions {
            max_output_bytes: Some(32 << 20),
            buffer_bytes: None,
        }),
    )?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Module build failed");
        return Err(Error::Failed(msg));
    }
    serde_json::from_str::<BuildResult>(out.stdout.trim())
        .map_err(|e| Error::Failed(format!("Invalid build JSON: {e}")))
}

pub fn stop_server(
    admin_port: u16,
    wait_port: Option<u16>,
    catalina_base: Option<&str>,
    project: Option<&Project>,
) -> Result<(), Error> {
    ensure_call_budget(MIN_COMMAND_BUDGET_MS, "stop Tomcat server")?;
    let (_, jar_path) = ensure_launcher_jar()?;
    let mut cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("stop")
        .arg("--admin-port")
        .arg(&admin_port.to_string());
    if let Some(wp) = wait_port.filter(|&p| p > 0) {
        cmd = cmd.arg("--wait-port").arg(&wp.to_string());
    }
    if let Some(base) = catalina_base.map(str::trim).filter(|s| !s.is_empty()) {
        cmd = cmd.arg("--catalina-base").arg(base);
    }
    let out = host::run_command(&cmd, project, None)?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to send Tomcat SHUTDOWN");
        return Err(Error::Failed(msg));
    }
    Ok(())
}

pub fn clean_cache(catalina_base: &str, project: Option<&Project>) -> Result<(), Error> {
    ensure_call_budget(MIN_COMMAND_BUDGET_MS, "clean Tomcat cache")?;
    let (_, jar_path) = ensure_launcher_jar()?;
    let cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("clean")
        .arg("--catalina-base")
        .arg(catalina_base);
    let out = host::run_command(&cmd, project, None)?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to clean Tomcat cache");
        return Err(Error::Failed(msg));
    }
    Ok(())
}

pub fn tail_lines_from_bytes(bytes: &[u8], max_lines: usize) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let limit = max_lines.max(1);
    let mut newlines = 0usize;
    let mut start = 0usize;
    for idx in (0..bytes.len()).rev() {
        if bytes[idx] == b'\n' {
            newlines += 1;
            if newlines == limit {
                start = idx + 1;
                break;
            }
        }
    }
    let slice = &bytes[start..];
    let text = String::from_utf8_lossy(slice);
    if text.contains('\r') {
        text.replace("\r\n", "\n")
    } else {
        text.into_owned()
    }
}

pub fn try_read_logs_rust(
    catalina_base: &str,
    file: Option<&str>,
    tail: u32,
) -> Option<LogsResult> {
    let plugin_dir = host::fs::plugin_dir().ok()?;
    if !is_path_inside_project(catalina_base, &plugin_dir) {
        return None;
    }
    let logs_dir = join_host_path(catalina_base, "logs");
    let entries = match host::fs::read_dir(&logs_dir) {
        Ok(list) => list,
        Err(Error::NotFound(_)) => {
            return Some(LogsResult {
                files: Vec::new(),
                selected_file: String::new(),
                content: String::new(),
            });
        }
        Err(_) => return None,
    };

    let mut file_meta: Vec<(String, u64, u64)> = Vec::new();
    for entry in entries {
        if entry.kind != openidea_plugin::FileKind::File {
            continue;
        }
        let path = join_host_path(&logs_dir, &entry.name);
        let Ok(st) = host::fs::stat(&path) else {
            continue;
        };
        file_meta.push((entry.name, st.modified.unwrap_or(0), st.size));
    }
    file_meta.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let files: Vec<String> = file_meta.iter().map(|(name, _, _)| name.clone()).collect();
    let requested = file.map(str::trim).filter(|s| !s.is_empty());
    let selected = requested
        .filter(|req| files.iter().any(|name| name == *req))
        .map(str::to_owned)
        .unwrap_or_else(|| files.first().cloned().unwrap_or_default());

    if selected.is_empty() {
        return Some(LogsResult {
            files,
            selected_file: String::new(),
            content: String::new(),
        });
    }

    let selected_size = file_meta
        .iter()
        .find(|(name, _, _)| name == &selected)
        .map(|(_, _, size)| *size)
        .unwrap_or(0);
    if selected_size > RUST_LOG_READ_MAX_BYTES {
        return None;
    }

    let target_path = join_host_path(&logs_dir, &selected);
    let bytes = host::fs::read_bytes(&target_path).ok()?;
    let content = tail_lines_from_bytes(&bytes, tail.max(1) as usize);
    Some(LogsResult {
        files,
        selected_file: selected,
        content,
    })
}

pub fn read_logs(
    catalina_base: &str,
    file: Option<&str>,
    tail: u32,
    clear: bool,
    project: Option<&Project>,
) -> Result<LogsResult, Error> {
    if !clear
        && let Some(res) = try_read_logs_rust(catalina_base, file, tail)
    {
        return Ok(res);
    }
    ensure_call_budget(MIN_COMMAND_BUDGET_MS, "read Tomcat logs")?;
    let (_, jar_path) = ensure_launcher_jar()?;
    let mut cmd = Command::new("java")
        .arg("-cp")
        .arg(&jar_path)
        .arg("io.openidea.smarttomcat.SmartTomcatLauncher")
        .arg("--action")
        .arg("read-logs")
        .arg("--catalina-base")
        .arg(catalina_base)
        .arg("--tail")
        .arg(&tail.to_string());
    if let Some(f) = file.filter(|s| !s.trim().is_empty()) {
        cmd = cmd.arg("--file").arg(f);
    }
    if clear {
        cmd = cmd.arg("--clear").arg("true");
    }
    let out = host::run_captured(
        &cmd,
        project,
        None,
        Some(ProcessOptions {
            max_output_bytes: Some(16 << 20),
            buffer_bytes: None,
        }),
    )?;
    if out.status != Some(0) {
        let msg = non_empty_error(&out.stderr, &out.stdout, "Failed to read Tomcat logs");
        return Err(Error::Failed(msg));
    }
    serde_json::from_str::<LogsResult>(out.stdout.trim())
        .map_err(|e| Error::Failed(format!("Invalid logs JSON: {e}")))
}

pub fn format_running_status_summary(sessions: &[RunningSession]) -> String {
    match sessions.len() {
        0 => "SmartTomcat".to_owned(),
        1 => {
            let s = &sessions[0];
            let port = if s.ssl_enabled { s.ssl_port } else { s.http_port };
            format!("Tomcat :{}", port)
        }
        n => format!("Tomcat ({n} running)"),
    }
}

fn non_empty_error(stderr: &str, stdout: &str, fallback: &str) -> String {
    let err = stderr.trim();
    if !err.is_empty() {
        return err.to_owned();
    }
    let out = stdout.trim();
    if !out.is_empty() {
        return out.to_owned();
    }
    fallback.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn builds_unix_and_windows_boot_args() {
        let server = TomcatServer {
            id: "t10".into(),
            name: "Tomcat 10.1".into(),
            tomcat_home: "/opt/tomcat10".into(),
            version: "10.1.28".into(),
            major_version: 10,
            is_tomee: false,
            default_http_port: 8080,
            default_admin_port: 8005,
            is_default: true,
        };
        let cfg = SmartTomcatConfig {
            id: "demo".into(),
            name: "Demo".into(),
            project_root: "/proj".into(),
            server_id: "t10".into(),
            catalina_base: String::new(),
            deployment_dir: "src/main/webapp".into(),
            module_path: ".".into(),
            context_path: "/demo".into(),
            http_port: 8080,
            admin_port: 8005,
            ajp_enabled: false,
            ajp_port: 8009,
            ssl_port: 8443,
            ssl_enabled: false,
            ssl_keystore_path: String::new(),
            ssl_keystore_pass: String::new(),
            uri_encoding: "UTF-8".into(),
            vm_options: "-Xmx512m".into(),
            env_vars: BTreeMap::new(),
            pass_parent_envs: true,
            extra_classpath: vec![],
            context_xml_path: String::new(),
            reloadable: true,
            allow_linking: false,
            caching_allowed: true,
            cache_max_size: 102400,
            open_browser: false,
            deploy_tomcat_apps: false,
            clean_work_dir: false,
            include_provided: false,
            preserve_custom_conf: false,
            jre_home: String::new(),
            before_launch_build: Default::default(),
        };
        let args = build_java_boot_args(
            "/data/smart-tomcat-launcher-0.1.0.jar",
            &server,
            &cfg,
            "/data/catalina-base/abc-demo",
            "/data/spec-abc-demo.json",
            true,
        );
        assert!(args.contains(&"-Xmx512m".to_owned()));
        assert!(args.iter().any(|a| a.starts_with("--add-opens=")));
        assert!(args.contains(&"-Dcatalina.home=/opt/tomcat10".to_owned()));
        assert!(args.contains(&"-Dcatalina.base=/data/catalina-base/abc-demo".to_owned()));
        assert!(args.contains(&"io.openidea.smarttomcat.SmartTomcatLauncher".to_owned()));
        assert!(args.iter().any(|a| a.contains(':') && a.contains("bootstrap.jar")));

        let jdk8_args = build_java_boot_args(
            "/data/smart-tomcat-launcher-0.1.0.jar",
            &server,
            &cfg,
            "/data/catalina-base/abc-demo",
            "/data/spec-abc-demo.json",
            false,
        );
        assert!(jdk8_args.contains(&"-Xmx512m".to_owned()));
        assert!(!jdk8_args.iter().any(|a| a.starts_with("--add-opens=")));

        let mut cp_cfg = cfg.clone();
        cp_cfg.project_root = "/tmp/demo-proj".into();
        cp_cfg.extra_classpath = vec!["libs/extra.jar".into(), "/opt/shared/api.jar".into()];
        let cp_args = build_java_boot_args(
            "/data/smart-tomcat-launcher-0.1.0.jar",
            &server,
            &cp_cfg,
            "/data/catalina-base/abc-demo",
            "/data/spec-abc-demo.json",
            true,
        );
        let cp_idx = cp_args.iter().position(|a| a == "-cp").unwrap();
        let cp_val = &cp_args[cp_idx + 1];
        assert!(cp_val.contains("/tmp/demo-proj/libs/extra.jar"));
        assert!(cp_val.contains("/opt/shared/api.jar"));
    }

    #[test]
    fn parses_java_major_versions_from_8_to_27() {
        assert_eq!(
            parse_java_major_version("openjdk version \"1.8.0_402\"\nOpenJDK Runtime Environment"),
            Some(8)
        );
        assert_eq!(
            parse_java_major_version(
                "Picked up JAVA_TOOL_OPTIONS: -Xmx512m\njava version \"1.8.0_392\"\n"
            ),
            Some(8)
        );
        assert_eq!(
            parse_java_major_version("openjdk version \"11.0.22\" 2024-01-16"),
            Some(11)
        );
        assert_eq!(
            parse_java_major_version("openjdk version \"17.0.10\" 2024-01-16"),
            Some(17)
        );
        assert_eq!(
            parse_java_major_version("openjdk version \"21.0.2\" 2024-01-16"),
            Some(21)
        );
        assert_eq!(
            parse_java_major_version("openjdk version \"25.0.4\" 2026-07-21 LTS"),
            Some(25)
        );
        assert_eq!(
            parse_java_major_version("openjdk version \"27-ea\" 2026-06-16"),
            Some(27)
        );
        assert_eq!(parse_java_major_version("unknown output"), None);
    }

    #[test]
    fn rejects_catalina_base_overlapping_tomcat_home() {
        assert!(validate_catalina_base_not_home("/opt/tomcat10", "/opt/tomcat10").is_err());
        assert!(validate_catalina_base_not_home("/opt/tomcat10/", "/opt/tomcat10").is_err());
        assert!(validate_catalina_base_not_home("/opt/tomcat10/./conf/..", "/opt/tomcat10").is_err());
        assert!(validate_catalina_base_not_home("/opt/tomcat10/work", "/opt/tomcat10").is_err());
        assert!(validate_catalina_base_not_home("/opt", "/opt/tomcat10").is_err());
        assert!(validate_catalina_base_not_home("C:\\apache\\Tomcat\\", "c:/apache/tomcat").is_err());
        assert!(validate_catalina_base_not_home("/opt/tomcat10-base", "/opt/tomcat10").is_ok());
        assert!(validate_catalina_base_not_home("", "/opt/tomcat10").is_ok());
    }

    #[test]
    fn derives_openidea_data_dir() {
        assert_eq!(
            derive_openidea_data_dir(
                "/Users/demo/Library/Application Support/ai.l0ng.openidea/plugins/.data/ruyimg.smart-tomcat/files"
            ),
            Some("/Users/demo/Library/Application Support/ai.l0ng.openidea".to_owned())
        );
        assert_eq!(
            derive_openidea_data_dir(
                "C:\\Users\\demo\\AppData\\Roaming\\ai.l0ng.openidea\\plugins\\.data\\ruyimg.smart-tomcat\\files"
            ),
            Some("C:\\Users\\demo\\AppData\\Roaming\\ai.l0ng.openidea".to_owned())
        );
        assert_eq!(derive_openidea_data_dir("/tmp/other"), None);

        let stop_cmd = build_java_stop_command(
            "/Users/demo/Library/Application Support/ai.l0ng.openidea/plugins/.data/ruyimg.smart-tomcat/files/smart-tomcat-launcher-0.2.0.jar",
            8005,
            Some(8080),
            "/Users/demo/Library/Application Support/ai.l0ng.openidea/plugins/.data/ruyimg.smart-tomcat/files/catalina-base/abc-demo",
        );
        assert!(stop_cmd.starts_with("java -cp \"/Users/demo/Library/Application Support/"));
        assert!(stop_cmd.contains("--action stop --admin-port 8005 --wait-port 8080 --catalina-base \""));
        assert!(!stop_cmd.contains(';'));
        assert!(!stop_cmd.contains('|'));
    }

    #[test]
    fn tail_lines_matches_split_semantics() {
        assert_eq!(tail_lines_from_bytes(b"", 10), "");
        assert_eq!(tail_lines_from_bytes(b"a\nb\nc\n", 2), "c\n");
        assert_eq!(tail_lines_from_bytes(b"a\nb\nc", 2), "b\nc");
        assert_eq!(tail_lines_from_bytes(b"a\r\nb\r\nc\r\n", 2), "c\n");
        assert_eq!(tail_lines_from_bytes(b"only-one-line", 5), "only-one-line");
    }

    #[test]
    fn rust_read_logs_and_spec_dedup_avoid_extra_io() {
        use openidea_plugin::mock::MockHost;

        let mock = MockHost::install().with_capabilities(&["process:java"]);
        let java_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let java_calls_clone = std::sync::Arc::clone(&java_calls);
        mock.on_process("java", move |_, _| {
            java_calls_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Err(Error::Failed("java should not run for plugin_dir logs".into()))
        });

        let plugin_dir = host::fs::plugin_dir().unwrap();
        let base = join_host_path(&plugin_dir, "catalina-base/perf-logs");
        let log_path = join_host_path(&join_host_path(&base, "logs"), "catalina.out");
        mock.add_external_file(&log_path, "line1\nline2\nline3\n");

        let res = read_logs(&base, None, 2, false, None).unwrap();
        assert_eq!(res.files, vec!["catalina.out".to_owned()]);
        assert_eq!(res.selected_file, "catalina.out");
        assert_eq!(res.content, "line3\n");
        assert_eq!(java_calls.load(std::sync::atomic::Ordering::SeqCst), 0);

        let spec = LaunchSpec {
            config_id: "cfg-spec-dedup".into(),
            config_name: "Spec Dedup".into(),
            project_root: "/tmp/proj".into(),
            tomcat_home: "/opt/tomcat".into(),
            major_version: 10,
            catalina_base: base,
            deployment_dir: "src/main/webapp".into(),
            module_path: ".".into(),
            context_path: "/".into(),
            http_port: 8080,
            admin_port: 8005,
            ajp_enabled: false,
            ajp_port: 8009,
            ssl_enabled: false,
            ssl_port: 8443,
            ssl_keystore_path: String::new(),
            ssl_keystore_pass: String::new(),
            uri_encoding: "UTF-8".into(),
            vm_options_list: vec![],
            extra_classpath: vec![],
            context_xml_path: String::new(),
            reloadable: true,
            allow_linking: false,
            caching_allowed: true,
            cache_max_size: 102400,
            deploy_tomcat_apps: false,
            clean_work_dir: false,
            include_provided: false,
            preserve_custom_conf: false,
            jre_home: String::new(),
            before_launch_build: "none".into(),
            open_idea_data_dir: String::new(),
            dependencies: vec![],
            sibling_modules: vec![],
            env_vars: BTreeMap::new(),
            pass_parent_envs: true,
            apply_env_in_child: false,
            debug_child: false,
            open_browser: false,
            app_url: String::new(),
            child_env_overrides: BTreeMap::new(),
        };
        let p1 = write_launch_spec(&plugin_dir, &spec).unwrap();
        let p2 = write_launch_spec(&plugin_dir, &spec).unwrap();
        assert_eq!(p1, p2);
        assert!(host::fs::stat(&p1).is_ok());
    }
}
