use crate::launcher::effective_catalina_base;
use crate::model::{
    DetectedWebapp, LaunchSpec, PreviewResult, RunningSession, SmartTomcatConfig, TomcatServer,
    build_app_url, context_xml_filename,
};
use crate::xml_gen::{generate_context_xml_preview, summarize_server_xml_ports};
use openidea_plugin::details::{Pane, Tab};
use openidea_plugin::views::{Body, Button, TreeItem, View};
use openidea_plugin::{StatusItem, StatusMenuEntry};
use std::collections::BTreeMap;

pub fn render_services_view(
    configs: &[SmartTomcatConfig],
    servers: &[TomcatServer],
    sessions: &[RunningSession],
    detected: &[DetectedWebapp],
    zh: bool,
) -> View {
    let mut items = Vec::new();

    if configs.is_empty() && detected.is_empty() {
        return View::message(if zh {
            "当前项目尚未配置 SmartTomcat。点击“打开面板”或右键 WEB-INF/web.xml 创建运行配置。"
        } else {
            "No SmartTomcat configurations yet. Open the SmartTomcat panel or right-click WEB-INF/web.xml to create one."
        })
        .button(Button::new("open-panel", if zh { "打开面板" } else { "Open Panel" }).icon("settings"))
        .button(Button::new("new-config", if zh { "新建配置" } else { "New Config" }).icon("add"))
        .button(Button::new("refresh", if zh { "刷新" } else { "Refresh" }).icon("refresh"));
    }

    let servers_by_id: BTreeMap<&str, &TomcatServer> =
        servers.iter().map(|s| (s.id.as_str(), s)).collect();

    if !configs.is_empty() {
        items.push(
            TreeItem::new("group:configs", if zh { "运行配置" } else { "Configurations" })
                .icon("folder")
                .detail(&configs.len().to_string())
                .expandable(true),
        );
        for cfg in configs {
            let session = sessions.iter().find(|s| s.config_id == cfg.id);
            let server_name = servers_by_id
                .get(cfg.server_id.as_str())
                .map(|s| s.name.as_str())
                .unwrap_or(if zh { "未选择服务器" } else { "No server" });
            let port = if cfg.ssl_enabled {
                cfg.ssl_port
            } else {
                cfg.http_port
            };
            let status_badge = match session {
                Some(s) if s.debug => "DEBUG",
                Some(_) => "RUNNING",
                None => "STOPPED",
            };
            let icon = if session.is_some() { "run" } else { "server" };
            let detail = format!("{status_badge} · :{port}{} · {server_name}", cfg.context_path);
            items.push(
                TreeItem::new(&format!("config:{}", cfg.id), &cfg.name)
                    .parent("group:configs")
                    .icon(icon)
                    .detail(&detail),
            );
        }
    }

    if !servers.is_empty() {
        items.push(
            TreeItem::new("group:servers", if zh { "Tomcat 服务器" } else { "Tomcat Servers" })
                .icon("server")
                .detail(&servers.len().to_string())
                .expandable(true),
        );
        for srv in servers {
            let kind = if srv.is_tomee { "TomEE" } else { "Tomcat" };
            let badge = if srv.is_default {
                if zh { "默认" } else { "default" }
            } else {
                ""
            };
            let detail = if badge.is_empty() {
                format!("{kind} {} · {}", srv.version, srv.tomcat_home)
            } else {
                format!("{kind} {} · {badge} · {}", srv.version, srv.tomcat_home)
            };
            items.push(
                TreeItem::new(&format!("server:{}", srv.id), &srv.name)
                    .parent("group:servers")
                    .icon("server")
                    .detail(&detail),
            );
        }
    }

    if !detected.is_empty() {
        items.push(
            TreeItem::new("group:webapps", if zh { "探测到的 Web 应用" } else { "Detected Webapps" })
                .icon("globe")
                .detail(&detected.len().to_string())
                .expandable(false),
        );
        for w in detected {
            items.push(
                TreeItem::new(&format!("webapp:{}", w.deployment_dir), &w.module_name)
                    .parent("group:webapps")
                    .icon("globe")
                    .detail(&format!("{} ({})", w.suggested_context_path, w.deployment_dir)),
            );
        }
    }

    let status_line = if sessions.is_empty() {
        if zh {
            format!("{} 个配置 · {} 个服务器", configs.len(), servers.len())
        } else {
            format!("{} config(s) · {} server(s)", configs.len(), servers.len())
        }
    } else if zh {
        format!("{} 个正在运行", sessions.len())
    } else {
        format!("{} running", sessions.len())
    };

    View::new(Body::Tree(items))
        .button(Button::new("new-config", if zh { "新建配置" } else { "New Config" }).icon("add"))
        .button(Button::new("open-panel", if zh { "打开面板" } else { "Open Panel" }).icon("settings"))
        .button(Button::new("refresh", if zh { "刷新" } else { "Refresh" }).icon("refresh"))
        .status(&status_line)
}

pub fn render_service_details(
    key: &str,
    configs: &[SmartTomcatConfig],
    servers: &[TomcatServer],
    sessions: &[RunningSession],
    detected: &[DetectedWebapp],
    previews: &BTreeMap<String, PreviewResult>,
    logs_cache: &BTreeMap<String, String>,
    plugin_dir: &str,
    zh: bool,
) -> Vec<Tab> {
    if let Some(cfg_id) = key.strip_prefix("config:")
        && let Some(cfg) = configs.iter().find(|c| c.id == cfg_id)
    {
        let server = servers.iter().find(|s| s.id == cfg.server_id);
        let session = sessions.iter().find(|s| s.config_id == cfg.id);
        let catalina_base = effective_catalina_base(plugin_dir, cfg, &cfg.project_root);
        let url = build_app_url(cfg);

        let overview = format!(
            "Name: {}\nStatus: {}\nURL: {}\nServer: {}\nCATALINA_HOME: {}\nCATALINA_BASE: {}\nModule: {}\nDeployment Dir: {}\nContext Path: {}\nContext Descriptor: {}\nPorts: HTTP={}, Admin={}, SSL={}\nURI Encoding: {}\nReloadable: {}\nBefore Launch: {}\nVM Options: {}",
            cfg.name,
            match session {
                Some(s) if s.debug => "Running (Debug)",
                Some(_) => "Running",
                None => "Stopped",
            },
            url,
            server.map(|s| s.name.as_str()).unwrap_or("<not selected>"),
            server.map(|s| s.tomcat_home.as_str()).unwrap_or("<not selected>"),
            catalina_base,
            cfg.module_path,
            cfg.deployment_dir,
            cfg.context_path,
            context_xml_filename(&cfg.context_path),
            cfg.http_port,
            cfg.admin_port,
            if cfg.ssl_enabled {
                cfg.ssl_port.to_string()
            } else {
                "disabled".to_owned()
            },
            cfg.uri_encoding,
            cfg.reloadable,
            cfg.before_launch_build.as_str(),
            cfg.vm_options,
        );

        let preview = previews.get(&cfg.id);
        let context_xml_text = if let Some(p) = preview {
            format!(
                "// Target: conf/Catalina/localhost/{}\n\n{}\n\n// --- server.xml ports ---\n{}",
                p.context_file_name,
                p.context_xml,
                summarize_server_xml_ports(cfg),
            )
        } else {
            let dummy_spec = LaunchSpec {
                config_id: cfg.id.clone(),
                config_name: cfg.name.clone(),
                project_root: cfg.project_root.clone(),
                tomcat_home: server.map(|s| s.tomcat_home.clone()).unwrap_or_default(),
                major_version: server.map(|s| s.major_version).unwrap_or(9),
                catalina_base: catalina_base.clone(),
                deployment_dir: cfg.deployment_dir.clone(),
                module_path: cfg.module_path.clone(),
                context_path: cfg.context_path.clone(),
                http_port: cfg.http_port,
                admin_port: cfg.admin_port,
                ajp_enabled: cfg.ajp_enabled,
                ajp_port: cfg.ajp_port,
                ssl_port: cfg.ssl_port,
                ssl_enabled: cfg.ssl_enabled,
                ssl_keystore_path: cfg.ssl_keystore_path.clone(),
                ssl_keystore_pass: cfg.ssl_keystore_pass.clone(),
                uri_encoding: cfg.uri_encoding.clone(),
                vm_options_list: vec![],
                extra_classpath: cfg.extra_classpath.clone(),
                context_xml_path: cfg.context_xml_path.clone(),
                reloadable: cfg.reloadable,
                allow_linking: cfg.allow_linking,
                caching_allowed: cfg.caching_allowed,
                cache_max_size: cfg.cache_max_size,
                deploy_tomcat_apps: cfg.deploy_tomcat_apps,
                clean_work_dir: cfg.clean_work_dir,
                include_provided: cfg.include_provided,
                preserve_custom_conf: cfg.preserve_custom_conf,
                jre_home: cfg.jre_home.clone(),
                before_launch_build: cfg.before_launch_build.as_str().to_owned(),
                open_idea_data_dir: String::new(),
                dependencies: vec![],
                sibling_modules: vec![],
                env_vars: cfg.env_vars.clone(),
                pass_parent_envs: cfg.pass_parent_envs,
                apply_env_in_child: false,
                debug_child: false,
                open_browser: cfg.open_browser,
                app_url: url.clone(),
                child_env_overrides: BTreeMap::new(),
            };
            format!(
                "// Preview (open Preview tab or run to resolve full dependency JARs)\n{}\n\n{}",
                generate_context_xml_preview(&dummy_spec, &[], &[]),
                summarize_server_xml_ports(cfg),
            )
        };

        let classpath_text = if let Some(p) = preview {
            let mut lines = Vec::new();
            lines.push(format!("=== /WEB-INF/classes ({}) ===", p.classes_dirs.len()));
            for d in &p.classes_dirs {
                lines.push(format!("  {d}"));
            }
            lines.push(String::new());
            lines.push(format!("=== /WEB-INF/lib ({}) ===", p.jar_files.len()));
            for j in &p.jar_files {
                lines.push(format!("  {j}"));
            }
            if !p.missing_artifacts.is_empty() {
                lines.push(String::new());
                lines.push(format!("=== Missing ({}) ===", p.missing_artifacts.len()));
                for m in &p.missing_artifacts {
                    lines.push(format!("  {m}"));
                }
            }
            lines.join("\n")
        } else if zh {
            "暂无类路径缓存。请在 SmartTomcat 面板的“预览 / 类路径”页或启动一次后查看完整类路径。".to_owned()
        } else {
            "No cached classpath yet. Open the Preview tab in SmartTomcat or launch once to inspect all mounted classes and JARs.".to_owned()
        };

        let logs_text = logs_cache.get(&cfg.id).cloned().unwrap_or_else(|| {
            if zh {
                "暂无日志输出。启动服务器后可在“日志”标签页查看 catalina/localhost 日志。".to_owned()
            } else {
                "No logs captured yet. Start the server or open the Logs tab in the SmartTomcat panel.".to_owned()
            }
        });

        return vec![
            Tab::new("overview", if zh { "概览" } else { "Overview" }, Pane::Text(overview)),
            Tab::new("context", "Context XML", Pane::Text(context_xml_text)),
            Tab::new("classpath", if zh { "类路径" } else { "Classpath" }, Pane::Text(classpath_text)),
            Tab::new("logs", if zh { "日志" } else { "Logs" }, Pane::Text(logs_text)),
        ];
    }

    if let Some(srv_id) = key.strip_prefix("server:")
        && let Some(srv) = servers.iter().find(|s| s.id == srv_id)
    {
        let text = format!(
            "Name: {}\nType: {}\nVersion: {} (major {})\nCATALINA_HOME: {}\nDefault HTTP Port: {}\nDefault Admin Port: {}\nDefault Server: {}",
            srv.name,
            if srv.is_tomee { "Apache TomEE" } else { "Apache Tomcat" },
            srv.version,
            srv.major_version,
            srv.tomcat_home,
            srv.default_http_port,
            srv.default_admin_port,
            srv.is_default,
        );
        return vec![Tab::new("server", if zh { "服务器详情" } else { "Server Info" }, Pane::Text(text))];
    }

    if let Some(deploy_dir) = key.strip_prefix("webapp:")
        && let Some(w) = detected.iter().find(|d| d.deployment_dir == deploy_dir)
    {
        let text = format!(
            "Module: {}\nModule Path: {}\nDeployment Dir: {}\nSuggested Context Path: {}\nBuild Tool: {}\nPackaging: {}\nHas WEB-INF/web.xml: {}",
            w.module_name,
            w.module_path,
            w.deployment_dir,
            w.suggested_context_path,
            w.build_tool,
            w.packaging,
            w.has_web_xml,
        );
        return vec![Tab::new("webapp", if zh { "Web 应用详情" } else { "Webapp Info" }, Pane::Text(text))];
    }

    vec![Tab::new(
        "empty",
        if zh { "详情" } else { "Details" },
        Pane::Message(if zh {
            "请选择一个 SmartTomcat 配置、服务器或 Web 应用节点。"
        } else {
            "Select a SmartTomcat configuration, server, or webapp node."
        }.to_owned()),
    )]
}

pub fn build_status_bar(
    configs: &[SmartTomcatConfig],
    sessions: &[RunningSession],
    zh: bool,
) -> (StatusItem, Vec<StatusMenuEntry>) {
    let text = match sessions.len() {
        0 => "SmartTomcat".to_owned(),
        1 => {
            let s = &sessions[0];
            let port = if s.ssl_enabled { s.ssl_port } else { s.http_port };
            format!("Tomcat :{port}")
        }
        n => format!("Tomcat ({n})"),
    };
    let tooltip = if sessions.is_empty() {
        if zh {
            format!("SmartTomcat · {} 个配置", configs.len())
        } else {
            format!("SmartTomcat · {} configuration(s)", configs.len())
        }
    } else {
        sessions
            .iter()
            .map(|s| format!("{} ({})", s.config_name, s.url))
            .collect::<Vec<_>>()
            .join(" | ")
    };

    let item = StatusItem {
        text,
        tooltip: Some(tooltip),
        command: Some("open".to_owned()),
    };

    let mut menu = Vec::new();
    if !sessions.is_empty() {
        menu.push(StatusMenuEntry::Header(
            if zh { "正在运行" } else { "Running" }.to_owned(),
        ));
        for s in sessions {
            menu.push(
                StatusMenuEntry::action(
                    format!("{} — {}", if zh { "打开浏览器" } else { "Open Browser" }, s.config_name),
                    "open-browser",
                )
                .with_description(&s.url)
                .with_argument(&s.config_id),
            );
            menu.push(
                StatusMenuEntry::action(
                    format!("{} — {}", if zh { "停止" } else { "Stop" }, s.config_name),
                    "stop-config",
                )
                .with_argument(&s.config_id),
            );
        }
        menu.push(StatusMenuEntry::Separator);
    }

    if !configs.is_empty() {
        menu.push(StatusMenuEntry::Header(
            if zh { "配置" } else { "Configurations" }.to_owned(),
        ));
        for cfg in configs.iter().take(12) {
            let port = if cfg.ssl_enabled { cfg.ssl_port } else { cfg.http_port };
            menu.push(
                StatusMenuEntry::action(
                    format!("{} — {}", if zh { "运行" } else { "Run" }, cfg.name),
                    "run-config",
                )
                .with_description(&format!(":{port}{}", cfg.context_path))
                .with_argument(&cfg.id),
            );
            menu.push(
                StatusMenuEntry::action(
                    format!("{} — {}", if zh { "调试" } else { "Debug" }, cfg.name),
                    "debug-config",
                )
                .with_argument(&cfg.id),
            );
        }
        menu.push(StatusMenuEntry::Separator);
    }

    menu.push(StatusMenuEntry::action(
        if zh { "打开 SmartTomcat 面板" } else { "Open SmartTomcat Panel" },
        "open",
    ));
    menu.push(StatusMenuEntry::action(
        if zh { "新建运行配置" } else { "New Configuration" },
        "new-config",
    ));
    menu.push(StatusMenuEntry::action(
        if zh { "自动探测 Tomcat" } else { "Auto-Detect Tomcat" },
        "detect-servers",
    ));

    (item, menu)
}
