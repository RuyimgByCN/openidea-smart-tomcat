use crate::model::{LaunchSpec, SmartTomcatConfig};

pub fn escape_xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// Offline Rust preview of the generated Tomcat context.xml (used when Java launcher preview isn't run yet).
pub fn generate_context_xml_preview(
    spec: &LaunchSpec,
    classes_dirs: &[String],
    jar_files: &[String],
) -> String {
    let doc_base = escape_xml_attr(&spec.deployment_dir);
    let reload = if spec.reloadable { "true" } else { "false" };
    let caching = if spec.caching_allowed { "true" } else { "false" };
    let cache_max = if spec.cache_max_size > 0 {
        spec.cache_max_size
    } else {
        102400
    };
    let allow_linking_attr = if spec.allow_linking {
        r#" allowLinking="true""#
    } else {
        ""
    };

    if spec.major_version > 0 && spec.major_version <= 7 {
        let mut virtual_cp = Vec::new();
        virtual_cp.extend(classes_dirs.iter().cloned());
        virtual_cp.extend(jar_files.iter().cloned());
        let mut lines = Vec::new();
        lines.push(format!(
            r#"<Context docBase="{doc_base}" reloadable="{reload}"{allow_linking_attr}>"#
        ));
        if !virtual_cp.is_empty() {
            lines.push(format!(
                r#"  <Loader className="org.apache.catalina.loader.VirtualWebappLoader" virtualClasspath="{}" />"#,
                escape_xml_attr(&virtual_cp.join(";"))
            ));
        }
        let extra_attr = if classes_dirs.is_empty() {
            String::new()
        } else {
            let extra_paths: Vec<String> = classes_dirs
                .iter()
                .map(|d| format!("/WEB-INF/classes={d}"))
                .collect();
            format!(r#" extraResourcePaths="{}""#, escape_xml_attr(&extra_paths.join(",")))
        };
        lines.push(format!(
            r#"  <Resources className="org.apache.naming.resources.VirtualDirContext" cachingAllowed="{caching}" cacheMaxSize="{cache_max}"{extra_attr} />"#
        ));
        lines.push("</Context>".to_owned());
        return lines.join("\n");
    }

    let mut lines = Vec::new();
    lines.push(format!(
        r#"<Context docBase="{doc_base}" reloadable="{reload}">"#
    ));
    lines.push(format!(
        r#"  <Resources className="org.apache.catalina.webresources.StandardRoot" cachingAllowed="{caching}" cacheMaxSize="{cache_max}"{allow_linking_attr}>"#
    ));
    for dir in classes_dirs {
        lines.push(format!(
            r#"    <PreResources className="org.apache.catalina.webresources.DirResourceSet" base="{}" webAppMount="/WEB-INF/classes" />"#,
            escape_xml_attr(dir)
        ));
    }
    for jar in jar_files {
        let name = jar
            .rsplit(['/', '\\'])
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("lib.jar");
        lines.push(format!(
            r#"    <PostResources className="org.apache.catalina.webresources.FileResourceSet" base="{}" webAppMount="/WEB-INF/lib/{}" />"#,
            escape_xml_attr(jar),
            escape_xml_attr(name)
        ));
    }
    lines.push("  </Resources>".to_owned());
    lines.push("</Context>".to_owned());
    lines.join("\n")
}

pub fn summarize_server_xml_ports(cfg: &SmartTomcatConfig) -> String {
    let mut lines = vec![
        format!("Admin Shutdown Port: {} (command=\"SHUTDOWN\")", cfg.admin_port),
        format!(
            "HTTP Connector Port: {} (URIEncoding=\"{}\")",
            cfg.http_port,
            if cfg.uri_encoding.trim().is_empty() {
                "UTF-8"
            } else {
                cfg.uri_encoding.trim()
            }
        ),
    ];
    if cfg.ajp_enabled {
        lines.push(format!("AJP/1.3 Connector Port: {} (127.0.0.1)", cfg.ajp_port));
    }
    if cfg.ssl_enabled {
        let ks = if cfg.ssl_keystore_path.trim().is_empty() {
            "auto-generated dev PKCS12 keystore"
        } else {
            cfg.ssl_keystore_path.trim()
        };
        lines.push(format!("HTTPS Connector Port: {} (keystore: {})", cfg.ssl_port, ks));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sample_spec(major: u32) -> LaunchSpec {
        LaunchSpec {
            config_id: "demo".into(),
            config_name: "Demo".into(),
            project_root: "/proj".into(),
            tomcat_home: "/opt/tomcat".into(),
            major_version: major,
            catalina_base: "/tmp/base".into(),
            deployment_dir: "/proj/src/main/webapp".into(),
            module_path: ".".into(),
            context_path: "/demo".into(),
            http_port: 8080,
            admin_port: 8005,
            ajp_enabled: true,
            ajp_port: 8009,
            ssl_port: 8443,
            ssl_enabled: false,
            ssl_keystore_path: String::new(),
            ssl_keystore_pass: String::new(),
            uri_encoding: "UTF-8".into(),
            vm_options_list: vec![],
            extra_classpath: vec![],
            context_xml_path: String::new(),
            reloadable: true,
            allow_linking: true,
            caching_allowed: false,
            cache_max_size: 204800,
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
        }
    }

    #[test]
    fn generates_tomcat9_standard_root_xml_with_resources_options() {
        let xml = generate_context_xml_preview(
            &sample_spec(9),
            &["/proj/target/classes".into()],
            &["/repo/jstl-1.2.jar".into()],
        );
        assert!(xml.contains("StandardRoot"));
        assert!(xml.contains(r#"cachingAllowed="false""#));
        assert!(xml.contains(r#"cacheMaxSize="204800""#));
        assert!(xml.contains(r#"allowLinking="true""#));
        assert!(xml.contains("DirResourceSet"));
        assert!(xml.contains("FileResourceSet"));
    }

    #[test]
    fn generates_tomcat7_virtual_loader_xml() {
        let xml = generate_context_xml_preview(
            &sample_spec(7),
            &["/proj/target/classes".into()],
            &["/repo/jstl-1.2.jar".into()],
        );
        assert!(xml.contains("VirtualWebappLoader"));
        assert!(xml.contains("VirtualDirContext"));
        assert!(xml.contains(r#"allowLinking="true""#));
    }
}
