pub mod console_rules;
pub mod gutter;
pub mod launcher;
pub mod model;
pub mod scanner;
pub mod services;
pub mod xml_gen;

use crate::console_rules::smart_tomcat_console_rules;
use crate::gutter::{ActiveGutterSession, compute_gutter_actions_with_state};
use crate::launcher::{
    MIN_BUILD_BUDGET_MS, MIN_COMMAND_BUDGET_MS, MIN_SCAN_BUDGET_MS, build_java_boot_args,
    build_java_stop_command, build_module, clean_cache, derive_openidea_data_dir, detect_ide_jdks,
    detect_java_major_version, detect_jdks, detect_jdks_with_options, detect_servers,
    effective_catalina_base, ensure_call_budget, ensure_launcher_jar, has_call_budget,
    is_path_inside_project, join_host_path, materialize_config, preview_config, probe_server,
    read_logs, resolve_classpath, stop_server, validate_catalina_base_not_home, write_launch_spec,
};
use crate::model::{
    BeforeLaunchBuild, DependencyCoord, DetectedJdk, LaunchSpec, PreviewResult, ProjectScan,
    RunningSession, SmartTomcatConfig, TomcatServer, build_app_url, filter_safe_launch_env,
    normalize_context_path, sanitize_config_id, stable_hash_hex, validate_port,
};
use crate::scanner::{
    collect_build_dependencies, find_webapp_for_path, import_idea_smart_tomcat_configs,
    relative_path, scan_project_webapps,
};
use crate::services::{build_status_bar, render_service_details, render_services_view};
use crate::xml_gen::{generate_context_xml_preview, summarize_server_xml_ports};

use openidea_plugin::details::{Details, Tab};
use openidea_plugin::language_features::{Document as LangDoc, GutterAction, LanguageFeatures};
use openidea_plugin::views::{View, ViewEvent, Viewport, Views};
use openidea_plugin::{
    ConsoleLinkRule, Context, Debugger, Error, Event, EventKind, FileDialog, FileFilter,
    Invocation, LaunchConfigurations, NotificationAction, NotificationLevel, PickItem, Plugin,
    PluginLaunchConfiguration, PluginRunConfiguration, Project, RunAnything, RunAnythingItem,
    RunConfigDraft, SubscriptionOptions, host, register_plugin,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const STORAGE_SERVERS_KEY: &str = "smartTomcat.servers.v1";
const STORAGE_CONFIGS_KEY: &str = "smartTomcat.configs.v1";
const STORAGE_CONSOLE_HIGHLIGHT_KEY: &str = "smartTomcat.consoleHighlightOverride";
const STATUS_BAR_ID: &str = "smart-tomcat-status";
const RUNNER_CONFIG_ID: &str = "smart-tomcat-runner";
const JAVA_DEBUG_ADAPTER_ID: &str = "java-debug";

struct ActiveTask {
    config_id: Option<String>,
    project_root: String,
    operation_id: Option<String>,
    task: host::Task,
}

#[derive(Default)]
pub struct SmartTomcatPlugin {
    servers: Vec<TomcatServer>,
    configs: Vec<SmartTomcatConfig>,
    sessions: Vec<RunningSession>,
    active_tasks: BTreeMap<String, ActiveTask>,
    scans: BTreeMap<String, ProjectScan>,
    previews: BTreeMap<String, PreviewResult>,
    logs_cache: BTreeMap<String, String>,
    detected_jdks: Vec<DetectedJdk>,
    jdks_loaded_root: Option<String>,
    active_views: BTreeSet<String>,
    console_highlight_override: Option<bool>,
    pending_panel_action: Option<Value>,
    last_project_root: Option<String>,
    java_major: Option<u32>,
    next_seq: u64,
    storage_loaded: bool,
}

fn effective_locale() -> String {
    match host::setting_string("language").as_deref() {
        Some("zh-CN") => "zh-CN".to_owned(),
        Some("en") => "en".to_owned(),
        _ => host::locale(),
    }
}

fn is_zh_locale(locale: &str) -> bool {
    locale.to_ascii_lowercase().starts_with("zh")
}

fn is_zh() -> bool {
    is_zh_locale(&effective_locale())
}

fn settings_event_may_affect_jdks(data: &str) -> bool {
    const NON_JDK_SETTINGS: &[&str] = &[
        "consoleHighlighting",
        "defaultHttpPort",
        "defaultAdminPort",
        "defaultVmOptions",
        "autoOpenBrowser",
        "defaultBeforeLaunchBuild",
        "defaultAllowLinking",
        "defaultCacheMaxSize",
        "disableRunConfigurationProducer",
        "language",
        "autoDetectWebapps",
    ];
    let Ok(val) = serde_json::from_str::<Value>(data) else {
        return true;
    };
    let Some(obj) = val.as_object() else {
        return true;
    };
    let mut keys: Vec<&str> = Vec::new();
    if let Some(arr) = obj.get("keys").and_then(Value::as_array) {
        keys.extend(arr.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()));
    } else if let Some(single) = obj.get("key").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        keys.push(single);
    } else if !obj.is_empty() {
        keys.extend(obj.keys().map(String::as_str));
    }
    if keys.is_empty() {
        return true;
    }
    !keys.into_iter().all(|k| {
        let leaf = k.rsplit('.').next().unwrap_or(k);
        NON_JDK_SETTINGS.contains(&leaf)
    })
}

impl SmartTomcatPlugin {
    fn ensure_storage_loaded(&mut self) {
        if self.storage_loaded {
            return;
        }
        self.storage_loaded = true;
        if let Ok(Some(raw)) = host::storage::get(STORAGE_SERVERS_KEY)
            && let Ok(list) = serde_json::from_str::<Vec<TomcatServer>>(&raw)
        {
            self.servers = list;
        }
        if let Ok(Some(raw)) = host::storage::get(STORAGE_CONFIGS_KEY)
            && let Ok(list) = serde_json::from_str::<Vec<SmartTomcatConfig>>(&raw)
        {
            self.configs = list;
        }
        if let Ok(Some(raw)) = host::storage::get(STORAGE_CONSOLE_HIGHLIGHT_KEY) {
            self.console_highlight_override = match raw.as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
        }
    }

    fn host_java_is_9_or_newer(&mut self, project: Option<&Project>) -> bool {
        if self.java_major.is_none() {
            self.java_major = detect_java_major_version(project);
        }
        self.java_major.is_some_and(|major| major >= 9)
    }

    fn ensure_jdks_detected(
        &mut self,
        project: Option<&Project>,
        root: &str,
        force: bool,
        force_cli_scan: bool,
    ) {
        if !force && self.jdks_loaded_root.as_deref() == Some(root) {
            return;
        }
        self.jdks_loaded_root = Some(root.to_owned());
        let root_arg = (!root.trim().is_empty()).then_some(root);
        let mod_arg = self
            .configs_for_root(root)
            .into_iter()
            .next()
            .map(|c| c.module_path)
            .filter(|m| !m.trim().is_empty());
        if let Ok(jdks) = detect_jdks_with_options(root_arg, mod_arg.as_deref(), project, force_cli_scan) {
            self.detected_jdks = jdks;
        }
    }

    fn notify_run_configs_changed(project: Option<&Project>) {
        let _ = host::refresh_run_configurations(project);
    }

    fn persist_servers(&self) {
        if let Ok(raw) = serde_json::to_string(&self.servers) {
            let _ = host::storage::set(STORAGE_SERVERS_KEY, &raw);
        }
        Self::notify_run_configs_changed(None);
    }

    fn persist_configs(&self) {
        if let Ok(raw) = serde_json::to_string(&self.configs) {
            let _ = host::storage::set(STORAGE_CONFIGS_KEY, &raw);
        }
        Self::notify_run_configs_changed(None);
    }

    fn persist_console_override(&self) {
        match self.console_highlight_override {
            Some(v) => {
                let _ = host::storage::set(
                    STORAGE_CONSOLE_HIGHLIGHT_KEY,
                    if v { "true" } else { "false" },
                );
            }
            None => {
                let _ = host::storage::delete(STORAGE_CONSOLE_HIGHLIGHT_KEY);
            }
        }
    }

    fn is_console_highlighting_enabled(&self) -> bool {
        self.console_highlight_override
            .unwrap_or_else(|| host::setting_bool("consoleHighlighting").unwrap_or(true))
    }

    fn sync_console_rules(&self) {
        if self.is_console_highlighting_enabled() {
            let _ = host::set_console_rules(&smart_tomcat_console_rules());
            let links = vec![
                ConsoleLinkRule::new(
                    r#"https?://(localhost|127\.0\.0\.1|\[::1\]):[0-9]{1,5}[^\s"'<>]*"#,
                    "open-browser",
                )
                .tooltip("Open SmartTomcat URL in browser"),
            ];
            let _ = host::set_console_links(&links);
        } else {
            let _ = host::set_console_rules(&[]);
            let _ = host::set_console_links(&[]);
        }
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.next_seq += 1;
        format!("{prefix}-{}", self.next_seq)
    }

    fn resolve_project(&mut self, ctx: Option<&Invocation<'_>>) -> Option<Project> {
        if let Some(p) = host::invoking_project() {
            if let Ok(root) = p.root() {
                self.last_project_root = Some(root);
            }
            return Some(p);
        }
        if let Some(c) = ctx
            && let Some(p) = c.project()
        {
            if let Ok(root) = p.root() {
                self.last_project_root = Some(root);
            }
            return Some(p);
        }
        if let Some(c) = ctx
            && let Some(ed) = c.editor()
            && let Some(p) = host::project_of(&ed.path())
        {
            if let Ok(root) = p.root() {
                self.last_project_root = Some(root);
            }
            return Some(p);
        }
        if let Ok(list) = host::projects()
            && let Some(first) = list.into_iter().next()
        {
            if let Ok(root) = first.root() {
                self.last_project_root = Some(root);
            }
            return Some(first);
        }
        None
    }

    fn current_project_root(&self) -> String {
        if let Some(root) = &self.last_project_root {
            return root.clone();
        }
        if let Ok(list) = host::projects()
            && let Some(first) = list.into_iter().next()
            && let Ok(root) = first.root()
        {
            return root;
        }
        String::new()
    }

    fn ensure_scanned(&mut self, ctx: Option<&Invocation<'_>>, force: bool) -> Option<String> {
        let project = self.resolve_project(ctx)?;
        let root = project.root().ok()?;
        let auto_detect = host::setting_bool("autoDetectWebapps").unwrap_or(true);
        let has_cached = self.scans.contains_key(&root);
        if (force || !has_cached) && (!has_cached || has_call_budget(MIN_SCAN_BUDGET_MS)) {
            let scan = scan_project_webapps(&project, auto_detect);
            self.scans.insert(root.clone(), scan);
        }
        Some(root)
    }

    fn make_task_id(prefix: &str, key: &str) -> String {
        let safe = sanitize_config_id(key);
        let mut id = format!("{prefix}-{safe}");
        if id.len() > 128 {
            id.truncate(128);
        }
        if id.is_empty() {
            "smart-tomcat-task".to_owned()
        } else {
            id
        }
    }

    fn begin_tracked_task(
        &mut self,
        task_id: &str,
        title: &str,
        config_id: Option<String>,
        project_root: String,
    ) -> Option<host::Task> {
        self.active_tasks.remove(task_id);
        match host::begin_detached_task(task_id, title) {
            Ok(task) => {
                self.active_tasks.insert(
                    task_id.to_owned(),
                    ActiveTask {
                        config_id,
                        project_root,
                        operation_id: None,
                        task,
                    },
                );
                None
            }
            Err(_) => Some(host::begin_task(title, true)),
        }
    }

    fn report_tracked_task(
        &self,
        task_id: &str,
        fallback: Option<&host::Task>,
        done: u32,
        total: Option<u32>,
        message: Option<&str>,
    ) {
        if let Some(active) = self.active_tasks.get(task_id) {
            active.task.report(done, total, message);
        } else if let Some(task) = fallback {
            task.report(done, total, message);
        }
    }

    fn finish_tracked_task(&mut self, task_id: &str) {
        self.active_tasks.remove(task_id);
    }

    fn bind_tracked_task_operation(&mut self, task_id: &str, operation_id: String) {
        if let Some(active) = self.active_tasks.get_mut(task_id) {
            active.operation_id = Some(operation_id);
        }
    }

    fn clear_tracked_tasks_for_config(&mut self, config_id: &str) {
        self.active_tasks
            .retain(|_, active| active.config_id.as_deref() != Some(config_id));
    }

    fn clear_tracked_tasks_for_operation(&mut self, operation_id: &str) {
        self.active_tasks
            .retain(|_, active| active.operation_id.as_deref() != Some(operation_id));
    }

    fn clear_tracked_tasks_for_project(&mut self, project_root: &str) {
        self.active_tasks
            .retain(|_, active| active.project_root != project_root);
    }

    fn handle_task_cancelled(&mut self, raw_data: &str) -> bool {
        let task_id = serde_json::from_str::<String>(raw_data)
            .ok()
            .unwrap_or_else(|| raw_data.trim().trim_matches('"').to_owned());
        if task_id.is_empty() {
            return false;
        }
        let Some(active) = self.active_tasks.remove(&task_id) else {
            return false;
        };
        let mut sessions_changed = false;
        if let Some(op_id) = active.operation_id {
            let _ = host::stop_run(&op_id);
            let before = self.sessions.len();
            self.sessions.retain(|s| s.operation_id != op_id);
            sessions_changed |= self.sessions.len() != before;
        } else if let Some(cfg_id) = active.config_id {
            let matching_ops: Vec<String> = self
                .sessions
                .iter()
                .filter(|s| s.config_id == cfg_id)
                .map(|s| s.operation_id.clone())
                .collect();
            for op_id in matching_ops {
                let _ = host::stop_run(&op_id);
            }
            let before = self.sessions.len();
            self.sessions.retain(|s| s.config_id != cfg_id);
            sessions_changed |= self.sessions.len() != before;
        }
        sessions_changed
    }

    fn configs_for_root(&self, root: &str) -> Vec<SmartTomcatConfig> {
        if root.is_empty() {
            return self.configs.clone();
        }
        self.configs
            .iter()
            .filter(|c| c.project_root.is_empty() || c.project_root == root)
            .cloned()
            .collect()
    }

    fn default_server(&self) -> Option<&TomcatServer> {
        self.servers
            .iter()
            .find(|s| s.is_default)
            .or_else(|| self.servers.first())
    }

    fn sync_ui_surfaces(&mut self, root: Option<&str>) {
        let active_root = root
            .map(str::to_owned)
            .unwrap_or_else(|| self.current_project_root());
        let cfgs = self.configs_for_root(&active_root);
        let (item, menu) = build_status_bar(&cfgs, &self.sessions, is_zh());
        let _ = host::set_status_item_menu(STATUS_BAR_ID, &item, &menu);
        let badge = (!self.sessions.is_empty()).then(|| self.sessions.len().to_string());
        let _ = host::set_view_badge("smart-tomcat", badge.as_deref());
        host::refresh_view("smart-tomcat-services");
        self.push_snapshot_to_webview(&active_root);
    }

    fn push_snapshot_to_webview(&mut self, root: &str) {
        if self.active_views.is_empty() {
            return;
        }
        let locale = effective_locale();
        if self.active_views.contains("smart-tomcat") {
            let snapshot = self.build_snapshot_json(root, true);
            let msg = json!({
                "op": "snapshot",
                "locale": locale,
                "snapshot": snapshot,
            })
            .to_string();
            if host::post_view_message("smart-tomcat", &msg).is_err() {
                self.active_views.remove("smart-tomcat");
            }
        }
        if self.active_views.contains("tomcat-run") {
            let snapshot = self.build_snapshot_json(root, false);
            let msg = json!({
                "op": "snapshot",
                "locale": locale,
                "snapshot": snapshot,
            })
            .to_string();
            if host::post_view_message("tomcat-run", &msg).is_err() {
                self.active_views.remove("tomcat-run");
            }
        }
    }

    fn open_webview_tab(&mut self, tab: &str, extra: Value, ctx: Option<&Invocation<'_>>) {
        let proj = self.resolve_project(ctx);
        let root = self
            .ensure_scanned(ctx, false)
            .unwrap_or_else(|| self.current_project_root());
        self.ensure_jdks_detected(proj.as_ref(), &root, false, false);
        self.active_views.insert("smart-tomcat".to_owned());
        let payload = json!({
            "tab": tab,
            "extra": extra,
        });
        self.pending_panel_action = Some(payload);
        let _ = host::reveal_view("smart-tomcat");
        let snapshot = self.build_snapshot_json(&root, true);
        let _ = host::post_view_message(
            "smart-tomcat",
            &json!({
                "op": "open-tab",
                "tab": tab,
                "extra": extra,
                "locale": effective_locale(),
                "snapshot": snapshot,
            })
            .to_string(),
        );
    }

    fn build_snapshot_json(&self, root: &str, include_previews: bool) -> Value {
        let scan = self.scans.get(root).cloned().unwrap_or_else(|| ProjectScan {
            project_root: root.to_owned(),
            ..Default::default()
        });
        let configs = self.configs_for_root(root);
        let plugin_dir = host::fs::plugin_dir().unwrap_or_default();
        let previews_with_fallback: BTreeMap<String, Value> = if include_previews {
            configs
                .iter()
                .map(|c| {
                    let server = self.servers.iter().find(|s| s.id == c.server_id);
                    let catalina_base = if plugin_dir.is_empty() {
                        c.catalina_base.clone()
                    } else {
                        effective_catalina_base(&plugin_dir, c, &c.project_root)
                    };
                    if let Some(p) = self.previews.get(&c.id) {
                        (
                            c.id.clone(),
                            json!({
                                "serverXml": p.server_xml,
                                "contextXml": p.context_xml,
                                "contextFileName": p.context_file_name,
                                "catalinaBase": p.catalina_base,
                                "classesDirs": p.classes_dirs,
                                "jarFiles": p.jar_files,
                                "missingArtifacts": p.missing_artifacts,
                                "portsSummary": summarize_server_xml_ports(c),
                            }),
                        )
                    } else {
                        let spec = self.build_launch_spec(
                            c,
                            server,
                            &catalina_base,
                            Vec::new(),
                            &scan,
                            false,
                        );
                        (
                            c.id.clone(),
                            json!({
                                "serverXml": "",
                                "contextXml": generate_context_xml_preview(&spec, &[], &[]),
                                "contextFileName": crate::model::context_xml_filename(&c.context_path),
                                "catalinaBase": catalina_base,
                                "classesDirs": [],
                                "jarFiles": [],
                                "missingArtifacts": [],
                                "portsSummary": summarize_server_xml_ports(c),
                            }),
                        )
                    }
                })
                .collect()
        } else {
            BTreeMap::new()
        };

        json!({
            "projectRoot": root,
            "projectName": scan.project_name,
            "buildTool": scan.build_tool,
            "servers": self.servers,
            "configs": configs,
            "sessions": self.sessions,
            "detectedJdks": self.detected_jdks,
            "detectedWebapps": scan.webapps,
            "modulePaths": scan.module_paths,
            "previews": previews_with_fallback,
            "pluginDir": plugin_dir,
            "defaults": {
                "httpPort": host::setting_number("defaultHttpPort").map(|n| n as u16).unwrap_or(8080),
                "adminPort": host::setting_number("defaultAdminPort").map(|n| n as u16).unwrap_or(8005),
                "vmOptions": host::setting_string("defaultVmOptions").unwrap_or_else(|| "-Dfile.encoding=UTF-8".to_owned()),
                "openBrowser": host::setting_bool("autoOpenBrowser").unwrap_or(false),
                "beforeLaunchBuild": host::setting_string("defaultBeforeLaunchBuild").unwrap_or_else(|| "auto".to_owned()),
                "allowLinking": host::setting_bool("defaultAllowLinking").unwrap_or(false),
                "cacheMaxSize": host::setting_number("defaultCacheMaxSize").filter(|n| *n >= 0.0).map(|n| n as u32).unwrap_or(102400),
            }
        })
    }

    fn resolve_module_key(&self, scan: &ProjectScan, module_path: &str) -> Option<String> {
        scan.webapps
            .iter()
            .find(|w| w.module_path == module_path && !w.module_key.is_empty())
            .map(|w| w.module_key.clone())
    }

    fn build_launch_spec(
        &self,
        cfg: &SmartTomcatConfig,
        server: Option<&TomcatServer>,
        catalina_base: &str,
        dependencies: Vec<DependencyCoord>,
        scan: &ProjectScan,
        apply_env_in_child: bool,
    ) -> LaunchSpec {
        let (_, child_env_overrides) = filter_safe_launch_env(&cfg.env_vars);
        let before_launch = match cfg.before_launch_build {
            BeforeLaunchBuild::Auto => match scan.build_tool.as_str() {
                "maven" => "maven-compile",
                "gradle" => "gradle-classes",
                _ => "none",
            },
            ref other => other.as_str(),
        };
        let sibling_modules: Vec<String> = scan
            .module_paths
            .iter()
            .filter(|m| *m != &cfg.module_path)
            .cloned()
            .collect();

        let open_idea_data_dir = host::fs::plugin_dir()
            .ok()
            .and_then(|d| derive_openidea_data_dir(&d))
            .unwrap_or_default();

        LaunchSpec {
            config_id: cfg.id.clone(),
            config_name: cfg.name.clone(),
            project_root: cfg.project_root.clone(),
            tomcat_home: server.map(|s| s.tomcat_home.clone()).unwrap_or_default(),
            major_version: server.map(|s| s.major_version).unwrap_or(9),
            catalina_base: catalina_base.to_owned(),
            deployment_dir: cfg.deployment_dir.clone(),
            module_path: cfg.module_path.clone(),
            context_path: normalize_context_path(&cfg.context_path),
            http_port: cfg.http_port,
            admin_port: cfg.admin_port,
            ajp_enabled: cfg.ajp_enabled,
            ajp_port: cfg.ajp_port,
            ssl_port: cfg.ssl_port,
            ssl_enabled: cfg.ssl_enabled,
            ssl_keystore_path: cfg.ssl_keystore_path.clone(),
            ssl_keystore_pass: cfg.ssl_keystore_pass.clone(),
            uri_encoding: if cfg.uri_encoding.trim().is_empty() {
                "UTF-8".to_owned()
            } else {
                cfg.uri_encoding.trim().to_owned()
            },
            vm_options_list: crate::model::parse_vm_options(&cfg.vm_options),
            extra_classpath: cfg.extra_classpath.clone(),
            context_xml_path: cfg.context_xml_path.clone(),
            reloadable: cfg.reloadable,
            allow_linking: cfg.allow_linking,
            caching_allowed: cfg.caching_allowed,
            cache_max_size: if cfg.cache_max_size > 0 {
                cfg.cache_max_size
            } else {
                102400
            },
            deploy_tomcat_apps: cfg.deploy_tomcat_apps,
            clean_work_dir: cfg.clean_work_dir,
            include_provided: cfg.include_provided,
            preserve_custom_conf: cfg.preserve_custom_conf,
            jre_home: cfg.jre_home.clone(),
            before_launch_build: before_launch.to_owned(),
            open_idea_data_dir,
            dependencies,
            sibling_modules,
            env_vars: cfg.env_vars.clone(),
            pass_parent_envs: cfg.pass_parent_envs,
            apply_env_in_child,
            debug_child: false,
            open_browser: cfg.open_browser,
            app_url: build_app_url(cfg),
            child_env_overrides,
        }
    }

    fn prepare_spec_for_config(
        &self,
        cfg: &SmartTomcatConfig,
        project: Option<&Project>,
        root: &str,
        apply_env_in_child: bool,
    ) -> Result<(TomcatServer, String, LaunchSpec), Error> {
        let server = self
            .servers
            .iter()
            .find(|s| s.id == cfg.server_id)
            .or_else(|| self.default_server())
            .cloned()
            .ok_or_else(|| {
                Error::Failed(if is_zh() {
                    "请先添加或探测一个 Apache Tomcat 服务器目录。".into()
                } else {
                    "Configure or auto-detect an Apache Tomcat server first.".into()
                })
            })?;

        let plugin_dir = host::fs::plugin_dir()?;
        let eff_root = if cfg.project_root.is_empty() {
            root.to_owned()
        } else {
            cfg.project_root.clone()
        };
        let catalina_base = effective_catalina_base(&plugin_dir, cfg, &eff_root);
        validate_catalina_base_not_home(&catalina_base, &server.tomcat_home)
            .map_err(Error::Invalid)?;
        let scan = self.scans.get(&eff_root).cloned().unwrap_or_default();
        let mod_key = self.resolve_module_key(&scan, &cfg.module_path);
        let deps = project
            .map(|p| collect_build_dependencies(p, mod_key.as_deref(), &cfg.module_path))
            .unwrap_or_default();
        let spec = self.build_launch_spec(
            cfg,
            Some(&server),
            &catalina_base,
            deps,
            &scan,
            apply_env_in_child,
        );
        Ok((server, catalina_base, spec))
    }

    fn upsert_server_from_probe(&mut self, probe: crate::model::ProbeResult) -> TomcatServer {
        if let Some(existing) = self
            .servers
            .iter_mut()
            .find(|s| s.tomcat_home == probe.tomcat_home)
        {
            existing.version = probe.version;
            existing.major_version = probe.major_version;
            existing.is_tomee = probe.is_tomee;
            existing.default_http_port = probe.default_http_port;
            existing.default_admin_port = probe.default_admin_port;
            let cloned = existing.clone();
            self.persist_servers();
            return cloned;
        }

        let is_first = self.servers.is_empty();
        let id = format!("srv-{}", &stable_hash_hex(&probe.tomcat_home)[..10]);
        let srv = TomcatServer {
            id,
            name: probe.name,
            tomcat_home: probe.tomcat_home,
            version: probe.version,
            major_version: probe.major_version,
            is_tomee: probe.is_tomee,
            default_http_port: probe.default_http_port,
            default_admin_port: probe.default_admin_port,
            is_default: is_first,
        };
        self.servers.push(srv.clone());
        self.persist_servers();
        srv
    }

    fn create_default_config_for_root(
        &mut self,
        root: &str,
        target_path: Option<&str>,
    ) -> SmartTomcatConfig {
        let scan = self.scans.get(root).cloned().unwrap_or_default();
        let webapp = target_path
            .and_then(|p| find_webapp_for_path(&scan, p))
            .or_else(|| scan.webapps.first().cloned());

        let default_http = host::setting_number("defaultHttpPort")
            .map(|n| n as u16)
            .filter(|&p| p > 0)
            .unwrap_or(8080);
        let default_admin = host::setting_number("defaultAdminPort")
            .map(|n| n as u16)
            .filter(|&p| p > 0)
            .unwrap_or(8005);
        let default_vm = host::setting_string("defaultVmOptions")
            .unwrap_or_else(|| "-Dfile.encoding=UTF-8".to_owned());
        let open_browser = host::setting_bool("autoOpenBrowser").unwrap_or(false);
        let default_allow_linking = host::setting_bool("defaultAllowLinking").unwrap_or(false);
        let default_cache_max_size = host::setting_number("defaultCacheMaxSize")
            .filter(|n| *n >= 0.0)
            .map(|n| n as u32)
            .unwrap_or(102400);
        let before_launch = BeforeLaunchBuild::from_str_lossy(
            &host::setting_string("defaultBeforeLaunchBuild").unwrap_or_else(|| "auto".to_owned()),
        );

        let base_name = webapp
            .as_ref()
            .map(|w| w.module_name.clone())
            .filter(|s| !s.is_empty())
            .or_else(|| (!scan.project_name.is_empty()).then(|| scan.project_name.clone()))
            .unwrap_or_else(|| "Tomcat".to_owned());

        let mut candidate_name = format!("SmartTomcat: {base_name}");
        let mut idx = 2usize;
        while self
            .configs
            .iter()
            .any(|c| c.project_root == root && c.name == candidate_name)
        {
            candidate_name = format!("SmartTomcat: {base_name} ({idx})");
            idx += 1;
        }

        let id = self.next_id("cfg");
        let server_id = self
            .default_server()
            .map(|s| s.id.clone())
            .unwrap_or_default();

        let cfg = SmartTomcatConfig {
            id,
            name: candidate_name,
            project_root: root.to_owned(),
            server_id,
            catalina_base: String::new(),
            deployment_dir: webapp
                .as_ref()
                .map(|w| w.deployment_dir.clone())
                .unwrap_or_else(|| "src/main/webapp".to_owned()),
            module_path: webapp
                .as_ref()
                .map(|w| w.module_path.clone())
                .unwrap_or_else(|| ".".to_owned()),
            context_path: webapp
                .as_ref()
                .map(|w| normalize_context_path(&w.suggested_context_path))
                .unwrap_or_else(|| "/".to_owned()),
            http_port: default_http,
            admin_port: default_admin,
            ajp_enabled: false,
            ajp_port: 8009,
            ssl_port: 8443,
            ssl_enabled: false,
            ssl_keystore_path: String::new(),
            ssl_keystore_pass: String::new(),
            uri_encoding: "UTF-8".to_owned(),
            vm_options: default_vm,
            env_vars: BTreeMap::new(),
            pass_parent_envs: true,
            extra_classpath: Vec::new(),
            context_xml_path: String::new(),
            reloadable: true,
            allow_linking: default_allow_linking,
            caching_allowed: true,
            cache_max_size: default_cache_max_size,
            open_browser,
            deploy_tomcat_apps: false,
            clean_work_dir: false,
            include_provided: false,
            preserve_custom_conf: false,
            jre_home: String::new(),
            before_launch_build: before_launch,
        };
        self.configs.push(cfg.clone());
        self.persist_configs();
        cfg
    }

    fn import_idea_configs_for_project(&mut self, project: &Project, root: &str) -> usize {
        let imported = import_idea_smart_tomcat_configs(project);
        let scan = self.scans.get(root).cloned().unwrap_or_default();
        let mut added = 0usize;

        for item in imported {
            if self
                .configs
                .iter()
                .any(|c| c.project_root == root && c.name == item.name)
            {
                continue;
            }

            // Match server by home path or name, or probe if hint is a valid directory path
            let mut server_id = self
                .servers
                .iter()
                .find(|s| {
                    !item.server_hint.is_empty()
                        && (s.tomcat_home == item.server_hint || s.name == item.server_hint)
                })
                .map(|s| s.id.clone())
                .unwrap_or_default();

            if server_id.is_empty()
                && !item.server_hint.is_empty()
                && (item.server_hint.starts_with('/') || item.server_hint.contains('\\'))
                && let Ok(probe) = probe_server(&item.server_hint, Some(project))
            {
                server_id = self.upsert_server_from_probe(probe).id;
            }
            if server_id.is_empty() {
                server_id = self.default_server().map(|s| s.id.clone()).unwrap_or_default();
            }

            let deploy_dir = if item.deployment_dir.is_empty() {
                scan.webapps
                    .first()
                    .map(|w| w.deployment_dir.clone())
                    .unwrap_or_else(|| "src/main/webapp".to_owned())
            } else {
                item.deployment_dir.clone()
            };
            let matched_webapp = find_webapp_for_path(&scan, &deploy_dir);
            let module_path = if let Some(w) = matched_webapp {
                w.module_path
            } else if !item.module_hint.is_empty() {
                let clean_hint = item.module_hint.trim_end_matches(".main").trim_end_matches(".test");
                scan.module_paths
                    .iter()
                    .find(|m| {
                        let base = m.rsplit(['/', '\\']).next().unwrap_or(m);
                        m.as_str() == clean_hint || base == clean_hint || m.as_str() == item.module_hint
                    })
                    .cloned()
                    .unwrap_or_else(|| ".".to_owned())
            } else {
                ".".to_owned()
            };
            let cfg = SmartTomcatConfig {
                id: self.next_id("cfg"),
                name: item.name,
                project_root: root.to_owned(),
                server_id,
                catalina_base: item.catalina_base,
                deployment_dir: deploy_dir,
                module_path,
                context_path: normalize_context_path(&item.context_path),
                http_port: item.http_port.unwrap_or(8080),
                admin_port: item.admin_port.unwrap_or(8005),
                ajp_enabled: item.ajp_port.is_some(),
                ajp_port: item.ajp_port.unwrap_or(8009),
                ssl_port: item.ssl_port.unwrap_or(8443),
                ssl_enabled: item.ssl_port.is_some(),
                ssl_keystore_path: String::new(),
                ssl_keystore_pass: String::new(),
                uri_encoding: "UTF-8".to_owned(),
                vm_options: if item.vm_options.is_empty() {
                    "-Dfile.encoding=UTF-8".to_owned()
                } else {
                    item.vm_options
                },
                env_vars: item.env_vars,
                pass_parent_envs: item.pass_parent_envs,
                extra_classpath: item.extra_classpath,
                context_xml_path: String::new(),
                reloadable: true,
                allow_linking: false,
                caching_allowed: true,
                cache_max_size: 102400,
                open_browser: host::setting_bool("autoOpenBrowser").unwrap_or(false),
                deploy_tomcat_apps: false,
                clean_work_dir: false,
                include_provided: false,
                preserve_custom_conf: false,
                jre_home: String::new(),
                before_launch_build: BeforeLaunchBuild::Auto,
            };
            self.configs.push(cfg);
            added += 1;
        }
        if added > 0 {
            self.persist_configs();
        }
        added
    }

    fn resolve_target_config_id(
        &mut self,
        arg: Option<&str>,
        ctx: &Invocation<'_>,
        prompt_if_multiple: bool,
    ) -> Result<String, Error> {
        if let Some(raw) = arg.map(str::trim).filter(|s| !s.is_empty()) {
            let candidate = if raw.starts_with('{') {
                serde_json::from_str::<Value>(raw)
                    .ok()
                    .and_then(|v| {
                        v.get("configId")
                            .or_else(|| v.get("id"))
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    })
                    .unwrap_or_else(|| raw.to_owned())
            } else {
                raw.to_owned()
            };
            let cleaned = candidate
                .strip_prefix("config:")
                .or_else(|| candidate.strip_prefix("plugin:ruyimg.smart-tomcat:tomcat-run:"))
                .or_else(|| candidate.strip_prefix("plugin:ruyimg.smart-tomcat:"))
                .unwrap_or(&candidate);
            let stripped_cfg = cleaned.strip_prefix("cfg-").unwrap_or(cleaned);
            if let Some(found) = self.configs.iter().find(|c| {
                c.id == cleaned
                    || c.id == stripped_cfg
                    || format!("cfg-{}", sanitize_config_id(&c.id)) == cleaned
            }) {
                return Ok(found.id.clone());
            }
        }
        let root = self
            .ensure_scanned(Some(ctx), false)
            .unwrap_or_else(|| self.current_project_root());
        let cfgs = self.configs_for_root(&root);
        if cfgs.is_empty() {
            return Err(Error::NotFound(if is_zh() {
                "尚未创建 SmartTomcat 运行配置，请先新建一个配置。".into()
            } else {
                "No SmartTomcat run configurations found. Create one first.".into()
            }));
        }
        if cfgs.len() == 1 || !prompt_if_multiple {
            return Ok(cfgs[0].id.clone());
        }
        let items: Vec<PickItem> = cfgs
            .iter()
            .map(|c| {
                PickItem::new(&c.id, &c.name)
                    .description(&format!(":{}{}", c.http_port, c.context_path))
            })
            .collect();
        let title = if is_zh() {
            "选择 SmartTomcat 配置"
        } else {
            "Select SmartTomcat Configuration"
        };
        let picked = host::pick(title, &items)?.ok_or(Error::Cancelled)?;
        Ok(picked)
    }

    fn stop_config_instance(
        &mut self,
        cfg: &SmartTomcatConfig,
        project: Option<&Project>,
    ) -> Result<(), Error> {
        self.clear_tracked_tasks_for_config(&cfg.id);
        if let Some(pos) = self.sessions.iter().position(|s| s.config_id == cfg.id) {
            let op_id = self.sessions[pos].operation_id.clone();
            match host::stop_run(&op_id) {
                Ok(()) => {
                    self.sessions.retain(|s| s.config_id != cfg.id);
                    return Ok(());
                }
                Err(Error::NotFound(_)) | Err(Error::Invalid(_)) => {}
                Err(err) => return Err(err),
            }
        }
        let plugin_dir = host::fs::plugin_dir()?;
        let eff_root = if cfg.project_root.is_empty() {
            project
                .and_then(|p| p.root().ok())
                .unwrap_or_else(|| self.current_project_root())
        } else {
            cfg.project_root.clone()
        };
        let catalina_base = effective_catalina_base(&plugin_dir, cfg, &eff_root);
        for srv in &self.servers {
            validate_catalina_base_not_home(&catalina_base, &srv.tomcat_home)
                .map_err(Error::Invalid)?;
        }
        let wait_port = if cfg.ssl_enabled {
            cfg.ssl_port
        } else {
            cfg.http_port
        };
        stop_server(cfg.admin_port, Some(wait_port), Some(&catalina_base), project)?;
        self.sessions.retain(|s| s.config_id != cfg.id);
        Ok(())
    }

    fn native_run_config_id(cfg: &SmartTomcatConfig) -> String {
        format!("plugin:ruyimg.smart-tomcat:tomcat-run:cfg-{}", sanitize_config_id(&cfg.id))
    }

    fn upsert_native_run_config(&self, cfg: &SmartTomcatConfig) -> Result<String, Error> {
        let (safe_env, _) = filter_safe_launch_env(&cfg.env_vars);
        let extra_json = serde_json::to_string(&cfg.extra_classpath).unwrap_or_else(|_| "[]".into());
        let env_json = serde_json::to_string(&cfg.env_vars).unwrap_or_else(|_| "{}".into());
        let params = vec![
            ("projectRoot".into(), cfg.project_root.clone()),
            ("serverId".into(), cfg.server_id.clone()),
            ("catalinaBase".into(), cfg.catalina_base.clone()),
            ("deploymentDir".into(), cfg.deployment_dir.clone()),
            ("modulePath".into(), cfg.module_path.clone()),
            ("contextPath".into(), normalize_context_path(&cfg.context_path)),
            ("httpPort".into(), cfg.http_port.to_string()),
            ("adminPort".into(), cfg.admin_port.to_string()),
            ("ajpEnabled".into(), cfg.ajp_enabled.to_string()),
            ("ajpPort".into(), cfg.ajp_port.to_string()),
            ("sslEnabled".into(), cfg.ssl_enabled.to_string()),
            ("sslPort".into(), cfg.ssl_port.to_string()),
            ("sslKeystorePath".into(), cfg.ssl_keystore_path.clone()),
            ("sslKeystorePass".into(), cfg.ssl_keystore_pass.clone()),
            ("uriEncoding".into(), cfg.uri_encoding.clone()),
            ("vmOptions".into(), cfg.vm_options.clone()),
            ("jreHome".into(), cfg.jre_home.clone()),
            ("beforeLaunchBuild".into(), cfg.before_launch_build.as_str().to_owned()),
            ("contextXmlPath".into(), cfg.context_xml_path.clone()),
            ("reloadable".into(), cfg.reloadable.to_string()),
            ("allowLinking".into(), cfg.allow_linking.to_string()),
            ("cachingAllowed".into(), cfg.caching_allowed.to_string()),
            ("cacheMaxSize".into(), cfg.cache_max_size.to_string()),
            ("openBrowser".into(), cfg.open_browser.to_string()),
            ("deployTomcatApps".into(), cfg.deploy_tomcat_apps.to_string()),
            ("cleanWorkDir".into(), cfg.clean_work_dir.to_string()),
            ("includeProvided".into(), cfg.include_provided.to_string()),
            ("preserveCustomConf".into(), cfg.preserve_custom_conf.to_string()),
            ("passParentEnvs".into(), cfg.pass_parent_envs.to_string()),
            ("extraClasspath".into(), extra_json),
            ("envVars".into(), env_json),
        ];
        let draft = RunConfigDraft {
            id: Some(Self::native_run_config_id(cfg)),
            type_id: "tomcat-run".to_owned(),
            name: cfg.name.clone(),
            command: Some("java".to_owned()),
            args: Vec::new(),
            cwd: (!cfg.project_root.trim().is_empty()).then(|| cfg.project_root.clone()),
            env: safe_env,
            params,
            allow_parallel: false,
        };
        host::upsert_run_configuration(&draft)
    }

    fn launch_config(&mut self, config_id: &str, debug: bool, ctx: &Invocation<'_>) -> Result<String, Error> {
        ensure_call_budget(MIN_COMMAND_BUDGET_MS, "start Tomcat")?;
        let project = self.resolve_project(Some(ctx));
        let root = project
            .as_ref()
            .and_then(|p| p.root().ok())
            .unwrap_or_else(|| self.current_project_root());
        if let Some(p) = project.as_ref()
            && !self.scans.contains_key(&root)
        {
            let auto_detect = host::setting_bool("autoDetectWebapps").unwrap_or(true);
            self.scans.insert(root.clone(), scan_project_webapps(p, auto_detect));
        }

        let cfg = self
            .configs
            .iter()
            .find(|c| c.id == config_id)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("SmartTomcat configuration {config_id} not found")))?;

        let validate_preflight = || -> Result<(), Error> {
            validate_port(cfg.http_port, "HTTP port").map_err(Error::Invalid)?;
            validate_port(cfg.admin_port, "Admin port").map_err(Error::Invalid)?;
            if cfg.ajp_enabled {
                validate_port(cfg.ajp_port, "AJP port").map_err(Error::Invalid)?;
            }
            if cfg.ssl_enabled {
                validate_port(cfg.ssl_port, "SSL port").map_err(Error::Invalid)?;
            }
            Ok(())
        };
        if let Err(err) = validate_preflight() {
            let _ = host::message(
                NotificationLevel::Error,
                if is_zh() { "SmartTomcat 配置无效" } else { "Invalid SmartTomcat Configuration" },
                &err.to_string(),
            );
            return Err(err);
        }

        if self.sessions.iter().any(|s| s.config_id == cfg.id) {
            let _ = self.stop_config_instance(&cfg, project.as_ref());
        }

        let task_id = Self::make_task_id("startup", &cfg.id);
        let task_title = if debug {
            format!("Starting Tomcat (Debug): {}", cfg.name)
        } else {
            format!("Starting Tomcat: {}", cfg.name)
        };
        let eff_root_hint = if cfg.project_root.is_empty() {
            root.clone()
        } else {
            cfg.project_root.clone()
        };
        let fallback_task = self.begin_tracked_task(
            &task_id,
            &task_title,
            Some(cfg.id.clone()),
            eff_root_hint,
        );
        self.report_tracked_task(&task_id, fallback_task.as_ref(), 1, Some(3), Some("Preparing CATALINA_BASE"));

        let (plugin_dir, launcher_jar) = match ensure_launcher_jar() {
            Ok(v) => v,
            Err(err) => {
                self.finish_tracked_task(&task_id);
                return Err(err);
            }
        };
        let apply_env_in_child = !debug && (!cfg.env_vars.is_empty() || !cfg.pass_parent_envs);
        let (server, catalina_base, spec) =
            match self.prepare_spec_for_config(&cfg, project.as_ref(), &root, apply_env_in_child) {
                Ok(v) => v,
                Err(err) => {
                    self.finish_tracked_task(&task_id);
                    let _ = host::message(
                        NotificationLevel::Error,
                        if is_zh() { "SmartTomcat 启动检查失败" } else { "SmartTomcat Preflight Failed" },
                        &err.to_string(),
                    );
                    return Err(err);
                }
            };
        self.report_tracked_task(&task_id, fallback_task.as_ref(), 2, Some(3), Some("Writing launch spec"));
        let spec_path = match write_launch_spec(&plugin_dir, &spec) {
            Ok(v) => v,
            Err(err) => {
                self.finish_tracked_task(&task_id);
                return Err(err);
            }
        };
        let add_opens = self.host_java_is_9_or_newer(project.as_ref());
        let boot_args = build_java_boot_args(
            &launcher_jar,
            &server,
            &cfg,
            &catalina_base,
            &spec_path,
            add_opens,
        );

        self.report_tracked_task(&task_id, fallback_task.as_ref(), 3, Some(3), Some("Launching JVM"));
        let start_res = if debug {
            let native_cfg_id = format!("cfg-{}", sanitize_config_id(&cfg.id));
            match host::start_run(&native_cfg_id, &[], true) {
                Ok(id) => Ok(id),
                Err(Error::NotFound(_)) => host::start_run(RUNNER_CONFIG_ID, &boot_args, true),
                Err(err) => Err(err),
            }
        } else {
            match host::start_run(RUNNER_CONFIG_ID, &boot_args, false) {
                Ok(id) => Ok(id),
                Err(Error::NotFound(_)) => {
                    host::open_terminal(&cfg.name, "java", &boot_args)
                        .map(|_| format!("term-{}", cfg.id))
                }
                Err(err) => Err(err),
            }
        };
        let op_id = match start_res {
            Ok(id) => id,
            Err(err) => {
                self.finish_tracked_task(&task_id);
                return Err(err);
            }
        };
        self.bind_tracked_task_operation(&task_id, op_id.clone());

        let url = build_app_url(&cfg);
        let eff_root = spec.project_root.clone();
        self.sessions.retain(|s| s.config_id != cfg.id);
        self.sessions.push(RunningSession {
            operation_id: op_id.clone(),
            config_id: cfg.id.clone(),
            config_name: cfg.name.clone(),
            project_root: eff_root.clone(),
            http_port: cfg.http_port,
            admin_port: cfg.admin_port,
            ssl_enabled: cfg.ssl_enabled,
            ssl_port: cfg.ssl_port,
            context_path: normalize_context_path(&cfg.context_path),
            debug,
            url,
        });

        self.sync_ui_surfaces(Some(&eff_root));
        Ok(op_id)
    }

    fn restart_config(&mut self, config_id: &str, ctx: &Invocation<'_>) -> Result<String, Error> {
        let proj = self.resolve_project(Some(ctx));
        let was_debug = self
            .sessions
            .iter()
            .find(|s| s.config_id == config_id)
            .is_some_and(|s| s.debug);
        if let Some(cfg) = self.configs.iter().find(|c| c.id == config_id).cloned() {
            let _ = self.stop_config_instance(&cfg, proj.as_ref());
        }
        self.launch_config(config_id, was_debug, ctx)
    }

    fn cmd_add_server(&mut self, ctx: &Invocation<'_>) -> Result<Option<String>, Error> {
        let proj = self.resolve_project(Some(ctx));
        let title = if is_zh() {
            "选择 Apache Tomcat 安装目录"
        } else {
            "Select Apache Tomcat Installation Directory"
        };
        let picked = host::pick_directory(title, None)?.ok_or(Error::Cancelled)?;
        let probe = probe_server(&picked, proj.as_ref())?;
        let srv = self.upsert_server_from_probe(probe);
        let root = proj.as_ref().and_then(|p| p.root().ok());
        self.sync_ui_surfaces(root.as_deref());
        host::notify(
            NotificationLevel::Info,
            "SmartTomcat",
            &if is_zh() {
                format!("已添加服务器：{} ({})", srv.name, srv.tomcat_home)
            } else {
                format!("Added server: {} ({})", srv.name, srv.tomcat_home)
            },
        );
        Ok(Some(srv.id))
    }

    fn cmd_detect_servers(&mut self, ctx: &Invocation<'_>) -> Result<Option<String>, Error> {
        let proj = self.resolve_project(Some(ctx));
        let detected = detect_servers(proj.as_ref())?;
        let mut added = 0usize;
        for p in detected {
            let existed = self.servers.iter().any(|s| s.tomcat_home == p.tomcat_home);
            self.upsert_server_from_probe(p);
            if !existed {
                added += 1;
            }
        }
        let root = proj.as_ref().and_then(|p| p.root().ok());
        self.sync_ui_surfaces(root.as_deref());
        host::notify(
            NotificationLevel::Info,
            "SmartTomcat",
            &if is_zh() {
                format!("探测完成：共 {} 个服务器（新增 {} 个）。", self.servers.len(), added)
            } else {
                format!("Detected {} Tomcat server(s) ({} new).", self.servers.len(), added)
            },
        );
        Ok(Some(self.servers.len().to_string()))
    }

    fn config_from_run_config_snapshot(&self, snap: &Value, fallback_root: &str) -> SmartTomcatConfig {
        let raw_id = snap
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        let stripped_id = raw_id
            .strip_prefix("plugin:ruyimg.smart-tomcat:")
            .unwrap_or(&raw_id);
        let existing = self
            .configs
            .iter()
            .find(|c| {
                c.id == raw_id
                    || c.id == stripped_id
                    || format!("cfg-{}", sanitize_config_id(&c.id)) == stripped_id
            })
            .cloned();

        let params = snap.get("params").and_then(Value::as_object);
        let param_str = |key: &str| -> Option<String> {
            params
                .and_then(|m| m.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let param_bool = |key: &str| -> Option<bool> {
            params
                .and_then(|m| m.get(key))
                .and_then(|v| match v {
                    Value::Bool(b) => Some(*b),
                    Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                        "true" | "1" | "yes" => Some(true),
                        "false" | "0" | "no" => Some(false),
                        _ => None,
                    },
                    _ => None,
                })
        };
        let param_u16 = |key: &str| -> Option<u16> {
            params.and_then(|m| m.get(key)).and_then(|v| {
                v.as_u64()
                    .and_then(|n| u16::try_from(n).ok())
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u16>().ok()))
            })
        };
        let param_u32 = |key: &str| -> Option<u32> {
            params.and_then(|m| m.get(key)).and_then(|v| {
                v.as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u32>().ok()))
            })
        };

        let default_http = host::setting_number("defaultHttpPort")
            .map(|n| n as u16)
            .filter(|&p| p > 0)
            .unwrap_or(8080);
        let default_admin = host::setting_number("defaultAdminPort")
            .map(|n| n as u16)
            .filter(|&p| p > 0)
            .unwrap_or(8005);
        let default_vm = host::setting_string("defaultVmOptions")
            .unwrap_or_else(|| "-Dfile.encoding=UTF-8".to_owned());
        let default_open_browser = host::setting_bool("autoOpenBrowser").unwrap_or(false);
        let default_allow_linking = host::setting_bool("defaultAllowLinking").unwrap_or(false);
        let default_cache_max_size = host::setting_number("defaultCacheMaxSize")
            .filter(|n| *n >= 0.0)
            .map(|n| n as u32)
            .unwrap_or(102400);
        let default_before_launch = BeforeLaunchBuild::from_str_lossy(
            &host::setting_string("defaultBeforeLaunchBuild").unwrap_or_else(|| "auto".to_owned()),
        );

        let proj_root = snap
            .get("projectRoot")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                param_str("projectRoot")
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| existing.as_ref().map(|c| c.project_root.clone()).filter(|s| !s.is_empty()))
            .unwrap_or_else(|| fallback_root.to_owned());

        let scan = self.scans.get(&proj_root).cloned().unwrap_or_default();
        let first_webapp = scan.webapps.first();

        let mut cfg = existing.unwrap_or_else(|| SmartTomcatConfig {
            id: if stripped_id.is_empty() {
                "tomcat-run".to_owned()
            } else {
                stripped_id.to_owned()
            },
            name: "SmartTomcat".to_owned(),
            project_root: proj_root.clone(),
            server_id: self
                .default_server()
                .map(|s| s.id.clone())
                .unwrap_or_default(),
            catalina_base: String::new(),
            deployment_dir: first_webapp
                .map(|w| w.deployment_dir.clone())
                .unwrap_or_else(|| "src/main/webapp".to_owned()),
            module_path: first_webapp
                .map(|w| w.module_path.clone())
                .unwrap_or_else(|| ".".to_owned()),
            context_path: first_webapp
                .map(|w| normalize_context_path(&w.suggested_context_path))
                .unwrap_or_else(|| "/".to_owned()),
            http_port: default_http,
            admin_port: default_admin,
            ajp_enabled: false,
            ajp_port: 8009,
            ssl_port: 8443,
            ssl_enabled: false,
            ssl_keystore_path: String::new(),
            ssl_keystore_pass: String::new(),
            uri_encoding: "UTF-8".to_owned(),
            vm_options: default_vm,
            env_vars: BTreeMap::new(),
            pass_parent_envs: true,
            extra_classpath: Vec::new(),
            context_xml_path: String::new(),
            reloadable: true,
            allow_linking: default_allow_linking,
            caching_allowed: true,
            cache_max_size: default_cache_max_size,
            open_browser: default_open_browser,
            deploy_tomcat_apps: false,
            clean_work_dir: false,
            include_provided: false,
            preserve_custom_conf: false,
            jre_home: String::new(),
            before_launch_build: default_before_launch,
        });

        if let Some(name) = snap
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cfg.name = name.to_owned();
        }
        cfg.project_root = proj_root;

        if let Some(v) = param_str("serverId") {
            cfg.server_id = v;
        }
        if cfg.server_id.is_empty()
            && let Some(def) = self.default_server()
        {
            cfg.server_id = def.id.clone();
        }
        if let Some(v) = param_str("catalinaBase") {
            cfg.catalina_base = v;
        }
        if let Some(v) = param_str("deploymentDir") {
            cfg.deployment_dir = v;
        }
        if let Some(v) = param_str("modulePath") {
            cfg.module_path = v;
        }
        if let Some(v) = param_str("contextPath") {
            cfg.context_path = normalize_context_path(&v);
        }
        if let Some(v) = param_u16("httpPort") {
            cfg.http_port = v;
        }
        if let Some(v) = param_u16("adminPort") {
            cfg.admin_port = v;
        }
        if let Some(v) = param_bool("ajpEnabled") {
            cfg.ajp_enabled = v;
        }
        if let Some(v) = param_u16("ajpPort") {
            cfg.ajp_port = v;
        }
        if let Some(v) = param_bool("sslEnabled") {
            cfg.ssl_enabled = v;
        }
        if let Some(v) = param_u16("sslPort") {
            cfg.ssl_port = v;
        }
        if let Some(v) = param_str("sslKeystorePath") {
            cfg.ssl_keystore_path = v;
        }
        if let Some(v) = param_str("sslKeystorePass") {
            cfg.ssl_keystore_pass = v;
        }
        if let Some(v) = param_str("uriEncoding") {
            cfg.uri_encoding = v;
        }
        if let Some(v) = param_str("vmOptions") {
            cfg.vm_options = v;
        }
        if let Some(v) = param_str("jreHome") {
            cfg.jre_home = v;
        }
        if let Some(v) = param_str("beforeLaunchBuild") {
            cfg.before_launch_build = BeforeLaunchBuild::from_str_lossy(&v);
        }
        if let Some(v) = param_str("contextXmlPath") {
            cfg.context_xml_path = v;
        }
        if let Some(v) = param_bool("reloadable") {
            cfg.reloadable = v;
        }
        if let Some(v) = param_bool("allowLinking") {
            cfg.allow_linking = v;
        }
        if let Some(v) = param_bool("cachingAllowed") {
            cfg.caching_allowed = v;
        }
        if let Some(v) = param_u32("cacheMaxSize").filter(|&n| n > 0) {
            cfg.cache_max_size = v;
        }
        if let Some(v) = param_bool("openBrowser") {
            cfg.open_browser = v;
        }
        if let Some(v) = param_bool("deployTomcatApps") {
            cfg.deploy_tomcat_apps = v;
        }
        if let Some(v) = param_bool("cleanWorkDir") {
            cfg.clean_work_dir = v;
        }
        if let Some(v) = param_bool("includeProvided") {
            cfg.include_provided = v;
        }
        if let Some(v) = param_bool("preserveCustomConf") {
            cfg.preserve_custom_conf = v;
        }
        if let Some(v) = param_bool("passParentEnvs") {
            cfg.pass_parent_envs = v;
        }
        if let Some(raw_cp) = param_str("extraClasspath") {
            let trimmed = raw_cp.trim();
            if trimmed.is_empty() {
                cfg.extra_classpath.clear();
            } else if let Ok(list) = serde_json::from_str::<Vec<String>>(trimmed) {
                cfg.extra_classpath = list
                    .into_iter()
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect();
            } else {
                cfg.extra_classpath = trimmed
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
        }
        if let Some(raw_env) = param_str("envVars") {
            let trimmed = raw_env.trim();
            if trimmed.is_empty() {
                cfg.env_vars.clear();
            } else if let Ok(map) = serde_json::from_str::<BTreeMap<String, String>>(trimmed) {
                cfg.env_vars = map;
            }
        }
        if let Some(top_env) = snap.get("env").and_then(Value::as_object) {
            for (k, v) in top_env {
                if let Some(s) = v.as_str() {
                    cfg.env_vars.entry(k.clone()).or_insert_with(|| s.to_owned());
                }
            }
        }
        cfg
    }

    fn cmd_prepare_run_config(
        &mut self,
        ctx: &Invocation<'_>,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        ensure_call_budget(MIN_COMMAND_BUDGET_MS, "prepare Tomcat run configuration")?;
        let proj = self.resolve_project(Some(ctx));
        let fallback_root = self
            .ensure_scanned(Some(ctx), false)
            .unwrap_or_else(|| self.current_project_root());
        let snap: Value = match arg.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => serde_json::from_str(raw)
                .map_err(|e| Error::Invalid(format!("Invalid runConfig snapshot JSON: {e}")))?,
            None => json!({}),
        };

        let cfg = self.config_from_run_config_snapshot(&snap, &fallback_root);
        validate_port(cfg.http_port, "HTTP port").map_err(Error::Invalid)?;
        validate_port(cfg.admin_port, "Admin port").map_err(Error::Invalid)?;
        if cfg.ajp_enabled {
            validate_port(cfg.ajp_port, "AJP port").map_err(Error::Invalid)?;
        }
        if cfg.ssl_enabled {
            validate_port(cfg.ssl_port, "SSL port").map_err(Error::Invalid)?;
        }

        let eff_root = if cfg.project_root.is_empty() {
            fallback_root.clone()
        } else {
            cfg.project_root.clone()
        };
        let task = host::begin_task(&format!("Preparing Tomcat: {}", cfg.name), true);
        task.report(1, Some(3), Some("Scanning project"));

        if let Some(p) = proj.as_ref()
            && !self.scans.contains_key(&eff_root)
        {
            let auto_detect = host::setting_bool("autoDetectWebapps").unwrap_or(true);
            self.scans
                .insert(eff_root.clone(), scan_project_webapps(p, auto_detect));
        }

        let mode = snap
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("run");
        let is_debug_mode = mode == "debug";
        let (plugin_dir, launcher_jar) = ensure_launcher_jar()?;
        let (safe_pairs, child_env_overrides) = filter_safe_launch_env(&cfg.env_vars);
        let apply_env_in_child = !cfg.pass_parent_envs || !child_env_overrides.is_empty();
        task.report(2, Some(3), Some("Preparing CATALINA_BASE"));
        let (server, catalina_base, mut spec) =
            self.prepare_spec_for_config(&cfg, proj.as_ref(), &eff_root, apply_env_in_child)?;
        let has_ide_project_jdk = proj
            .as_ref()
            .is_some_and(|p| detect_ide_jdks(p).iter().any(|d| d.is_project_default));
        let needs_child_debug = is_debug_mode
            && (!cfg.jre_home.trim().is_empty()
                || apply_env_in_child
                || !spec.child_env_overrides.is_empty()
                || has_ide_project_jdk);
        if needs_child_debug {
            spec.debug_child = true;
        }
        let spec_path = write_launch_spec(&plugin_dir, &spec)?;
        task.report(3, Some(3), Some("Starting Tomcat"));
        let add_opens = self.host_java_is_9_or_newer(proj.as_ref());
        let boot_args = build_java_boot_args(
            &launcher_jar,
            &server,
            &cfg,
            &catalina_base,
            &spec_path,
            add_opens,
        );
        let wait_port = if cfg.ssl_enabled {
            cfg.ssl_port
        } else {
            cfg.http_port
        };
        let stop_command =
            build_java_stop_command(&launcher_jar, cfg.admin_port, Some(wait_port), &catalina_base);
        let safe_env: BTreeMap<String, String> = safe_pairs.into_iter().collect();

        let mut reply = json!({
            "command": "java",
            "args": boot_args,
            "env": safe_env,
            "debugAdapter": JAVA_DEBUG_ADAPTER_ID,
            "stopCommand": stop_command,
        });
        if needs_child_debug {
            reply["javaDebug"] = json!({
                "host": "127.0.0.1",
                "timeoutMs": 30000,
            });
        }
        if is_path_inside_project(&catalina_base, &eff_root) {
            let logs_dir = join_host_path(&catalina_base, "logs");
            let mut log_files = vec![json!({
                "id": "catalina-out",
                "title": "Catalina Out",
                "path": join_host_path(&logs_dir, "catalina.out"),
            })];
            let mut seen_paths = std::collections::BTreeSet::new();
            seen_paths.insert(join_host_path(&logs_dir, "catalina.out"));

            let discovered_logs: Vec<String> = proj
                .as_ref()
                .and_then(|p| p.find_files("**/logs/*.{log,txt}", 24).ok())
                .unwrap_or_default()
                .into_iter()
                .map(|rel| join_host_path(&eff_root, &rel))
                .filter(|abs| is_path_inside_project(abs, &logs_dir))
                .collect();

            let upstream_categories = [
                ("tomcat-localhost-log", "Tomcat Localhost Log", "localhost."),
                ("tomcat-access-log", "Tomcat Access Log", "localhost_access_log."),
                ("tomcat-catalina-log", "Tomcat Catalina Log", "catalina."),
                ("tomcat-manager-log", "Tomcat Manager Log", "manager."),
                ("tomcat-host-manager-log", "Tomcat Host Manager Log", "host-manager."),
            ];
            for (cat_id, title, prefix) in upstream_categories {
                let matched_path = discovered_logs
                    .iter()
                    .find(|abs| {
                        abs.rsplit(['/', '\\'])
                            .next()
                            .is_some_and(|name| name.starts_with(prefix))
                    })
                    .cloned()
                    .unwrap_or_else(|| join_host_path(&logs_dir, &format!("{prefix}log")));
                if seen_paths.insert(matched_path.clone()) {
                    log_files.push(json!({
                        "id": cat_id,
                        "title": title,
                        "path": matched_path,
                    }));
                }
            }

            for abs in discovered_logs {
                if seen_paths.insert(abs.clone())
                    && let Some(name) = abs.rsplit(['/', '\\']).next()
                {
                    log_files.push(json!({
                        "id": name,
                        "title": name,
                        "path": abs,
                    }));
                }
            }
            reply["logFiles"] = Value::Array(log_files);
        }

        Ok(Some(reply.to_string()))
    }

    fn parse_gutter_arg(arg: Option<&str>) -> (Option<String>, Option<u32>) {
        let Some(raw) = arg.map(str::trim).filter(|s| !s.is_empty()) else {
            return (None, None);
        };
        if raw.starts_with('{')
            && let Ok(v) = serde_json::from_str::<Value>(raw)
        {
            let path = v
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let line = v.get("line").and_then(Value::as_u64).map(|l| l as u32);
            return (path, line);
        }
        (Some(raw.to_owned()), None)
    }

    fn active_gutter_session_for_path(&self, doc_path: &str) -> Option<ActiveGutterSession> {
        if self.sessions.is_empty() {
            return None;
        }
        let norm_doc = doc_path.replace('\\', "/");
        for sess in &self.sessions {
            let root = sess.project_root.replace('\\', "/");
            let root_trimmed = root.trim_end_matches('/');
            if !root_trimmed.is_empty()
                && norm_doc != root_trimmed
                && !norm_doc.starts_with(&format!("{root_trimmed}/"))
            {
                continue;
            }
            if let Some(scan) = self.scans.get(&sess.project_root) {
                if let Some(w) = find_webapp_for_path(scan, doc_path) {
                    if self
                        .configs
                        .iter()
                        .any(|c| c.id == sess.config_id && c.deployment_dir == w.deployment_dir)
                    {
                        return Some(ActiveGutterSession {
                            config_id: sess.config_id.clone(),
                            config_name: sess.config_name.clone(),
                        });
                    }
                } else if scan.webapps.len() <= 1 {
                    return Some(ActiveGutterSession {
                        config_id: sess.config_id.clone(),
                        config_name: sess.config_name.clone(),
                    });
                }
            } else {
                return Some(ActiveGutterSession {
                    config_id: sess.config_id.clone(),
                    config_name: sess.config_name.clone(),
                });
            }
        }
        None
    }

    fn cmd_quick_here(
        &mut self,
        ctx: &Invocation<'_>,
        arg: Option<&str>,
        launch_mode: Option<bool>,
    ) -> Result<Option<String>, Error> {
        let root = self
            .ensure_scanned(Some(ctx), true)
            .unwrap_or_else(|| self.current_project_root());
        let (parsed_path, parsed_line) = Self::parse_gutter_arg(arg);
        let hint_path = parsed_path
            .or_else(|| ctx.selected_paths().into_iter().next())
            .or_else(|| ctx.editor().map(|e| e.path()));

        let scan = self.scans.get(&root).cloned().unwrap_or_default();
        let target_webapp = hint_path
            .as_deref()
            .and_then(|p| find_webapp_for_path(&scan, p));

        let matching: Vec<SmartTomcatConfig> = if let Some(w) = &target_webapp {
            self.configs
                .iter()
                .filter(|c| c.project_root == root && c.deployment_dir == w.deployment_dir)
                .cloned()
                .collect()
        } else {
            self.configs
                .iter()
                .filter(|c| c.project_root == root)
                .cloned()
                .collect()
        };

        let cfg_id = if matching.len() > 1 && launch_mode.is_some() {
            let zh = is_zh();
            let debug = launch_mode == Some(true);
            let title = if debug {
                if zh { "选择要调试的 SmartTomcat 配置" } else { "Debug SmartTomcat Configuration" }
            } else if zh {
                "选择要运行的 SmartTomcat 配置"
            } else {
                "Run SmartTomcat Configuration"
            };
            let items: Vec<PickItem> = matching
                .iter()
                .map(|c| {
                    let port = if c.ssl_enabled { c.ssl_port } else { c.http_port };
                    let running = self.sessions.iter().any(|s| s.config_id == c.id);
                    let desc = if running {
                        format!(":{port}{} [running]", c.context_path)
                    } else {
                        format!(":{port}{}", c.context_path)
                    };
                    PickItem::new(&c.id, &c.name).description(&desc)
                })
                .collect();
            let pick_path = hint_path.clone().or_else(|| ctx.editor().map(|e| e.path()));
            let pick_line = parsed_line.unwrap_or_else(|| {
                ctx.editor()
                    .and_then(|e| e.selections().ok())
                    .and_then(|s| s.into_iter().next())
                    .map(|r| r.start.line)
                    .unwrap_or(0)
            });
            let chosen = if let Some(ref p) = pick_path {
                match host::pick_at(title, p, pick_line, &items) {
                    Ok(v) => v,
                    Err(Error::Cancelled) => return Ok(None),
                    Err(Error::Invalid(_)) => host::pick(title, &items)?,
                    Err(err) => return Err(err),
                }
            } else {
                host::pick(title, &items)?
            };
            let Some(id) = chosen else {
                return Ok(None);
            };
            id
        } else if let Some(first) = matching.first() {
            first.id.clone()
        } else {
            self.create_default_config_for_root(&root, hint_path.as_deref()).id
        };

        match launch_mode {
            Some(debug) => {
                let op = self.launch_config(&cfg_id, debug, ctx)?;
                Ok(Some(op))
            }
            None => {
                self.open_webview_tab("config", json!({ "configId": cfg_id }), Some(ctx));
                Ok(Some(cfg_id))
            }
        }
    }

    fn handle_webview_rpc(
        &mut self,
        view_id: &str,
        id: Value,
        method: &str,
        params: &Value,
        ctx: &Invocation<'_>,
    ) {
        let include_previews = view_id == "smart-tomcat";
        let res: Result<Value, String> = match method {
            "getSnapshot" => {
                let proj = self.resolve_project(Some(ctx));
                let root = self
                    .ensure_scanned(Some(ctx), false)
                    .unwrap_or_else(|| self.current_project_root());
                self.ensure_jdks_detected(proj.as_ref(), &root, false, false);
                Ok(self.build_snapshot_json(&root, include_previews))
            }
            "refreshAll" => {
                let proj = self.resolve_project(Some(ctx));
                let root = self
                    .ensure_scanned(Some(ctx), true)
                    .unwrap_or_else(|| self.current_project_root());
                self.ensure_jdks_detected(proj.as_ref(), &root, true, true);
                self.sync_ui_surfaces(Some(&root));
                Ok(self.build_snapshot_json(&root, include_previews))
            }
            "detectJdks" => {
                let proj = self.resolve_project(Some(ctx));
                let root = self
                    .ensure_scanned(Some(ctx), false)
                    .unwrap_or_else(|| self.current_project_root());
                let root_arg = (!root.trim().is_empty()).then_some(root.as_str());
                let mod_arg = params
                    .get("modulePath")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                match detect_jdks(root_arg, mod_arg, proj.as_ref()) {
                    Ok(jdks) => {
                        self.detected_jdks = jdks.clone();
                        self.jdks_loaded_root = Some(root.clone());
                        Ok(json!({
                            "jdks": jdks,
                            "snapshot": self.build_snapshot_json(&root, include_previews)
                        }))
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            "detectServers" => {
                let proj = self.resolve_project(Some(ctx));
                match detect_servers(proj.as_ref()) {
                    Ok(list) => {
                        for p in list {
                            self.upsert_server_from_probe(p);
                        }
                        let root = proj
                            .as_ref()
                            .and_then(|p| p.root().ok())
                            .unwrap_or_else(|| self.current_project_root());
                        self.sync_ui_surfaces(Some(&root));
                        Ok(self.build_snapshot_json(&root, include_previews))
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            "addServer" => {
                let path = params.get("path").and_then(Value::as_str).unwrap_or("").trim();
                let proj = self.resolve_project(Some(ctx));
                let chosen = if path.is_empty() {
                    host::pick_directory(
                        if is_zh() {
                            "选择 Apache Tomcat 安装目录"
                        } else {
                            "Select Apache Tomcat Installation Directory"
                        },
                        None,
                    )
                    .map_err(|e| e.to_string())
                    .and_then(|opt| opt.ok_or_else(|| "Cancelled".to_owned()))
                } else {
                    Ok(path.to_owned())
                };
                match chosen.and_then(|dir| probe_server(&dir, proj.as_ref()).map_err(|e| e.to_string())) {
                    Ok(probe) => {
                        let srv = self.upsert_server_from_probe(probe);
                        let root = proj
                            .as_ref()
                            .and_then(|p| p.root().ok())
                            .unwrap_or_else(|| self.current_project_root());
                        self.sync_ui_surfaces(Some(&root));
                        Ok(json!({ "server": srv, "snapshot": self.build_snapshot_json(&root, include_previews) }))
                    }
                    Err(e) => Err(e),
                }
            }
            "setDefaultServer" => {
                let server_id = params.get("serverId").and_then(Value::as_str).unwrap_or("");
                if self.servers.iter().any(|s| s.id == server_id) {
                    for s in &mut self.servers {
                        s.is_default = s.id == server_id;
                    }
                    self.persist_servers();
                    let root = self.current_project_root();
                    self.sync_ui_surfaces(Some(&root));
                    Ok(self.build_snapshot_json(&root, include_previews))
                } else {
                    Err("Server not found".into())
                }
            }
            "deleteServer" => {
                let server_id = params.get("serverId").and_then(Value::as_str).unwrap_or("");
                self.servers.retain(|s| s.id != server_id);
                if !self.servers.is_empty() && !self.servers.iter().any(|s| s.is_default) {
                    self.servers[0].is_default = true;
                }
                self.persist_servers();
                let root = self.current_project_root();
                self.sync_ui_surfaces(Some(&root));
                Ok(self.build_snapshot_json(&root, include_previews))
            }
            "createConfig" => {
                let root = self
                    .ensure_scanned(Some(ctx), false)
                    .unwrap_or_else(|| self.current_project_root());
                let hint = params.get("deploymentDir").and_then(Value::as_str);
                let cfg = self.create_default_config_for_root(&root, hint);
                self.sync_ui_surfaces(Some(&root));
                Ok(json!({ "config": cfg, "snapshot": self.build_snapshot_json(&root, include_previews) }))
            }
            "importIdeaConfigs" => {
                let proj = self.resolve_project(Some(ctx));
                let root = self
                    .ensure_scanned(Some(ctx), true)
                    .unwrap_or_else(|| self.current_project_root());
                let imported = proj
                    .as_ref()
                    .map(|p| self.import_idea_configs_for_project(p, &root))
                    .unwrap_or(0);
                self.sync_ui_surfaces(Some(&root));
                Ok(json!({ "imported": imported, "snapshot": self.build_snapshot_json(&root, include_previews) }))
            }
            "saveConfig" => {
                match serde_json::from_value::<SmartTomcatConfig>(
                    params.get("config").cloned().unwrap_or(Value::Null),
                ) {
                    Ok(mut incoming) => {
                        if let Err(msg) = validate_port(incoming.http_port, "HTTP port")
                            .and_then(|_| validate_port(incoming.admin_port, "Admin port"))
                            .and_then(|_| {
                                if incoming.ajp_enabled {
                                    validate_port(incoming.ajp_port, "AJP port")
                                } else {
                                    Ok(incoming.ajp_port)
                                }
                            })
                            .and_then(|_| {
                                if incoming.ssl_enabled {
                                    validate_port(incoming.ssl_port, "SSL port")
                                } else {
                                    Ok(incoming.ssl_port)
                                }
                            })
                        {
                            Err(msg)
                        } else {
                            if incoming.name.trim().is_empty() {
                                incoming.name = "SmartTomcat".to_owned();
                            }
                            if incoming.cache_max_size == 0 {
                                incoming.cache_max_size = 102400;
                            }
                            incoming.context_path = normalize_context_path(&incoming.context_path);
                            if incoming.project_root.is_empty() {
                                incoming.project_root = self.current_project_root();
                            }
                            let eff_base = effective_catalina_base(
                                &host::fs::plugin_dir().unwrap_or_default(),
                                &incoming,
                                &incoming.project_root,
                            );
                            let mut base_err: Option<String> = None;
                            if !incoming.catalina_base.trim().is_empty() {
                                for srv in &self.servers {
                                    if let Err(err) = validate_catalina_base_not_home(&eff_base, &srv.tomcat_home) {
                                        base_err = Some(err);
                                        break;
                                    }
                                }
                            }
                            if let Some(err) = base_err {
                                Err(err)
                            } else {
                                if let Some(pos) = self.configs.iter().position(|c| c.id == incoming.id) {
                                    self.configs[pos] = incoming.clone();
                                } else {
                                    if incoming.id.trim().is_empty() {
                                        incoming.id = self.next_id("cfg");
                                    }
                                    self.configs.push(incoming.clone());
                                }
                                self.persist_configs();
                                let root = incoming.project_root.clone();
                                self.sync_ui_surfaces(Some(&root));
                                Ok(json!({ "config": incoming, "snapshot": self.build_snapshot_json(&root, include_previews) }))
                            }
                        }
                    }
                    Err(e) => Err(format!("Invalid config payload: {e}")),
                }
            }
            "deleteConfig" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                self.configs.retain(|c| c.id != cfg_id);
                self.previews.remove(cfg_id);
                self.persist_configs();
                let root = self.current_project_root();
                self.sync_ui_surfaces(Some(&root));
                Ok(self.build_snapshot_json(&root, include_previews))
            }
            "duplicateConfig" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                if let Some(orig) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    let mut copy = orig.clone();
                    copy.id = self.next_id("cfg");
                    let base_name = format!("{} (Copy)", orig.name.trim());
                    let mut candidate = base_name.clone();
                    let mut idx = 2usize;
                    while self
                        .configs
                        .iter()
                        .any(|c| c.project_root == orig.project_root && c.name == candidate)
                    {
                        candidate = format!("{base_name} {idx}");
                        idx += 1;
                    }
                    copy.name = candidate;
                    while self
                        .configs
                        .iter()
                        .any(|c| c.project_root == orig.project_root && c.http_port == copy.http_port)
                        && copy.http_port < 65535
                    {
                        copy.http_port += 1;
                    }
                    while self
                        .configs
                        .iter()
                        .any(|c| c.project_root == orig.project_root && c.admin_port == copy.admin_port)
                        && copy.admin_port < 65535
                    {
                        copy.admin_port += 1;
                    }
                    self.configs.push(copy.clone());
                    self.persist_configs();
                    let root = copy.project_root.clone();
                    self.sync_ui_surfaces(Some(&root));
                    Ok(json!({ "config": copy, "snapshot": self.build_snapshot_json(&root, include_previews) }))
                } else {
                    Err("Configuration not found".into())
                }
            }
            "toggleConsoleHighlight" => {
                let next = !self.is_console_highlighting_enabled();
                self.console_highlight_override = Some(next);
                self.persist_console_override();
                self.sync_console_rules();
                Ok(json!({ "enabled": next }))
            }
            "browseDirectory" => {
                let initial = params
                    .get("initial")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty());
                let title = params
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Select Directory");
                match host::pick_directory(title, initial) {
                    Ok(Some(path)) => {
                        let root = self.current_project_root();
                        let rel = if params.get("relative").and_then(Value::as_bool) == Some(true)
                            && !root.is_empty()
                        {
                            relative_path(&root, &path)
                        } else {
                            path
                        };
                        Ok(json!({ "path": rel }))
                    }
                    Ok(None) => Ok(json!({ "path": Value::Null })),
                    Err(e) => Err(e.to_string()),
                }
            }
            "runConfig" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let debug = params.get("debug").and_then(Value::as_bool).unwrap_or(false);
                self.launch_config(cfg_id, debug, ctx)
                    .map(|op| {
                        json!({
                            "operationId": op,
                            "snapshot": self.build_snapshot_json(&self.current_project_root(), include_previews)
                        })
                    })
                    .map_err(|e| e.to_string())
            }
            "stopConfig" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let proj = self.resolve_project(Some(ctx));
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    match self.stop_config_instance(&cfg, proj.as_ref()) {
                        Ok(()) => {
                            let root = self.current_project_root();
                            self.sync_ui_surfaces(Some(&root));
                            Ok(self.build_snapshot_json(&root, include_previews))
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Err("Configuration not found".into())
                }
            }
            "restartConfig" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                self.restart_config(cfg_id, ctx)
                    .map(|op| {
                        json!({
                            "operationId": op,
                            "snapshot": self.build_snapshot_json(&self.current_project_root(), include_previews)
                        })
                    })
                    .map_err(|e| e.to_string())
            }
            "buildModule" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let proj = self.resolve_project(Some(ctx));
                let root = proj
                    .as_ref()
                    .and_then(|p| p.root().ok())
                    .unwrap_or_else(|| self.current_project_root());
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    let build_res = ensure_call_budget(MIN_BUILD_BUDGET_MS, "build module")
                        .and_then(|_| {
                            let task =
                                host::begin_task(&format!("Building module: {}", cfg.name), true);
                            task.report(0, None, Some("Running pre-launch build"));
                            self.prepare_spec_for_config(&cfg, proj.as_ref(), &root, false)
                                .and_then(|(_, _, spec)| build_module(&spec, proj.as_ref()))
                        });
                    match build_res {
                        Ok(res) => Ok(json!({ "build": res })),
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Err("Configuration not found".into())
                }
            }
            "openBrowser" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id) {
                    let url = build_app_url(cfg);
                    host::open_url(&url)
                        .map(|_| json!({ "url": url }))
                        .map_err(|e| e.to_string())
                } else {
                    Err("Configuration not found".into())
                }
            }
            "previewConfig" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let proj = self.resolve_project(Some(ctx));
                let root = proj
                    .as_ref()
                    .and_then(|p| p.root().ok())
                    .unwrap_or_else(|| self.current_project_root());
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    match self
                        .prepare_spec_for_config(&cfg, proj.as_ref(), &root, false)
                        .and_then(|(_, _, spec)| preview_config(&spec, proj.as_ref()))
                    {
                        Ok(prev) => {
                            self.previews.insert(cfg_id.to_owned(), prev.clone());
                            host::refresh_view("smart-tomcat-services");
                            Ok(json!({
                                "preview": prev,
                                "portsSummary": summarize_server_xml_ports(&cfg),
                            }))
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Err("Configuration not found".into())
                }
            }
            "openConfigFile" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let target = params
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or("server.xml");
                let proj = self.resolve_project(Some(ctx));
                let root = proj
                    .as_ref()
                    .and_then(|p| p.root().ok())
                    .unwrap_or_else(|| self.current_project_root());
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    match self
                        .prepare_spec_for_config(&cfg, proj.as_ref(), &root, false)
                        .and_then(|(_, _, spec)| materialize_config(&spec, proj.as_ref()))
                    {
                        Ok(mat) => {
                            let file_path = if target == "context.xml" {
                                mat.context_xml_path
                            } else {
                                mat.server_xml_path
                            };
                            host::open_location(&file_path, 0, 0)
                                .map(|_| json!({ "path": file_path }))
                                .map_err(|e| e.to_string())
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Err("Configuration not found".into())
                }
            }
            "resolveClasspath" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let proj = self.resolve_project(Some(ctx));
                let root = proj
                    .as_ref()
                    .and_then(|p| p.root().ok())
                    .unwrap_or_else(|| self.current_project_root());
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    let srv = self
                        .servers
                        .iter()
                        .find(|s| s.id == cfg.server_id)
                        .or_else(|| self.default_server())
                        .cloned();
                    let plugin_dir = host::fs::plugin_dir().unwrap_or_default();
                    let eff_root = if cfg.project_root.is_empty() {
                        root
                    } else {
                        cfg.project_root.clone()
                    };
                    let catalina_base = effective_catalina_base(&plugin_dir, &cfg, &eff_root);
                    let scan = self.scans.get(&eff_root).cloned().unwrap_or_default();
                    let mod_key = self.resolve_module_key(&scan, &cfg.module_path);
                    let deps = proj
                        .as_ref()
                        .map(|p| collect_build_dependencies(p, mod_key.as_deref(), &cfg.module_path))
                        .unwrap_or_default();
                    let spec =
                        self.build_launch_spec(&cfg, srv.as_ref(), &catalina_base, deps, &scan, false);
                    resolve_classpath(&spec, proj.as_ref())
                        .map(|cp| json!({ "classpath": cp }))
                        .map_err(|e| e.to_string())
                } else {
                    Err("Configuration not found".into())
                }
            }
            "cleanCache" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let proj = self.resolve_project(Some(ctx));
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    let plugin_dir = host::fs::plugin_dir().map_err(|e| e.to_string());
                    match plugin_dir.and_then(|dir| {
                        let base = effective_catalina_base(&dir, &cfg, &cfg.project_root);
                        for srv in &self.servers {
                            validate_catalina_base_not_home(&base, &srv.tomcat_home)?;
                        }
                        clean_cache(&base, proj.as_ref()).map_err(|e| e.to_string())
                    }) {
                        Ok(()) => {
                            self.logs_cache.remove(cfg_id);
                            host::refresh_view("smart-tomcat-services");
                            Ok(json!({ "cleaned": true }))
                        }
                        Err(e) => Err(e),
                    }
                } else {
                    Err("Configuration not found".into())
                }
            }
            "readLogs" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                let file = params.get("file").and_then(Value::as_str);
                let tail = params.get("tail").and_then(Value::as_u64).unwrap_or(300) as u32;
                let clear = params.get("clear").and_then(Value::as_bool).unwrap_or(false);
                let proj = self.resolve_project(Some(ctx));
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    match host::fs::plugin_dir()
                        .map(|dir| effective_catalina_base(&dir, &cfg, &cfg.project_root))
                        .and_then(|base| {
                            if clear {
                                for srv in &self.servers {
                                    if let Err(err) = validate_catalina_base_not_home(&base, &srv.tomcat_home) {
                                        return Err(Error::Invalid(err));
                                    }
                                }
                            }
                            read_logs(&base, file, tail, clear, proj.as_ref())
                        })
                    {
                        Ok(logs) => {
                            self.logs_cache.insert(cfg_id.to_owned(), logs.content.clone());
                            host::refresh_view("smart-tomcat-services");
                            Ok(json!({ "logs": logs }))
                        }
                        Err(e) => Err(e.to_string()),
                    }
                } else {
                    Err("Configuration not found".into())
                }
            }
            "browseFile" => {
                let title = params
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("Select File");
                let extensions: Vec<String> = params
                    .get("extensions")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                let filter_name = params
                    .get("filterName")
                    .and_then(Value::as_str)
                    .unwrap_or("Files")
                    .to_owned();
                let filters = if extensions.is_empty() {
                    Vec::new()
                } else {
                    vec![FileFilter {
                        name: filter_name,
                        extensions,
                    }]
                };
                let dialog = FileDialog {
                    save: false,
                    name: None,
                    filters,
                };
                match host::pick_file(title, &dialog) {
                    Ok(Some(path)) => {
                        let root = self.current_project_root();
                        let rel = if params.get("relative").and_then(Value::as_bool) == Some(true)
                            && !root.is_empty()
                        {
                            relative_path(&root, &path)
                        } else {
                            path
                        };
                        Ok(json!({ "path": rel }))
                    }
                    Ok(None) => Ok(json!({ "path": Value::Null })),
                    Err(e) => Err(e.to_string()),
                }
            }
            "openSettings" => {
                host::open_settings(None)
                    .map(|_| json!({ "opened": true }))
                    .map_err(|e| e.to_string())
            }
            "openPermissions" => {
                host::open_permissions()
                    .map(|_| json!({ "opened": true }))
                    .map_err(|e| e.to_string())
            }
            "openInRunConfigs" => {
                let cfg_id = params.get("configId").and_then(Value::as_str).unwrap_or("");
                if let Some(cfg) = self.configs.iter().find(|c| c.id == cfg_id).cloned() {
                    self.upsert_native_run_config(&cfg)
                        .map_err(|e| e.to_string())
                        .and_then(|saved_id| {
                            host::open_edit_configurations(Some(&saved_id))
                                .map(|_| json!({ "id": saved_id }))
                                .map_err(|e| e.to_string())
                        })
                } else {
                    Err("Configuration not found".into())
                }
            }
            "copyText" => {
                let text = params.get("text").and_then(Value::as_str).unwrap_or("");
                host::copy_to_clipboard(text)
                    .map(|_| json!({ "copied": true }))
                    .map_err(|e| e.to_string())
            }
            _ => Err(format!("Unknown RPC method: {method}")),
        };

        let msg = match res {
            Ok(data) => json!({ "op": "rpc-result", "id": id, "ok": true, "data": data }),
            Err(err) => json!({ "op": "rpc-result", "id": id, "ok": false, "error": err }),
        };
        let _ = host::post_view_message(view_id, &msg.to_string());
    }
}

impl Plugin for SmartTomcatPlugin {
    fn activate(&mut self, ctx: &Context) -> Result<(), Error> {
        if ctx.has("storage") {
            self.ensure_storage_loaded();
        } else {
            self.storage_loaded = true;
        }
        if ctx.has("events") {
            let _ = host::subscribe(EventKind::RunStarted);
            let _ = host::subscribe(EventKind::RunExited);
            let _ = host::subscribe(EventKind::TerminalExited);
            let _ = host::subscribe(EventKind::BuildSynced);
            let _ = host::subscribe(EventKind::JavaClassesRedefined);
            let _ = host::subscribe(EventKind::SettingsChanged);
            let _ = host::subscribe(EventKind::ProjectClosed);
            let sub_opts = SubscriptionOptions::new([
                "**/pom.xml",
                "**/build.gradle",
                "**/build.gradle.kts",
                "**/settings.gradle*",
                "**/WEB-INF/web.xml",
                "**/.idea/workspace.xml",
                "**/.idea/runConfigurations/*.xml",
                "**/.run/*.run.xml",
                "**/.openidea/settings.toml",
                "**/.java-version",
                "**/.sdkmanrc",
                "**/.tool-versions",
                "**/mise.toml",
                "**/.mise.toml",
                "**/.idea/misc.xml",
            ])
            .with_debounce_ms(400);
            if host::subscribe_paths_with_options("files-changed", &sub_opts).is_err() {
                let _ = host::subscribe(EventKind::FilesChanged);
            }
        }
        self.sync_console_rules();
        let root = if ctx.has("project.read") {
            self.resolve_project(None)
                .and_then(|p| p.root().ok())
                .unwrap_or_default()
        } else {
            String::new()
        };
        self.sync_ui_surfaces(Some(&root));
        Ok(())
    }

    fn deactivate(&mut self) {
        self.active_tasks.clear();
        let _ = host::set_console_rules(&[]);
        let _ = host::set_console_links(&[]);
    }

    fn run_command(
        &mut self,
        id: &str,
        ctx: &Invocation,
        arg: Option<&str>,
    ) -> Result<Option<String>, Error> {
        self.ensure_storage_loaded();
        match id {
            "open" => {
                self.open_webview_tab("config", json!({}), Some(ctx));
                Ok(None)
            }
            "open-servers" => {
                self.open_webview_tab("servers", json!({}), Some(ctx));
                Ok(None)
            }
            "add-server" => self.cmd_add_server(ctx),
            "detect-servers" => self.cmd_detect_servers(ctx),
            "new-config" => {
                let root = self
                    .ensure_scanned(Some(ctx), true)
                    .unwrap_or_else(|| self.current_project_root());
                let cfg = self.create_default_config_for_root(&root, None);
                self.sync_ui_surfaces(Some(&root));
                self.open_webview_tab("config", json!({ "configId": cfg.id }), Some(ctx));
                Ok(Some(cfg.id))
            }
            "import-idea-configs" => {
                let proj = self
                    .resolve_project(Some(ctx))
                    .ok_or_else(|| Error::NotFound("No open project".into()))?;
                let root = self
                    .ensure_scanned(Some(ctx), true)
                    .unwrap_or_else(|| self.current_project_root());
                let added = self.import_idea_configs_for_project(&proj, &root);
                self.sync_ui_surfaces(Some(&root));
                host::notify(
                    NotificationLevel::Info,
                    "SmartTomcat",
                    &if is_zh() {
                        format!("已从 IntelliJ IDEA 配置中导入 {added} 个 SmartTomcat 运行配置。")
                    } else {
                        format!("Imported {added} SmartTomcat configuration(s) from IDEA files.")
                    },
                );
                Ok(Some(added.to_string()))
            }
            "build-module" => {
                ensure_call_budget(MIN_BUILD_BUDGET_MS, "build module")?;
                let cfg_id = self.resolve_target_config_id(arg, ctx, true)?;
                let proj = self.resolve_project(Some(ctx));
                let root = proj
                    .as_ref()
                    .and_then(|p| p.root().ok())
                    .unwrap_or_else(|| self.current_project_root());
                let cfg = self
                    .configs
                    .iter()
                    .find(|c| c.id == cfg_id)
                    .cloned()
                    .ok_or_else(|| Error::NotFound("Configuration not found".into()))?;
                let task = host::begin_task(&format!("Building module: {}", cfg.name), true);
                task.report(0, None, Some("Running pre-launch build"));
                let res = self
                    .prepare_spec_for_config(&cfg, proj.as_ref(), &root, false)
                    .and_then(|(_, _, spec)| build_module(&spec, proj.as_ref()))?;
                host::notify(
                    NotificationLevel::Info,
                    "SmartTomcat",
                    &if is_zh() {
                        format!("模块编译完成：{}", cfg.name)
                    } else {
                        format!("Module build succeeded: {}", cfg.name)
                    },
                );
                Ok(Some(res.command))
            }
            "run-config" => {
                let cfg_id = self.resolve_target_config_id(arg, ctx, true)?;
                let op = self.launch_config(&cfg_id, false, ctx)?;
                Ok(Some(op))
            }
            "debug-config" => {
                let cfg_id = self.resolve_target_config_id(arg, ctx, true)?;
                let op = self.launch_config(&cfg_id, true, ctx)?;
                Ok(Some(op))
            }
            "stop-config" => {
                let cfg_id = self.resolve_target_config_id(arg, ctx, true)?;
                let proj = self.resolve_project(Some(ctx));
                let cfg = self
                    .configs
                    .iter()
                    .find(|c| c.id == cfg_id)
                    .cloned()
                    .ok_or_else(|| Error::NotFound("Configuration not found".into()))?;
                self.stop_config_instance(&cfg, proj.as_ref())?;
                let root = self.current_project_root();
                self.sync_ui_surfaces(Some(&root));
                Ok(None)
            }
            "restart-config" => {
                let cfg_id = self.resolve_target_config_id(arg, ctx, true)?;
                let op = self.restart_config(&cfg_id, ctx)?;
                Ok(Some(op))
            }
            "open-browser" => {
                if let Some(link_url) = arg
                    .and_then(|a| serde_json::from_str::<Value>(a.trim()).ok())
                    .and_then(|v| v.get("text").and_then(Value::as_str).map(str::trim).map(str::to_owned))
                    .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                {
                    host::open_url(&link_url)?;
                    return Ok(Some(link_url));
                }
                let cfg_id = self.resolve_target_config_id(arg, ctx, true)?;
                let cfg = self
                    .configs
                    .iter()
                    .find(|c| c.id == cfg_id)
                    .ok_or_else(|| Error::NotFound("Configuration not found".into()))?;
                let url = build_app_url(cfg);
                host::open_url(&url)?;
                Ok(Some(url))
            }
            "clean-cache" => {
                let cfg_id = self.resolve_target_config_id(arg, ctx, true)?;
                let proj = self.resolve_project(Some(ctx));
                let cfg = self
                    .configs
                    .iter()
                    .find(|c| c.id == cfg_id)
                    .cloned()
                    .ok_or_else(|| Error::NotFound("Configuration not found".into()))?;
                let plugin_dir = host::fs::plugin_dir()?;
                let base = effective_catalina_base(&plugin_dir, &cfg, &cfg.project_root);
                for srv in &self.servers {
                    validate_catalina_base_not_home(&base, &srv.tomcat_home)
                        .map_err(Error::Invalid)?;
                }
                clean_cache(&base, proj.as_ref())?;
                self.logs_cache.remove(&cfg_id);
                host::notify(
                    NotificationLevel::Info,
                    "SmartTomcat",
                    &if is_zh() {
                        format!("已清理缓存：{}", cfg.name)
                    } else {
                        format!("Cleaned work/temp/logs cache for {}", cfg.name)
                    },
                );
                Ok(None)
            }
            "refresh" => {
                let root = self
                    .ensure_scanned(Some(ctx), true)
                    .unwrap_or_else(|| self.current_project_root());
                self.sync_ui_surfaces(Some(&root));
                Ok(None)
            }
            "toggle-console-highlight" => {
                let next = !self.is_console_highlighting_enabled();
                self.console_highlight_override = Some(next);
                self.persist_console_override();
                self.sync_console_rules();
                Ok(Some(next.to_string()))
            }
            "quick-run-here" => self.cmd_quick_here(ctx, arg, Some(false)),
            "quick-debug-here" => self.cmd_quick_here(ctx, arg, Some(true)),
            "create-config-here" => self.cmd_quick_here(ctx, arg, None),
            "prepare-run-config" => self.cmd_prepare_run_config(ctx, arg),
            "open-settings" => {
                host::open_settings(None)?;
                Ok(None)
            }
            "open-in-edit-configs" => {
                let cfg_id = self.resolve_target_config_id(arg, ctx, false)?;
                let cfg = self
                    .configs
                    .iter()
                    .find(|c| c.id == cfg_id)
                    .cloned()
                    .ok_or_else(|| Error::NotFound("Configuration not found".into()))?;
                let saved_id = self.upsert_native_run_config(&cfg)?;
                host::open_edit_configurations(Some(&saved_id))?;
                Ok(Some(saved_id))
            }
            _ => Err(Error::NotFound(format!("Unknown command: {id}"))),
        }
    }

    fn handle_events(&mut self, events: &[Event], ctx: &Invocation) {
        self.ensure_storage_loaded();
        let mut settings_dirty = false;
        let mut files_dirty = false;
        let mut jdk_files_dirty = false;
        let mut sessions_dirty = false;
        let mut build_synced_ok = false;

        for event in events {
            if let Some(started) = event.run_started() {
                self.clear_tracked_tasks_for_operation(&started.id);
                let raw_cfg = started
                    .config
                    .strip_prefix("plugin:ruyimg.smart-tomcat:tomcat-run:")
                    .or_else(|| started.config.strip_prefix("plugin:ruyimg.smart-tomcat:"))
                    .unwrap_or(&started.config);
                let stripped_cfg = raw_cfg.strip_prefix("cfg-").unwrap_or(raw_cfg);
                if let Some(cfg) = self
                    .configs
                    .iter()
                    .find(|c| {
                        c.id == started.config
                            || c.id == raw_cfg
                            || c.id == stripped_cfg
                            || format!("cfg-{}", sanitize_config_id(&c.id)) == raw_cfg
                    })
                    .cloned()
                {
                    self.clear_tracked_tasks_for_config(&cfg.id);
                    if !self
                        .sessions
                        .iter()
                        .any(|s| s.operation_id == started.id && s.config_id == cfg.id)
                    {
                        let url = build_app_url(&cfg);
                        self.sessions.retain(|s| s.config_id != cfg.id);
                        self.sessions.push(RunningSession {
                            operation_id: started.id,
                            config_id: cfg.id.clone(),
                            config_name: cfg.name.clone(),
                            project_root: cfg.project_root.clone(),
                            http_port: cfg.http_port,
                            admin_port: cfg.admin_port,
                            ssl_enabled: cfg.ssl_enabled,
                            ssl_port: cfg.ssl_port,
                            context_path: normalize_context_path(&cfg.context_path),
                            debug: started.debug,
                            url,
                        });
                        sessions_dirty = true;
                    }
                }
                continue;
            }
            if let Some(exited) = event.run_exited() {
                self.clear_tracked_tasks_for_operation(&exited.id);
                let before = self.sessions.len();
                self.sessions.retain(|s| s.operation_id != exited.id);
                if self.sessions.len() != before {
                    sessions_dirty = true;
                }
                continue;
            }
            if let Some(tex) = event.terminal_exited() {
                self.clear_tracked_tasks_for_operation(&tex.id);
                let before = self.sessions.len();
                self.sessions.retain(|s| s.operation_id != tex.id);
                if self.sessions.len() != before {
                    sessions_dirty = true;
                }
                continue;
            }
            match event {
                Event::ProjectClosed(closed_root) => {
                    self.clear_tracked_tasks_for_project(closed_root);
                    self.scans.remove(closed_root);
                    if self.jdks_loaded_root.as_deref() == Some(closed_root.as_str()) {
                        self.jdks_loaded_root = None;
                    }
                    if self.last_project_root.as_deref() == Some(closed_root.as_str()) {
                        self.last_project_root = None;
                    }
                    if host::projects().map(|p| p.is_empty()).unwrap_or(true) {
                        self.active_views.clear();
                    }
                    let before = self.sessions.len();
                    self.sessions.retain(|s| s.project_root != *closed_root);
                    if self.sessions.len() != before {
                        sessions_dirty = true;
                    }
                }
                Event::Other { kind, data } if kind == "task-cancelled" => {
                    if self.handle_task_cancelled(data) {
                        sessions_dirty = true;
                    }
                }
                Event::Other { kind, data } if kind == "build-synced" => {
                    let sync_failed = serde_json::from_str::<Value>(data)
                        .ok()
                        .and_then(|v| v.get("ok").and_then(Value::as_bool))
                        == Some(false);
                    if !sync_failed {
                        files_dirty = true;
                        jdk_files_dirty = true;
                        build_synced_ok = true;
                    }
                }
                Event::Other { kind, data } if kind == "java-classes-redefined" => {
                    if !self.sessions.is_empty()
                        && let Ok(val) = serde_json::from_str::<Value>(data)
                    {
                        let event_session = val.get("session").and_then(Value::as_str).filter(|s| !s.is_empty());
                        let matches_tomcat = match event_session {
                            Some(sid) => self.sessions.iter().any(|s| s.operation_id == sid),
                            None => self.sessions.iter().any(|s| s.debug),
                        };
                        if matches_tomcat {
                            if let Some(err) = val.get("error").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                                host::notify(
                                    NotificationLevel::Warning,
                                    "SmartTomcat HotSwap",
                                    err,
                                );
                            } else if let Some(classes) = val.get("classes").and_then(Value::as_array)
                                && !classes.is_empty()
                            {
                                host::notify(
                                    NotificationLevel::Info,
                                    "SmartTomcat HotSwap",
                                    &format!("Redefined {} class(es) in running JVM", classes.len()),
                                );
                            }
                            sessions_dirty = true;
                        }
                    }
                }
                Event::Other { kind, data } if kind == "settings-changed" => {
                    settings_dirty = true;
                    if settings_event_may_affect_jdks(data) {
                        jdk_files_dirty = true;
                    }
                }
                Event::FilesChanged(batch) => {
                    files_dirty = true;
                    let touches_jdk = batch
                        .created
                        .iter()
                        .chain(batch.modified.iter())
                        .chain(batch.removed.iter())
                        .any(|p| {
                            let norm = p.replace('\\', "/");
                            norm.ends_with(".openidea/settings.toml")
                                || norm.ends_with("/pom.xml")
                                || norm == "pom.xml"
                                || norm.ends_with("/build.gradle")
                                || norm == "build.gradle"
                                || norm.ends_with("/build.gradle.kts")
                                || norm == "build.gradle.kts"
                                || norm.ends_with("/.java-version")
                                || norm == ".java-version"
                                || norm.ends_with("/.sdkmanrc")
                                || norm == ".sdkmanrc"
                                || norm.ends_with("/.tool-versions")
                                || norm == ".tool-versions"
                                || norm.ends_with("/mise.toml")
                                || norm == "mise.toml"
                                || norm.ends_with("/.mise.toml")
                                || norm == ".mise.toml"
                                || norm.ends_with(".idea/misc.xml")
                        });
                    if touches_jdk {
                        jdk_files_dirty = true;
                    }
                }
                _ => {}
            }
        }

        if jdk_files_dirty {
            self.jdks_loaded_root = None;
        }
        if settings_dirty {
            self.sync_console_rules();
        }
        if files_dirty {
            let _ = self.ensure_scanned(Some(ctx), true);
        }
        if build_synced_ok {
            let proj = self.resolve_project(Some(ctx));
            Self::notify_run_configs_changed(proj.as_ref());
        }
        if settings_dirty || files_dirty || sessions_dirty {
            let proj = self.resolve_project(Some(ctx));
            let root = proj
                .as_ref()
                .and_then(|p| p.root().ok())
                .unwrap_or_else(|| self.current_project_root());
            if jdk_files_dirty && !self.active_views.is_empty() {
                self.ensure_jdks_detected(proj.as_ref(), &root, true, false);
            }
            self.sync_ui_surfaces(Some(&root));
        }
    }
}

impl LaunchConfigurations for SmartTomcatPlugin {
    fn launch_configurations(&mut self, project_root: &str) -> Vec<PluginLaunchConfiguration> {
        self.ensure_storage_loaded();
        let mut out = vec![PluginLaunchConfiguration {
            config: PluginRunConfiguration {
                id: RUNNER_CONFIG_ID.to_owned(),
                name: "SmartTomcat Runner".to_owned(),
                program: "java".to_owned(),
                args: Vec::new(),
                cwd: None,
                test: false,
                framework: None,
            },
            env: Vec::new(),
            debugger: Some(Debugger::Launch {
                language: "java".to_owned(),
            }),
        }];

        let Ok((plugin_dir, launcher_jar)) = ensure_launcher_jar() else {
            return out;
        };
        let add_opens = self.host_java_is_9_or_newer(None);

        let scan = self.scans.get(project_root).cloned().unwrap_or_default();
        for cfg in self.configs_for_root(project_root) {
            let Some(server) = self
                .servers
                .iter()
                .find(|s| s.id == cfg.server_id)
                .or_else(|| self.default_server())
            else {
                continue;
            };
            let eff_root = if cfg.project_root.is_empty() {
                project_root.to_owned()
            } else {
                cfg.project_root.clone()
            };
            let catalina_base = effective_catalina_base(&plugin_dir, &cfg, &eff_root);
            if validate_catalina_base_not_home(&catalina_base, &server.tomcat_home).is_err() {
                continue;
            }
            let spec = self.build_launch_spec(
                &cfg,
                Some(server),
                &catalina_base,
                Vec::new(),
                &scan,
                false,
            );
            let Ok(spec_path) = write_launch_spec(&plugin_dir, &spec) else {
                continue;
            };
            let args = build_java_boot_args(
                &launcher_jar,
                server,
                &cfg,
                &catalina_base,
                &spec_path,
                add_opens,
            );
            let (safe_env, _) = filter_safe_launch_env(&cfg.env_vars);
            let safe_id = format!("cfg-{}", sanitize_config_id(&cfg.id));
            let display_name = cfg
                .name
                .replace(['\r', '\n'], " ")
                .chars()
                .take(120)
                .collect::<String>();
            if out.iter().any(|c| c.config.id == safe_id) {
                continue;
            }
            out.push(PluginLaunchConfiguration {
                config: PluginRunConfiguration {
                    id: safe_id,
                    name: if display_name.is_empty() {
                        "SmartTomcat".to_owned()
                    } else {
                        display_name
                    },
                    program: "java".to_owned(),
                    args,
                    cwd: None,
                    test: false,
                    framework: None,
                },
                env: safe_env,
                debugger: Some(Debugger::Launch {
                    language: "java".to_owned(),
                }),
            });
        }
        out
    }
}

impl Views for SmartTomcatPlugin {
    fn render(
        &mut self,
        view: &str,
        _viewport: Option<Viewport>,
        ctx: &Invocation,
    ) -> Result<View, Error> {
        self.ensure_storage_loaded();
        match view {
            "smart-tomcat" | "tomcat-run" => Ok(View::message("SmartTomcat")),
            "smart-tomcat-services" => {
                let root = self
                    .ensure_scanned(Some(ctx), false)
                    .unwrap_or_else(|| self.current_project_root());
                let cfgs = self.configs_for_root(&root);
                let detected = self
                    .scans
                    .get(&root)
                    .map(|s| s.webapps.as_slice())
                    .unwrap_or(&[]);
                Ok(render_services_view(
                    &cfgs,
                    &self.servers,
                    &self.sessions,
                    detected,
                    is_zh(),
                ))
            }
            _ => Err(Error::NotFound(format!("Unknown view: {view}"))),
        }
    }

    fn handle(&mut self, view: &str, event: ViewEvent, ctx: &Invocation) -> Result<(), Error> {
        self.ensure_storage_loaded();
        match view {
            "smart-tomcat-services" => match event {
                ViewEvent::Button(ref id) if id == "refresh" => {
                    let root = self
                        .ensure_scanned(Some(ctx), true)
                        .unwrap_or_else(|| self.current_project_root());
                    self.sync_ui_surfaces(Some(&root));
                    Ok(())
                }
                ViewEvent::Button(ref id) if id == "open-panel" => {
                    self.open_webview_tab("config", json!({}), Some(ctx));
                    Ok(())
                }
                ViewEvent::Button(ref id) if id == "new-config" => {
                    let root = self
                        .ensure_scanned(Some(ctx), true)
                        .unwrap_or_else(|| self.current_project_root());
                    let cfg = self.create_default_config_for_root(&root, None);
                    self.sync_ui_surfaces(Some(&root));
                    self.open_webview_tab("config", json!({ "configId": cfg.id }), Some(ctx));
                    Ok(())
                }
                ViewEvent::Activate(key) => {
                    if let Some(cfg_id) = key.strip_prefix("config:") {
                        self.open_webview_tab("config", json!({ "configId": cfg_id }), Some(ctx));
                    } else if let Some(srv_id) = key.strip_prefix("server:") {
                        self.open_webview_tab("servers", json!({ "serverId": srv_id }), Some(ctx));
                    } else if let Some(deploy) = key.strip_prefix("webapp:") {
                        let root = self
                            .ensure_scanned(Some(ctx), false)
                            .unwrap_or_else(|| self.current_project_root());
                        let cfg = self.create_default_config_for_root(&root, Some(deploy));
                        self.sync_ui_surfaces(Some(&root));
                        self.open_webview_tab("config", json!({ "configId": cfg.id }), Some(ctx));
                    }
                    Ok(())
                }
                _ => Ok(()),
            },
            "smart-tomcat" | "tomcat-run" => {
                if let ViewEvent::Message(raw) = event
                    && let Ok(msg) = serde_json::from_str::<Value>(&raw)
                {
                    self.active_views.insert(view.to_owned());
                    match msg.get("op").and_then(Value::as_str) {
                        Some("ready") => {
                            let proj = self.resolve_project(Some(ctx));
                            let root = self
                                .ensure_scanned(Some(ctx), false)
                                .unwrap_or_else(|| self.current_project_root());
                            self.ensure_jdks_detected(proj.as_ref(), &root, false, false);
                            let pending = if view == "smart-tomcat" {
                                self.pending_panel_action.take()
                            } else {
                                None
                            };
                            let snapshot =
                                self.build_snapshot_json(&root, view == "smart-tomcat");
                            let init = json!({
                                "op": "init",
                                "locale": effective_locale(),
                                "pending": pending,
                                "snapshot": snapshot,
                            });
                            let _ = host::post_view_message(view, &init.to_string());
                        }
                        Some("rpc") => {
                            let id = msg.get("id").cloned().unwrap_or(json!(0));
                            let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
                            let params = msg.get("params").cloned().unwrap_or(json!({}));
                            self.handle_webview_rpc(view, id, method, &params, ctx);
                        }
                        _ => {}
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

impl Details for SmartTomcatPlugin {
    fn detail(&mut self, view: &str, key: &str, ctx: &Invocation) -> Result<Vec<Tab>, Error> {
        self.ensure_storage_loaded();
        if view != "smart-tomcat-services" {
            return Ok(Vec::new());
        }
        let root = self
            .ensure_scanned(Some(ctx), false)
            .unwrap_or_else(|| self.current_project_root());
        let cfgs = self.configs_for_root(&root);
        let detected = self
            .scans
            .get(&root)
            .map(|s| s.webapps.as_slice())
            .unwrap_or(&[]);
        let plugin_dir = host::fs::plugin_dir().unwrap_or_default();
        Ok(render_service_details(
            key,
            &cfgs,
            &self.servers,
            &self.sessions,
            detected,
            &self.previews,
            &self.logs_cache,
            &plugin_dir,
            is_zh(),
        ))
    }
}

impl LanguageFeatures for SmartTomcatPlugin {
    fn gutter_actions(&mut self, doc: &LangDoc) -> Vec<GutterAction> {
        if host::setting_bool("disableRunConfigurationProducer").unwrap_or(false) {
            return Vec::new();
        }
        let active = self.active_gutter_session_for_path(&doc.path);
        compute_gutter_actions_with_state(doc, is_zh(), active.as_ref())
    }
}

impl RunAnything for SmartTomcatPlugin {
    fn suggest(&mut self, project: &str, prefix: &str, text: &str) -> Vec<RunAnythingItem> {
        self.ensure_storage_loaded();
        let trimmed = text.trim();
        let query = trimmed
            .strip_prefix(prefix)
            .unwrap_or(trimmed)
            .trim()
            .to_ascii_lowercase();
        let mut items = Vec::new();
        for cfg in self.configs_for_root(project) {
            let port = if cfg.ssl_enabled { cfg.ssl_port } else { cfg.http_port };
            let detail = format!(":{port}{}", cfg.context_path);
            let run_line = format!("{prefix} run {}", cfg.name);
            if query.is_empty() || run_line.to_ascii_lowercase().contains(&query) {
                items.push(RunAnythingItem {
                    label: format!("run {}", cfg.name),
                    detail: Some(format!("Run SmartTomcat {detail}")),
                    line: Some(run_line),
                });
            }
            let dbg_line = format!("{prefix} debug {}", cfg.name);
            if query.is_empty() || dbg_line.to_ascii_lowercase().contains(&query) {
                items.push(RunAnythingItem {
                    label: format!("debug {}", cfg.name),
                    detail: Some(format!("Debug SmartTomcat {detail}")),
                    line: Some(dbg_line),
                });
            }
            if self.sessions.iter().any(|s| s.config_id == cfg.id) {
                let stop_line = format!("{prefix} stop {}", cfg.name);
                if query.is_empty() || stop_line.to_ascii_lowercase().contains(&query) {
                    items.push(RunAnythingItem {
                        label: format!("stop {}", cfg.name),
                        detail: Some(format!("Stop active Tomcat {detail}")),
                        line: Some(stop_line),
                    });
                }
            }
        }
        for (cmd, desc) in [
            ("open", "Open SmartTomcat Panel"),
            ("detect", "Auto-detect local Tomcat servers"),
            ("settings", "Open SmartTomcat Settings"),
        ] {
            let line = format!("{prefix} {cmd}");
            if query.is_empty() || line.to_ascii_lowercase().contains(&query) {
                items.push(RunAnythingItem {
                    label: cmd.to_owned(),
                    detail: Some(desc.to_owned()),
                    line: Some(line),
                });
            }
        }
        items.truncate(100);
        items
    }

    fn run(&mut self, project: &str, prefix: &str, line: &str) -> bool {
        self.ensure_storage_loaded();
        let rest = line
            .trim()
            .strip_prefix(prefix)
            .unwrap_or(line.trim())
            .trim();
        let (sub, arg) = match rest.split_once(char::is_whitespace) {
            Some((s, a)) => (s.trim().to_ascii_lowercase(), a.trim()),
            None => (rest.to_ascii_lowercase(), ""),
        };
        match sub.as_str() {
            "" | "open" => {
                self.open_webview_tab("config", json!({}), None);
                true
            }
            "settings" => {
                let _ = host::open_settings(None);
                true
            }
            "detect" => {
                let proj = host::invoking_project().or_else(|| host::project_of(project));
                if let Ok(detected) = detect_servers(proj.as_ref()) {
                    for p in detected {
                        self.upsert_server_from_probe(p);
                    }
                    self.sync_ui_surfaces(Some(project));
                }
                true
            }
            "run" | "debug" => {
                let is_debug = sub == "debug";
                let cfgs = self.configs_for_root(project);
                let target = cfgs
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(arg) || c.id == arg)
                    .or_else(|| cfgs.first())
                    .cloned();
                if let Some(cfg) = target {
                    let native_id = Self::native_run_config_id(&cfg);
                    if let Err(err) = host::start_run(&native_id, &[], is_debug) {
                        if matches!(err, Error::Denied(_)) {
                            let _ = host::notify_with_actions(
                                NotificationLevel::Warning,
                                "SmartTomcat",
                                &err.to_string(),
                                &[NotificationAction::new("Permissions…", "open-settings")],
                            );
                        }
                        return true;
                    }
                    return true;
                }
                false
            }
            "stop" => {
                let cfgs = self.configs_for_root(project);
                let target = cfgs
                    .iter()
                    .find(|c| c.name.eq_ignore_ascii_case(arg) || c.id == arg)
                    .or_else(|| cfgs.first())
                    .cloned();
                if let Some(cfg) = target {
                    let proj = host::invoking_project().or_else(|| host::project_of(project));
                    let _ = self.stop_config_instance(&cfg, proj.as_ref());
                    self.sync_ui_surfaces(Some(project));
                    return true;
                }
                false
            }
            _ => false,
        }
    }
}

register_plugin!(
    SmartTomcatPlugin,
    launch_configurations,
    views,
    details,
    language_features,
    run_anything
);

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::ProcessOutput;
    use openidea_plugin::mock::MockHost;

    #[test]
    fn mock_host_probe_detect_create_and_launch_flow() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
            "build.read",
        ]);
        mock.set_project_root(Some("/tmp/demo-web"));
        mock.add_file(
            "/tmp/demo-web/pom.xml",
            "<project><groupId>com.example</groupId><artifactId>demo-web</artifactId><packaging>war</packaging></project>",
        );
        mock.add_file(
            "/tmp/demo-web/src/main/webapp/WEB-INF/web.xml",
            "<web-app version=\"5.0\"></web-app>",
        );

        let detected_json = r#"[{
            "name": "Tomcat 10.1.28",
            "tomcatHome": "/opt/tomcat10",
            "serverInfo": "Apache Tomcat/10.1.28",
            "version": "10.1.28.0",
            "majorVersion": 10,
            "isTomee": false,
            "defaultHttpPort": 8080,
            "defaultAdminPort": 8005
        }]"#;
        mock.on_process("java", move |_, _| {
            Ok(ProcessOutput {
                status: Some(0),
                stdout: detected_json.to_owned(),
                stderr: String::new(),
            })
        });

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();
        plugin.cmd_detect_servers(&mock.invocation()).unwrap();
        assert_eq!(plugin.servers.len(), 1);
        assert!(plugin.servers[0].is_default);

        let root = plugin.ensure_scanned(Some(&mock.invocation()), true).unwrap();
        assert_eq!(root, "/tmp/demo-web");
        assert_eq!(plugin.scans[&root].webapps.len(), 1);
        assert_eq!(plugin.scans[&root].webapps[0].module_key, "com.example:demo-web");
        assert_eq!(plugin.scans[&root].webapps[0].suggested_context_path, "/demo-web");

        let mut cfg = plugin.create_default_config_for_root(&root, None);
        assert_eq!(cfg.context_path, "/demo-web");
        cfg.env_vars.insert("SPRING_PROFILES_ACTIVE".into(), "dev".into());
        plugin.configs[0] = cfg.clone();

        // Verify spec sets apply_env_in_child=true on Run so custom envVars take effect
        let (_, _, spec) = plugin
            .prepare_spec_for_config(&cfg, None, &root, true)
            .unwrap();
        assert!(spec.apply_env_in_child);
        assert_eq!(
            spec.env_vars.get("SPRING_PROFILES_ACTIVE").map(String::as_str),
            Some("dev")
        );

        let launch_configs = plugin.launch_configurations(&root);
        assert!(launch_configs.iter().any(|c| c.config.id == RUNNER_CONFIG_ID));
        assert!(launch_configs.iter().any(|c| c.config.id.starts_with("cfg-")));
        for lc in &launch_configs {
            assert_eq!(
                lc.debugger,
                Some(Debugger::Launch {
                    language: "java".to_owned()
                })
            );
        }

        mock.set_run_configurations(launch_configs.into_iter().map(|c| c.config).collect());

        let op_id = plugin.launch_config(&cfg.id, false, &mock.invocation()).unwrap();
        assert!(!op_id.is_empty());
        assert_eq!(plugin.sessions.len(), 1);
        assert!(!plugin.sessions[0].debug);
        assert_eq!(mock.configuration_runs().len(), 1);
        assert_eq!(mock.configuration_runs()[0].1, RUNNER_CONFIG_ID);
        assert!(!mock.configuration_runs()[0].3);

        // Verify RunExited removes active session
        let exit_event = Event::Other {
            kind: "run-exited".to_owned(),
            data: json!({
                "id": op_id,
                "config": RUNNER_CONFIG_ID,
                "status": 0,
                "killed": false
            })
            .to_string(),
        };
        plugin.handle_events(&[exit_event], &mock.invocation());
        assert!(plugin.sessions.is_empty());

        let view = plugin
            .render("smart-tomcat-services", None, &mock.invocation())
            .unwrap();
        assert!(view.status.is_some());
        let tabs = plugin
            .detail(
                "smart-tomcat-services",
                &format!("config:{}", cfg.id),
                &mock.invocation(),
            )
            .unwrap();
        assert_eq!(tabs.len(), 4);
    }

    #[test]
    fn mock_host_webview_rpc_save_duplicate_delete_and_import_idea() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/shop"));
        mock.add_file(
            "/tmp/shop/.idea/workspace.xml",
            r#"<project><component name="RunManager">
                <configuration name="IDEA Shop" type="com.poratu.idea.plugins.tomcat" factoryName="Smart Tomcat">
                    <option name="docBase" value="$PROJECT_DIR$/src/main/webapp" />
                    <option name="contextPath" value="/shop" />
                    <option name="port" value="8099" />
                </configuration>
            </component></project>"#,
        );

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();

        plugin
            .handle(
                "smart-tomcat",
                ViewEvent::Message(json!({ "op": "ready" }).to_string()),
                &mock.invocation(),
            )
            .unwrap();

        // Import IDEA configuration via RPC
        plugin
            .handle(
                "smart-tomcat",
                ViewEvent::Message(
                    json!({
                        "op": "rpc",
                        "id": 1,
                        "method": "importIdeaConfigs",
                        "params": {}
                    })
                    .to_string(),
                ),
                &mock.invocation(),
            )
            .unwrap();
        assert_eq!(plugin.configs.len(), 1);
        assert_eq!(plugin.configs[0].name, "IDEA Shop");
        assert_eq!(plugin.configs[0].http_port, 8099);

        let mut updated = plugin.configs[0].clone();
        updated.http_port = 9090;
        updated.ajp_enabled = true;
        updated.ajp_port = 9009;

        plugin
            .handle(
                "smart-tomcat",
                ViewEvent::Message(
                    json!({
                        "op": "rpc",
                        "id": 2,
                        "method": "saveConfig",
                        "params": { "config": updated }
                    })
                    .to_string(),
                ),
                &mock.invocation(),
            )
            .unwrap();
        assert_eq!(plugin.configs[0].http_port, 9090);
        assert_eq!(plugin.configs[0].ajp_port, 9009);

        let orig_id = plugin.configs[0].id.clone();
        plugin
            .handle(
                "smart-tomcat",
                ViewEvent::Message(
                    json!({
                        "op": "rpc",
                        "id": 3,
                        "method": "duplicateConfig",
                        "params": { "configId": orig_id }
                    })
                    .to_string(),
                ),
                &mock.invocation(),
            )
            .unwrap();
        assert_eq!(plugin.configs.len(), 2);
        assert_eq!(plugin.configs[1].http_port, 9091);

        let dup_id = plugin.configs[1].id.clone();
        plugin
            .handle(
                "smart-tomcat",
                ViewEvent::Message(
                    json!({
                        "op": "rpc",
                        "id": 4,
                        "method": "deleteConfig",
                        "params": { "configId": dup_id }
                    })
                    .to_string(),
                ),
                &mock.invocation(),
            )
            .unwrap();
        assert_eq!(plugin.configs.len(), 1);
    }

    #[test]
    fn mock_host_rejects_catalina_base_matching_tomcat_home() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/shop"));
        mock.add_file("/tmp/shop/src/main/webapp/WEB-INF/web.xml", "<web-app/>");

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();

        plugin.servers.push(TomcatServer {
            id: "srv-10".into(),
            name: "Tomcat 10".into(),
            tomcat_home: "/tmp/review-home".into(),
            version: "10.1.57".into(),
            major_version: 10,
            is_tomee: false,
            default_http_port: 8080,
            default_admin_port: 8005,
            is_default: true,
        });

        let mut unsafe_cfg = plugin.create_default_config_for_root("/tmp/shop", None);
        unsafe_cfg.server_id = "srv-10".into();
        unsafe_cfg.catalina_base = "/tmp/review-home/".into();
        if let Some(pos) = plugin.configs.iter().position(|c| c.id == unsafe_cfg.id) {
            plugin.configs[pos] = unsafe_cfg.clone();
        }

        // Public run-config command must reject before emitting specs or starting processes.
        let run_res = plugin.run_command("run-config", &mock.invocation(), Some(&unsafe_cfg.id));
        assert!(matches!(run_res, Err(Error::Invalid(_))));
        assert!(mock.configuration_runs().is_empty());

        // Public preview/openConfigFile/saveConfig/clean-cache must reject overlapping base paths.
        assert!(matches!(
            plugin.run_command("clean-cache", &mock.invocation(), Some(&unsafe_cfg.id)),
            Err(Error::Invalid(_))
        ));

        let launch_configs = plugin.launch_configurations("/tmp/shop");
        assert!(launch_configs
            .iter()
            .all(|c| c.config.id == RUNNER_CONFIG_ID));

        let mut nested_cfg = unsafe_cfg.clone();
        nested_cfg.catalina_base = "/tmp/review-home/./sub".into();
        plugin
            .handle(
                "smart-tomcat",
                ViewEvent::Message(
                    json!({
                        "op": "rpc",
                        "id": 99,
                        "method": "saveConfig",
                        "params": { "config": nested_cfg }
                    })
                    .to_string(),
                ),
                &mock.invocation(),
            )
            .unwrap();
        // Original stored config must not be overwritten with nested path.
        assert_eq!(plugin.configs[0].catalina_base, "/tmp/review-home/");
    }

    #[test]
    fn mock_host_custom_jdk_launch_configurations_stay_on_granted_java() {
        // Manifest grants ONLY `process:java` (plus standard project/storage/events/net/clipboard).
        // No `process:/synthetic/...` grants exist.
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
            "build.read",
            "clipboard",
            "editor.read",
            "net:127.0.0.1",
            "net:localhost",
        ]);
        mock.set_project_root(Some("/tmp/custom-jdk-shop"));
        mock.add_file("/tmp/custom-jdk-shop/src/main/webapp/WEB-INF/web.xml", "<web-app/>");

        let jdks_json = r#"[{
            "name": "Temurin 21.0.5",
            "home": "/synthetic/jdk-21",
            "version": "21.0.5",
            "majorVersion": 21,
            "vendor": "Temurin",
            "source": "openidea-settings",
            "isProjectDefault": false
        }]"#;

        // Handler simulates host `java` only: `-version` returns JDK 8; `--action detect-jdks` returns detected JDK 21.
        mock.on_process("java", move |args, _| {
            if args.iter().any(|a| a == "-version") {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: String::new(),
                    stderr: "openjdk version \"1.8.0_402\"\n".to_owned(),
                })
            } else if args.windows(2).any(|w| w == ["--action", "detect-jdks"]) {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: jdks_json.to_owned(),
                    stderr: String::new(),
                })
            } else {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "{}".to_owned(),
                    stderr: String::new(),
                })
            }
        });

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();

        plugin.servers.push(TomcatServer {
            id: "srv-10".into(),
            name: "Tomcat 10".into(),
            tomcat_home: "/opt/tomcat10".into(),
            version: "10.1.57".into(),
            major_version: 10,
            is_tomee: false,
            default_http_port: 8080,
            default_admin_port: 8005,
            is_default: true,
        });

        // Populate `detected_jdks` through public WebView RPC (`detectJdks`).
        plugin
            .handle(
                "smart-tomcat",
                ViewEvent::Message(
                    json!({ "op": "rpc", "id": 1, "method": "detectJdks", "params": {} }).to_string(),
                ),
                &mock.invocation(),
            )
            .unwrap();
        assert_eq!(plugin.detected_jdks.len(), 1);
        assert_eq!(plugin.detected_jdks[0].home, "/synthetic/jdk-21");

        // Store 3 configs: default JDK, manual JDK 8, and detected JDK 21.
        let mut cfg_default = plugin.create_default_config_for_root("/tmp/custom-jdk-shop", None);
        cfg_default.name = "Default JDK".into();
        cfg_default.jre_home = String::new();

        let mut cfg_manual_8 = plugin.create_default_config_for_root("/tmp/custom-jdk-shop", None);
        cfg_manual_8.name = "Manual JDK 8".into();
        cfg_manual_8.http_port = 8081;
        cfg_manual_8.admin_port = 8006;
        cfg_manual_8.jre_home = "/synthetic/jdk-8".into();

        let mut cfg_detected_21 = plugin.create_default_config_for_root("/tmp/custom-jdk-shop", None);
        cfg_detected_21.name = "Detected JDK 21".into();
        cfg_detected_21.http_port = 8082;
        cfg_detected_21.admin_port = 8007;
        cfg_detected_21.jre_home = "/synthetic/jdk-21".into();

        plugin.configs = vec![
            cfg_default.clone(),
            cfg_manual_8.clone(),
            cfg_detected_21.clone(),
        ];

        // Case 1: Host JDK 8 -> ALL configs stay on granted `java` program with no `--add-opens`, preserving `jreHome` in spec.
        let launch_cfgs = plugin.launch_configurations("/tmp/custom-jdk-shop");
        assert!(launch_cfgs.iter().all(|c| c.config.program == "java"));
        for target_cfg in [&cfg_default, &cfg_manual_8, &cfg_detected_21] {
            let safe_id = format!("cfg-{}", sanitize_config_id(&target_cfg.id));
            let lc = launch_cfgs
                .iter()
                .find(|c| c.config.id == safe_id)
                .expect("custom-JDK configuration must remain eligible for native launch_configurations");
            assert_eq!(lc.config.program, "java");
            assert!(
                !lc.config.args.iter().any(|a| a.starts_with("--add-opens=")),
                "host JDK 8 must not receive --add-opens on outer java command"
            );
            let spec_flag_pos = lc
                .config
                .args
                .iter()
                .position(|a| a == "--spec")
                .expect("--spec flag present");
            let spec_path = &lc.config.args[spec_flag_pos + 1];
            let spec_raw = host::fs::read_file(spec_path).expect("spec written to plugin dir");
            let spec_json: Value = serde_json::from_str(&spec_raw).expect("valid launch spec JSON");
            assert_eq!(
                spec_json.get("jreHome").and_then(Value::as_str),
                Some(target_cfg.jre_home.as_str())
            );
        }

        // Case 2: Failed/denied host `java -version` probe must NEVER silently assume JDK 9+.
        let mut fresh_plugin = SmartTomcatPlugin::default();
        fresh_plugin.activate(&ctx).unwrap();
        fresh_plugin.servers = plugin.servers.clone();
        fresh_plugin.configs = vec![cfg_manual_8.clone(), cfg_detected_21.clone()];
        mock.on_process("java", |args, _| {
            if args.iter().any(|a| a == "-version") {
                Err(Error::Failed("denied in probe".into()))
            } else {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "{}".to_owned(),
                    stderr: String::new(),
                })
            }
        });
        let failed_probe_cfgs = fresh_plugin.launch_configurations("/tmp/custom-jdk-shop");
        for target_cfg in [&cfg_manual_8, &cfg_detected_21] {
            let safe_id = format!("cfg-{}", sanitize_config_id(&target_cfg.id));
            let lc = failed_probe_cfgs
                .iter()
                .find(|c| c.config.id == safe_id)
                .expect("config must remain eligible on granted java program");
            assert_eq!(lc.config.program, "java");
            assert!(
                !lc.config.args.iter().any(|a| a.starts_with("--add-opens=")),
                "denied/failed probe must NOT silently assume Java 9+"
            );
        }

        // Case 3: Host JDK 21 -> outer granted `java` receives `--add-opens`, while manual JDK 8 keeps `jreHome = /synthetic/jdk-8` in spec.
        fresh_plugin.java_major = None;
        mock.on_process("java", |args, _| {
            if args.iter().any(|a| a == "-version") {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: String::new(),
                    stderr: "openjdk version \"21.0.5\" 2024-10-15\n".to_owned(),
                })
            } else {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "{}".to_owned(),
                    stderr: String::new(),
                })
            }
        });
        let host21_cfgs = fresh_plugin.launch_configurations("/tmp/custom-jdk-shop");
        for target_cfg in [&cfg_manual_8, &cfg_detected_21] {
            let safe_id = format!("cfg-{}", sanitize_config_id(&target_cfg.id));
            let lc = host21_cfgs
                .iter()
                .find(|c| c.config.id == safe_id)
                .expect("config present under host JDK 21");
            assert_eq!(lc.config.program, "java");
            assert!(lc.config.args.iter().any(|a| a.starts_with("--add-opens=")));
        }
    }

    #[test]
    fn mock_host_prepare_run_config_returns_authorized_java_patch_and_stop_command() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
            "build.read",
        ]);
        mock.set_project_root(Some("/tmp/run-type-web"));
        mock.add_file(
            "/tmp/run-type-web/pom.xml",
            "<project><groupId>com.example</groupId><artifactId>run-type-web</artifactId><packaging>war</packaging></project>",
        );
        mock.add_file(
            "/tmp/run-type-web/src/main/webapp/WEB-INF/web.xml",
            "<web-app/>",
        );

        mock.on_process("java", |args, _| {
            if args.iter().any(|a| a == "-version") {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: String::new(),
                    stderr: "openjdk version \"21.0.5\"\n".to_owned(),
                })
            } else {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "[]".to_owned(),
                    stderr: String::new(),
                })
            }
        });

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();

        plugin.servers.push(TomcatServer {
            id: "srv-10".into(),
            name: "Tomcat 10".into(),
            tomcat_home: "/opt/tomcat10".into(),
            version: "10.1.57".into(),
            major_version: 10,
            is_tomee: false,
            default_http_port: 8080,
            default_admin_port: 8005,
            is_default: true,
        });

        let snap = json!({
            "id": "plugin:ruyimg.smart-tomcat:tomcat-run:custom-1",
            "name": "Orders Tomcat",
            "kind": "plugin:ruyimg.smart-tomcat:tomcat-run",
            "typeId": "tomcat-run",
            "projectRoot": "/tmp/run-type-web",
            "params": {
                "serverId": "srv-10",
                "deploymentDir": "src/main/webapp",
                "modulePath": ".",
                "contextPath": "/orders",
                "httpPort": "9080",
                "adminPort": "9005",
                "jreHome": "/synthetic/jdk-17",
                "vmOptions": "-Xmx768m",
                "envVars": r#"{"SPRING_PROFILES_ACTIVE":"dev","PATH":"/custom/bin","LD_PRELOAD":"/tmp/x.so","JAVA_TOOL_OPTIONS":"-Xmx256m"}"#
            }
        });

        let reply = plugin
            .run_command("prepare-run-config", &mock.invocation(), Some(&snap.to_string()))
            .unwrap()
            .expect("prepare-run-config must return JSON patch");
        let patch: Value = serde_json::from_str(&reply).unwrap();

        assert_eq!(patch.get("command").and_then(Value::as_str), Some("java"));
        let adapter = patch
            .get("debugAdapter")
            .and_then(Value::as_str)
            .expect("debugAdapter must be present");
        assert_eq!(adapter, JAVA_DEBUG_ADAPTER_ID);
        // OpenIDEA's host jdwpLaunch checks JVM_ADAPTERS = ["java-debug", "kotlin-debug-adapter"],
        // not SDK language names such as "java".
        assert!(matches!(adapter, "java-debug" | "kotlin-debug-adapter"));

        let manifest = include_str!("../plugin.toml");
        assert!(manifest.contains("debugAdapter = \"java-debug\""));
        assert!(!manifest.contains("debugAdapter = \"java\"\n"));

        let args: Vec<&str> = patch
            .get("args")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(args.contains(&"-Xmx768m"));
        assert!(args.contains(&"--action"));
        assert!(args.contains(&"boot"));
        let spec_idx = args.iter().position(|a| *a == "--spec").unwrap();
        let spec_json: Value =
            serde_json::from_str(&host::fs::read_file(args[spec_idx + 1]).unwrap()).unwrap();
        assert_eq!(spec_json.get("jreHome").and_then(Value::as_str), Some("/synthetic/jdk-17"));
        assert_eq!(
            spec_json
                .get("childEnvOverrides")
                .and_then(|v| v.get("PATH"))
                .and_then(Value::as_str),
            Some("/custom/bin")
        );
        assert_eq!(
            spec_json
                .get("childEnvOverrides")
                .and_then(|v| v.get("JAVA_TOOL_OPTIONS"))
                .and_then(Value::as_str),
            Some("-Xmx256m")
        );

        let env_obj = patch.get("env").and_then(Value::as_object).unwrap();
        assert_eq!(
            env_obj.get("SPRING_PROFILES_ACTIVE").and_then(Value::as_str),
            Some("dev")
        );
        assert!(!env_obj.contains_key("PATH"));
        assert!(!env_obj.contains_key("LD_PRELOAD"));
        assert!(!env_obj.contains_key("JAVA_TOOL_OPTIONS"));

        let stop_cmd = patch.get("stopCommand").and_then(Value::as_str).unwrap();
        assert!(stop_cmd.starts_with("java -cp "));
        assert!(stop_cmd.contains("--action stop --admin-port 9005 --wait-port 9080 --catalina-base "));

        // Reject overlapping CATALINA_BASE == tomcatHome cleanly
        let mut bad_snap = snap.clone();
        bad_snap["params"]["catalinaBase"] = json!("/opt/tomcat10");
        let bad_res = plugin.run_command(
            "prepare-run-config",
            &mock.invocation(),
            Some(&bad_snap.to_string()),
        );
        assert!(matches!(bad_res, Err(Error::Invalid(_))));
    }

    #[test]
    fn mock_host_tomcat_run_view_rpc_and_settings_refresh() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/jdk-refresh"));
        mock.add_file("/tmp/jdk-refresh/pom.xml", "<project/>");

        let jdks_v1 = r#"[{"name":"Liberica 21.0.12","home":"/jdk/21","version":"21.0.12","majorVersion":21,"vendor":"Liberica","source":"project-auto","isProjectDefault":true}]"#;
        mock.on_process("java", move |args, _| {
            if args.windows(2).any(|w| w == ["--action", "detect-jdks"]) {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: jdks_v1.to_owned(),
                    stderr: String::new(),
                })
            } else {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "[]".to_owned(),
                    stderr: String::new(),
                })
            }
        });

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();

        plugin
            .handle(
                "tomcat-run",
                ViewEvent::Message(json!({ "op": "ready" }).to_string()),
                &mock.invocation(),
            )
            .unwrap();
        assert_eq!(plugin.detected_jdks.len(), 1);
        assert_eq!(plugin.detected_jdks[0].source, "project-auto");

        let jdks_v2 = r#"[{"name":"Temurin 17.0.10","home":"/jdk/17","version":"17.0.10","majorVersion":17,"vendor":"Temurin","source":"project","isProjectDefault":true}]"#;
        mock.on_process("java", move |args, _| {
            if args.windows(2).any(|w| w == ["--action", "detect-jdks"]) {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: jdks_v2.to_owned(),
                    stderr: String::new(),
                })
            } else {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "[]".to_owned(),
                    stderr: String::new(),
                })
            }
        });

        plugin.handle_events(
            &[Event::Other {
                kind: "settings-changed".to_owned(),
                data: "{}".to_owned(),
            }],
            &mock.invocation(),
        );
        assert_eq!(plugin.detected_jdks.len(), 1);
        assert_eq!(plugin.detected_jdks[0].home, "/jdk/17");
        assert_eq!(plugin.detected_jdks[0].source, "project");
    }

    #[test]
    fn mock_host_api21_debug_log_files_run_anything_and_project_closed() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
            "build.read",
            "run.control",
        ]);
        mock.set_project_root(Some("/tmp/api21-app"));
        mock.add_file(
            "/tmp/api21-app/pom.xml",
            "<project><groupId>com.example</groupId><artifactId>api21-app</artifactId><packaging>war</packaging></project>",
        );
        mock.add_file(
            "/tmp/api21-app/src/main/webapp/WEB-INF/web.xml",
            "<web-app/>",
        );
        mock.on_process("java", |args, _| {
            if args.iter().any(|a| a == "-version") {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: String::new(),
                    stderr: "openjdk version \"21.0.5\"\n".to_owned(),
                })
            } else {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "[]".to_owned(),
                    stderr: String::new(),
                })
            }
        });

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();
        plugin.servers.push(TomcatServer {
            id: "srv-10".into(),
            name: "Tomcat 10".into(),
            tomcat_home: "/opt/tomcat10".into(),
            version: "10.1.57".into(),
            major_version: 10,
            is_tomee: false,
            default_http_port: 8080,
            default_admin_port: 8005,
            is_default: true,
        });

        // 1. prepare-run-config in debug mode with project-local catalinaBase emits javaDebug (without fixed port) & logFiles
        let dbg_snap = json!({
            "id": "plugin:ruyimg.smart-tomcat:tomcat-run:dbg-1",
            "name": "Debug Tomcat",
            "kind": "plugin:ruyimg.smart-tomcat:tomcat-run",
            "typeId": "tomcat-run",
            "projectRoot": "/tmp/api21-app",
            "mode": "debug",
            "params": {
                "serverId": "srv-10",
                "deploymentDir": "src/main/webapp",
                "modulePath": ".",
                "contextPath": "/dbg",
                "httpPort": "8080",
                "adminPort": "8005",
                "catalinaBase": "/tmp/api21-app/.smart-tomcat-base",
                "jreHome": "/synthetic/jdk-21"
            }
        });
        let reply = plugin
            .run_command("prepare-run-config", &mock.invocation(), Some(&dbg_snap.to_string()))
            .unwrap()
            .unwrap();
        let patch: Value = serde_json::from_str(&reply).unwrap();
        let java_debug = patch.get("javaDebug").expect("javaDebug present in debug mode");
        assert_eq!(java_debug.get("host").and_then(Value::as_str), Some("127.0.0.1"));
        assert!(java_debug.get("port").is_none());
        let log_files = patch.get("logFiles").and_then(Value::as_array).expect("logFiles present inside project root");
        assert!(!log_files.is_empty());

        let args: Vec<&str> = patch
            .get("args")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let spec_idx = args.iter().position(|a| *a == "--spec").unwrap();
        let spec_json: Value =
            serde_json::from_str(&host::fs::read_file(args[spec_idx + 1]).unwrap()).unwrap();
        assert_eq!(spec_json.get("debugChild").and_then(Value::as_bool), Some(true));

        // 2. prepare-run-config with external catalinaBase omits logFiles (outside project_root)
        let mut ext_snap = dbg_snap.clone();
        ext_snap["params"]["catalinaBase"] = json!("/tmp/outside-catalina-base");
        let ext_reply = plugin
            .run_command("prepare-run-config", &mock.invocation(), Some(&ext_snap.to_string()))
            .unwrap()
            .unwrap();
        let ext_patch: Value = serde_json::from_str(&ext_reply).unwrap();
        assert!(ext_patch.get("logFiles").is_none());

        // 3. run-started + runConsole.toolbar JSON target resolution
        let mut app_cfg = plugin.create_default_config_for_root("/tmp/api21-app", None);
        app_cfg.id = "cfg-1".into();
        app_cfg.name = "App".into();
        app_cfg.server_id = "srv-10".into();
        plugin.configs.push(app_cfg);
        plugin.handle_events(
            &[Event::Other {
                kind: "run-started".to_owned(),
                data: json!({
                    "id": "run-42",
                    "config": "cfg-cfg-1",
                    "debug": true
                })
                .to_string(),
            }],
            &mock.invocation(),
        );
        assert_eq!(plugin.sessions.len(), 1);
        assert_eq!(plugin.sessions[0].operation_id, "run-42");
        assert!(plugin.sessions[0].debug);
        let resolved = plugin
            .resolve_target_config_id(
                Some(r#"{"id":"run-42","configId":"cfg-cfg-1","running":true}"#),
                &mock.invocation(),
                false,
            )
            .unwrap();
        assert_eq!(resolved, "cfg-1");

        // 4. RunAnything suggestions + ProjectClosed cleanup
        let suggestions = plugin.suggest("/tmp/api21-app", "tomcat", "tomcat run");
        assert!(suggestions.iter().any(|item| item.line.as_deref() == Some("tomcat run App")));

        plugin.handle_events(
            &[Event::ProjectClosed("/tmp/api21-app".to_owned())],
            &mock.invocation(),
        );
        assert!(!plugin.scans.contains_key("/tmp/api21-app"));
        assert!(plugin.detected_jdks.is_empty());
        assert!(plugin.sessions.is_empty());

        // 5. Default allowLinking / cacheMaxSize settings & disableRunConfigurationProducer toggle
        mock.set_setting("defaultAllowLinking", "true");
        mock.set_setting("defaultCacheMaxSize", "51200");
        let cfg_with_defaults = plugin.create_default_config_for_root("/tmp/api21-app", None);
        assert!(cfg_with_defaults.allow_linking);
        assert_eq!(cfg_with_defaults.cache_max_size, 51200);

        let web_xml_doc = LangDoc {
            path: "/tmp/api21-app/src/main/webapp/WEB-INF/web.xml".into(),
            language: "xml".into(),
            version: 1,
            text: "<web-app version=\"5.0\"></web-app>".into(),
        };
        assert_eq!(plugin.gutter_actions(&web_xml_doc).len(), 2);
        mock.set_setting("disableRunConfigurationProducer", "true");
        assert!(plugin.gutter_actions(&web_xml_doc).is_empty());
    }

    #[test]
    fn lazy_jdk_invalidation_skips_subprocess_when_no_webview_active() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/lazy-jdk"));
        mock.add_file("/tmp/lazy-jdk/pom.xml", "<project/>");

        let detect_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let detect_calls_clone = std::sync::Arc::clone(&detect_calls);
        mock.on_process("java", move |args, _| {
            if args.windows(2).any(|w| w == ["--action", "detect-jdks"]) {
                detect_calls_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Ok(ProcessOutput {
                status: Some(0),
                stdout: "[]".to_owned(),
                stderr: String::new(),
            })
        });

        let mut plugin = SmartTomcatPlugin::default();
        plugin.jdks_loaded_root = Some("/tmp/lazy-jdk".to_owned());
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();

        plugin.handle_events(
            &[
                Event::Other {
                    kind: "settings-changed".to_owned(),
                    data: "{}".to_owned(),
                },
                Event::FilesChanged(openidea_plugin::FilesChanged {
                    project: Some("/tmp/lazy-jdk".to_owned()),
                    generation: None,
                    created: vec![],
                    modified: vec!["/tmp/lazy-jdk/.java-version".to_owned()],
                    removed: vec![],
                }),
            ],
            &mock.invocation(),
        );

        assert_eq!(detect_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(plugin.jdks_loaded_root.is_none());
    }

    #[test]
    fn non_jdk_settings_change_skips_jdk_redetect_even_with_active_view() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/non-jdk-setting"));
        mock.add_file("/tmp/non-jdk-setting/pom.xml", "<project/>");

        let detect_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let detect_calls_clone = std::sync::Arc::clone(&detect_calls);
        mock.on_process("java", move |args, _| {
            if args.windows(2).any(|w| w == ["--action", "detect-jdks"]) {
                detect_calls_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            Ok(ProcessOutput {
                status: Some(0),
                stdout: r#"[{"name":"Temurin 21","home":"/jdk/21","version":"21","majorVersion":21,"vendor":"Temurin","source":"openidea","isProjectDefault":true}]"#.to_owned(),
                stderr: String::new(),
            })
        });

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();

        plugin
            .handle(
                "tomcat-run",
                ViewEvent::Message(json!({ "op": "ready" }).to_string()),
                &mock.invocation(),
            )
            .unwrap();
        assert_eq!(detect_calls.load(std::sync::atomic::Ordering::SeqCst), 1);

        plugin.handle_events(
            &[Event::Other {
                kind: "settings-changed".to_owned(),
                data: r#"{"keys":["defaultHttpPort","consoleHighlighting"]}"#.to_owned(),
            }],
            &mock.invocation(),
        );
        assert_eq!(detect_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            plugin.jdks_loaded_root.as_deref(),
            Some("/tmp/non-jdk-setting")
        );
    }

    #[test]
    fn tomcat_run_receives_lightweight_snapshot_without_previews() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/light-snap"));
        mock.on_process("java", |_, _| {
            Ok(ProcessOutput {
                status: Some(0),
                stdout: "[]".to_owned(),
                stderr: String::new(),
            })
        });

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();
        let _ = plugin.create_default_config_for_root("/tmp/light-snap", None);

        let snap_run = plugin.build_snapshot_json("/tmp/light-snap", false);
        assert_eq!(
            snap_run.get("previews").and_then(Value::as_object).map(|m| m.len()),
            Some(0)
        );
        let snap_panel = plugin.build_snapshot_json("/tmp/light-snap", true);
        assert_eq!(
            snap_panel.get("previews").and_then(Value::as_object).map(|m| m.len()),
            Some(1)
        );
    }

    #[test]
    fn prepare_run_config_safe_env_uses_single_jvm() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/single-jvm-env"));
        mock.on_process("java", |args, _| {
            if args.iter().any(|a| a == "-version") {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: String::new(),
                    stderr: "openjdk version \"21.0.5\"\n".to_owned(),
                })
            } else {
                Ok(ProcessOutput {
                    status: Some(0),
                    stdout: "[]".to_owned(),
                    stderr: String::new(),
                })
            }
        });

        let mut plugin = SmartTomcatPlugin::default();
        let ctx = mock.context("ruyimg.smart-tomcat");
        plugin.activate(&ctx).unwrap();
        plugin.servers.push(TomcatServer {
            id: "srv-10".into(),
            name: "Tomcat 10".into(),
            tomcat_home: "/opt/tomcat10".into(),
            version: "10.1.57".into(),
            major_version: 10,
            is_tomee: false,
            default_http_port: 8080,
            default_admin_port: 8005,
            is_default: true,
        });

        let snap = json!({
            "id": "plugin:ruyimg.smart-tomcat:tomcat-run:env-1",
            "name": "Env Run",
            "kind": "plugin:ruyimg.smart-tomcat:tomcat-run",
            "typeId": "tomcat-run",
            "projectRoot": "/tmp/single-jvm-env",
            "mode": "debug",
            "params": {
                "serverId": "srv-10",
                "deploymentDir": "src/main/webapp",
                "modulePath": ".",
                "contextPath": "/",
                "httpPort": "8080",
                "adminPort": "8005",
                "passParentEnvs": "true",
                "envVars": r#"{"SPRING_PROFILES_ACTIVE":"dev"}"#
            }
        });
        let reply = plugin
            .run_command("prepare-run-config", &mock.invocation(), Some(&snap.to_string()))
            .unwrap()
            .unwrap();
        let patch: Value = serde_json::from_str(&reply).unwrap();
        assert!(patch.get("javaDebug").is_none());
        assert_eq!(
            patch.get("env").and_then(|e| e.get("SPRING_PROFILES_ACTIVE")).and_then(Value::as_str),
            Some("dev")
        );

        let args: Vec<&str> = patch
            .get("args")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let spec_idx = args.iter().position(|a| *a == "--spec").unwrap();
        let spec_json: Value =
            serde_json::from_str(&host::fs::read_file(args[spec_idx + 1]).unwrap()).unwrap();
        assert_eq!(spec_json.get("applyEnvInChild").and_then(Value::as_bool), Some(false));
        assert_eq!(spec_json.get("debugChild").and_then(Value::as_bool), Some(false));
    }

    #[test]
    fn api_0158_console_links_and_view_badge_work() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.on_own_command("open-browser", |_| Ok(None));
        let mut plugin = SmartTomcatPlugin::default();
        plugin.activate(&mock.context("ruyimg.smart-tomcat")).unwrap();
        assert!(!mock.console_links().is_empty());

        let opened = plugin
            .run_command(
                "open-browser",
                &mock.invocation(),
                Some(r#"{"text":"http://localhost:8080/demo","line":"http://localhost:8080/demo"}"#),
            )
            .unwrap();
        assert_eq!(opened.as_deref(), Some("http://localhost:8080/demo"));
    }

    #[test]
    fn api_123_build_synced_redefined_and_preflight_validation() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        let mut plugin = SmartTomcatPlugin::default();
        plugin.activate(&mock.context("ruyimg.smart-tomcat")).unwrap();
        assert!(mock.subscriptions().contains(&EventKind::BuildSynced));
        assert!(mock.subscriptions().contains(&EventKind::JavaClassesRedefined));

        let cfg: SmartTomcatConfig = serde_json::from_value(json!({
            "id": "bad-port-cfg",
            "name": "BadPort",
            "httpPort": 0
        }))
        .unwrap();
        plugin.configs.push(cfg);
        let err = plugin.launch_config("bad-port-cfg", false, &mock.invocation());
        assert!(matches!(err, Err(Error::Invalid(_))));

        plugin.handle_events(
            &[
                Event::Other { kind: "build-synced".into(), data: "{}".into() },
                Event::Other {
                    kind: "java-classes-redefined".into(),
                    data: r#"{"classes":["com.example.DemoServlet"]}"#.into(),
                },
            ],
            &mock.invocation(),
        );
    }

    #[test]
    fn api_124_refreshes_dynamic_run_configurations_on_persist_and_build_sync() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/smart-tomcat-demo"));
        let mut plugin = SmartTomcatPlugin::default();
        plugin.activate(&mock.context("ruyimg.smart-tomcat")).unwrap();
        assert!(mock.refreshed_run_configurations().is_empty());

        plugin.persist_servers();
        plugin.persist_configs();
        assert_eq!(mock.refreshed_run_configurations().len(), 2);

        // Failed build sync should not trigger a configuration refresh.
        plugin.handle_events(
            &[Event::Other { kind: "build-synced".into(), data: r#"{"ok":false}"#.into() }],
            &mock.invocation(),
        );
        assert_eq!(mock.refreshed_run_configurations().len(), 2);

        // Successful build sync refreshes the target project's dynamic run configurations.
        plugin.handle_events(
            &[Event::Other { kind: "build-synced".into(), data: r#"{"ok":true}"#.into() }],
            &mock.invocation(),
        );
        assert_eq!(
            mock.refreshed_run_configurations(),
            vec![None, None, Some("/tmp/smart-tomcat-demo".to_owned())]
        );
    }

    #[test]
    fn api_124_gutter_live_session_pick_at_and_project_generator() {
        let manifest = include_str!("../plugin.toml");
        let gen_toml = include_str!("../generators/smart-tomcat-webapp.toml");
        assert!(manifest.contains("path = \"generators/smart-tomcat-webapp.toml\""));
        assert!(gen_toml.contains("id = \"smart-tomcat-webapp\""));
        assert!(gen_toml.contains("icon = \"icons/tomcat.svg\""));

        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/st-gutter"));
        let web_xml = "/tmp/st-gutter/src/main/webapp/WEB-INF/web.xml";
        let web_xml_src = "<web-app version=\"6.0\">\n</web-app>\n";
        mock.add_file(web_xml, web_xml_src);
        mock.open_editor(web_xml, "xml", web_xml_src, &[(0, 0, 0, 0)]);

        let mut plugin = SmartTomcatPlugin::default();
        plugin.activate(&mock.context("ruyimg.smart-tomcat")).unwrap();

        let mut cfg1 = plugin.create_default_config_for_root("/tmp/st-gutter", Some(web_xml));
        cfg1.id = "cfg-1".into();
        cfg1.name = "App 8080".into();
        cfg1.http_port = 8080;
        let mut cfg2 = cfg1.clone();
        cfg2.id = "cfg-2".into();
        cfg2.name = "App 9090".into();
        cfg2.http_port = 9090;
        plugin.configs = vec![cfg1.clone(), cfg2.clone()];

        // Active running session adds restart-config and stop-config gutter actions.
        plugin.sessions.push(RunningSession {
            operation_id: "op-1".into(),
            config_id: "cfg-1".into(),
            config_name: "App 8080".into(),
            project_root: "/tmp/st-gutter".into(),
            http_port: 8080,
            admin_port: 8005,
            ssl_enabled: false,
            ssl_port: 8443,
            context_path: "/".into(),
            debug: false,
            url: "http://localhost:8080/".into(),
        });

        let gutter = plugin.gutter_actions(&LangDoc {
            path: web_xml.into(),
            language: "xml".into(),
            version: 1,
            text: web_xml_src.into(),
        });
        assert!(gutter.iter().any(|a| a.command == "restart-config" && a.argument.as_deref() == Some("cfg-1")));
        assert!(gutter.iter().any(|a| a.command == "stop-config" && a.argument.as_deref() == Some("cfg-1")));

        // Multiple matching configs trigger pick_at anchored on the gutter line and cancel cleanly on None.
        mock.answer_next_prompt(None);
        let arg = gutter.iter().find(|a| a.command == "quick-run-here").unwrap().argument.clone();
        let res = plugin.run_command("quick-run-here", &mock.invocation(), arg.as_deref()).unwrap();
        assert!(res.is_none());
        assert_eq!(mock.pick_at_calls().len(), 1);
        assert_eq!(mock.pick_at_calls()[0].path, web_xml);
        assert_eq!(mock.pick_at_calls()[0].line, 0);
    }

    #[test]
    fn quick_here_and_gutter_session_respect_module_and_root_boundaries() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/app"));
        mock.add_file(
            "/tmp/app/mod-a/src/main/webapp/WEB-INF/web.xml",
            "<web-app/>",
        );
        mock.add_file(
            "/tmp/app/mod-b/src/main/webapp/WEB-INF/web.xml",
            "<web-app/>",
        );
        mock.add_file("/tmp/app2/src/main/webapp/WEB-INF/web.xml", "<web-app/>");

        let mut plugin = SmartTomcatPlugin::default();
        plugin.activate(&mock.context("ruyimg.smart-tomcat")).unwrap();
        let inv = mock.invocation();
        plugin.ensure_scanned(Some(&inv), true);

        let cfg_a = plugin.create_default_config_for_root(
            "/tmp/app",
            Some("/tmp/app/mod-a/src/main/webapp/WEB-INF/web.xml"),
        );
        plugin.configs = vec![cfg_a.clone()];
        plugin.sessions.push(RunningSession {
            operation_id: "op-a".into(),
            config_id: cfg_a.id.clone(),
            config_name: cfg_a.name.clone(),
            project_root: "/tmp/app".into(),
            http_port: cfg_a.http_port,
            admin_port: cfg_a.admin_port,
            ssl_enabled: false,
            ssl_port: cfg_a.ssl_port,
            context_path: cfg_a.context_path.clone(),
            debug: false,
            url: "http://localhost:8080/".into(),
        });

        // `/tmp/app2/...` must NOT match a running session from `/tmp/app`.
        assert!(plugin
            .active_gutter_session_for_path("/tmp/app2/src/main/webapp/WEB-INF/web.xml")
            .is_none());
        // Module B must NOT inherit Module A's running gutter session.
        assert!(plugin
            .active_gutter_session_for_path("/tmp/app/mod-b/src/main/webapp/WEB-INF/web.xml")
            .is_none());

        // `create-config-here` on Module B must create a new config for Module B instead of reusing Module A.
        plugin
            .run_command(
                "create-config-here",
                &inv,
                Some("/tmp/app/mod-b/src/main/webapp/WEB-INF/web.xml"),
            )
            .unwrap();
        assert_eq!(plugin.configs.len(), 2);
        assert!(plugin
            .configs
            .iter()
            .any(|c| c.deployment_dir.contains("mod-b")));
    }

    #[test]
    fn call_budget_guard_prevents_expensive_commands_and_yields_scans() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/budget-app"));
        mock.add_file(
            "/tmp/budget-app/pom.xml",
            "<project><artifactId>demo</artifactId><packaging>war</packaging></project>",
        );
        mock.add_file("/tmp/budget-app/src/main/webapp/WEB-INF/web.xml", "<web-app/>");

        let java_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let java_calls_clone = std::sync::Arc::clone(&java_calls);
        mock.on_process("java", move |_, _| {
            java_calls_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(ProcessOutput {
                status: Some(0),
                stdout: "{}".into(),
                stderr: String::new(),
            })
        });

        // Exhaust call budget via answer_ms smaller than threshold while interrupt_ms is high.
        mock.set_call_budget(Some(50), 5000);

        let err = probe_server("/opt/tomcat10", None).unwrap_err();
        assert!(err.to_string().contains("Insufficient call budget"));

        let mut plugin = SmartTomcatPlugin::default();
        plugin.activate(&mock.context("ruyimg.smart-tomcat")).unwrap();
        plugin.servers.push(TomcatServer {
            id: "srv-1".into(),
            name: "Tomcat 10".into(),
            tomcat_home: "/opt/tomcat10".into(),
            version: "10.1.0".into(),
            major_version: 10,
            is_tomee: false,
            default_http_port: 8080,
            default_admin_port: 8005,
            is_default: true,
        });
        let cfg = plugin.create_default_config_for_root("/tmp/budget-app", None);
        let inv = mock.invocation();

        // Low budget blocks launch_config, prepare-run-config, and build-module before spawning java.
        let launch_err = plugin.launch_config(&cfg.id, false, &inv).unwrap_err();
        assert!(launch_err.to_string().contains("Insufficient call budget"));

        let prep_err = plugin
            .run_command("prepare-run-config", &inv, Some("{}"))
            .unwrap_err();
        assert!(prep_err.to_string().contains("Insufficient call budget"));

        let build_err = plugin
            .run_command("build-module", &inv, Some(&cfg.id))
            .unwrap_err();
        assert!(build_err.to_string().contains("Insufficient call budget"));

        // Multi-module scan yields cleanly with empty webapps when budget is below MIN_SCAN_BUDGET_MS.
        let proj = inv.project().unwrap();
        let scan = scan_project_webapps(&proj, true);
        assert!(scan.webapps.is_empty());
        assert_eq!(java_calls.load(std::sync::atomic::Ordering::SeqCst), 0);

        // Restoring budget allows scanning to succeed normally.
        mock.set_call_budget(None, 5000);
        let full_scan = scan_project_webapps(&proj, true);
        assert_eq!(full_scan.webapps.len(), 1);
    }

    #[test]
    fn detached_task_lifecycle_fallback_and_task_cancelled_event() {
        let mock = MockHost::install().with_capabilities(&[
            "project.read",
            "storage",
            "events",
            "process:java",
        ]);
        mock.set_project_root(Some("/tmp/task-app"));
        mock.on_process("java", |_, _| {
            Ok(ProcessOutput {
                status: Some(0),
                stdout: String::new(),
                stderr: "openjdk version \"21.0.2\" 2024-01-16\n".into(),
            })
        });

        let mut plugin = SmartTomcatPlugin::default();
        plugin.activate(&mock.context("ruyimg.smart-tomcat")).unwrap();
        let inv = mock.invocation();

        // 1. Synchronous prepare-run-config uses call-scoped begin_task (60s budget) and drops on return.
        let prep_fail = plugin.run_command("prepare-run-config", &inv, Some(r#"{"id":"cfg-fail","name":"FailApp"}"#));
        assert!(prep_fail.is_err());
        assert!(plugin.active_tasks.is_empty());
        assert!(mock.tasks().iter().all(|t| t.ended && t.detached_id.is_none()));

        // 2. Successful prepare-run-config also uses call-scoped begin_task (not detached) and ends on return.
        plugin.servers.push(TomcatServer {
            id: "srv-1".into(),
            name: "Tomcat 10".into(),
            tomcat_home: "/opt/tomcat10".into(),
            version: "10.1.0".into(),
            major_version: 10,
            is_tomee: false,
            default_http_port: 8080,
            default_admin_port: 8005,
            is_default: true,
        });
        let cfg = plugin.create_default_config_for_root("/tmp/task-app", None);
        let prep_ok = plugin
            .run_command(
                "prepare-run-config",
                &inv,
                Some(&json!({ "id": cfg.id, "name": cfg.name }).to_string()),
            )
            .unwrap();
        assert!(prep_ok.is_some());
        assert!(plugin.active_tasks.is_empty());
        assert!(mock.tasks().iter().any(|t| t.title.contains(&cfg.name) && t.detached_id.is_none() && t.ended));

        // 3. Cross-call startup task stays open until run-started drops it.
        let startup_id = SmartTomcatPlugin::make_task_id("startup", &cfg.id);
        let fallback = plugin.begin_tracked_task(
            &startup_id,
            "Starting Tomcat",
            Some(cfg.id.clone()),
            "/tmp/task-app".into(),
        );
        assert!(fallback.is_none());
        assert!(plugin.active_tasks.contains_key(&startup_id));
        assert!(mock.tasks().iter().any(|t| t.detached_id.as_deref() == Some(startup_id.as_str()) && !t.ended));

        let started_event = Event::Other {
            kind: "run-started".into(),
            data: json!({
                "id": "op-1",
                "config": format!("plugin:ruyimg.smart-tomcat:tomcat-run:cfg-{}", sanitize_config_id(&cfg.id)),
                "debug": false
            })
            .to_string(),
        };
        plugin.handle_events(&[started_event], &inv);
        assert!(!plugin.active_tasks.contains_key(&startup_id));
        assert!(mock.tasks().iter().all(|t| t.ended));

        // 4. task-cancelled event drops the tracked startup task and clears the running session.
        let fallback = plugin.begin_tracked_task(
            &startup_id,
            "Starting Tomcat",
            Some(cfg.id.clone()),
            "/tmp/task-app".into(),
        );
        assert!(fallback.is_none());
        plugin.bind_tracked_task_operation(&startup_id, "op-1".into());
        assert_eq!(plugin.sessions.len(), 1);

        let cancel_event = Event::Other {
            kind: "task-cancelled".into(),
            data: json!(startup_id).to_string(),
        };
        plugin.handle_events(&[cancel_event], &inv);
        assert!(!plugin.active_tasks.contains_key(&startup_id));
        assert!(plugin.sessions.is_empty());
        assert!(mock.tasks().iter().all(|t| t.ended));

        // 5. ProjectClosed drops any remaining detached tasks for that project.
        let proj_task_id = "startup-proj-close";
        assert!(plugin
            .begin_tracked_task(proj_task_id, "Starting Tomcat", None, "/tmp/task-app".into())
            .is_none());
        assert!(plugin.active_tasks.contains_key(proj_task_id));
        plugin.handle_events(&[Event::ProjectClosed("/tmp/task-app".into())], &inv);
        assert!(!plugin.active_tasks.contains_key(proj_task_id));
        assert!(mock.tasks().iter().all(|t| t.ended));

        // 6. Detached task limit (4) falls back cleanly to host::begin_task without storing in active_tasks.
        let h1 = host::begin_detached_task("ext-1", "Ext 1").unwrap();
        let h2 = host::begin_detached_task("ext-2", "Ext 2").unwrap();
        let h3 = host::begin_detached_task("ext-3", "Ext 3").unwrap();
        let h4 = host::begin_detached_task("ext-4", "Ext 4").unwrap();
        let fallback_handle = plugin.begin_tracked_task(
            "startup-overflow",
            "Starting Overflow",
            Some(cfg.id.clone()),
            "/tmp/task-app".into(),
        );
        assert!(fallback_handle.is_some());
        assert!(!plugin.active_tasks.contains_key("startup-overflow"));
        drop(fallback_handle);
        drop((h1, h2, h3, h4));
        assert!(mock.tasks().iter().all(|t| t.ended));
    }
}
