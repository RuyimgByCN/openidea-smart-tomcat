use crate::launcher::{MIN_SCAN_BUDGET_MS, has_call_budget};
use crate::model::{
    DependencyCoord, DetectedWebapp, ImportedIdeaConfig, ProjectScan, normalize_context_path,
};
use openidea_plugin::Project;
use std::collections::{BTreeMap, BTreeSet};

pub fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn scan_project_webapps(project: &Project, auto_detect: bool) -> ProjectScan {
    let root = project.root().unwrap_or_default();
    let project_name = basename(&root).to_owned();

    let mut module_paths = BTreeSet::new();
    module_paths.insert(".".to_owned());

    let mut webapps_by_deploy: BTreeMap<String, DetectedWebapp> = BTreeMap::new();
    let mut has_maven = false;
    let mut has_gradle = false;

    if !has_call_budget(MIN_SCAN_BUDGET_MS) {
        return ProjectScan {
            project_root: root,
            project_name,
            webapps: Vec::new(),
            module_paths: module_paths.into_iter().collect(),
            build_tool: "none".to_owned(),
        };
    }

    let pom_files = project.find_files("**/pom.xml", 128).unwrap_or_default();
    let gradle_files = if has_call_budget(MIN_SCAN_BUDGET_MS) {
        project.find_files("**/build.gradle*", 128).unwrap_or_default()
    } else {
        Vec::new()
    };
    let web_xml_files = if auto_detect && has_call_budget(MIN_SCAN_BUDGET_MS) {
        project.find_files("**/WEB-INF/web.xml", 128).unwrap_or_default()
    } else {
        Vec::new()
    };

    for pom in &pom_files {
        if !has_call_budget(MIN_SCAN_BUDGET_MS) {
            break;
        }
        has_maven = true;
        let mod_rel = module_dir_rel(&root, pom);
        module_paths.insert(mod_rel.clone());
        if !auto_detect {
            continue;
        }
        if let Ok(content) = project.read_file(pom) {
            let info = parse_pom_summary(strip_bom(&content));
            for sub in &info.modules {
                let joined = join_rel(&mod_rel, sub);
                module_paths.insert(joined);
            }
            let webapp_rel = join_rel(&mod_rel, "src/main/webapp");
            let has_web_xml = project
                .exists(&join_rel(&webapp_rel, "WEB-INF/web.xml"))
                .unwrap_or(false);
            if info.packaging == "war" || has_web_xml {
                let mod_name = if !info.artifact_id.is_empty() {
                    info.artifact_id.clone()
                } else if mod_rel == "." {
                    project_name.clone()
                } else {
                    basename(&mod_rel).to_owned()
                };
                let ctx_name = if !info.final_name.is_empty() {
                    info.final_name.clone()
                } else {
                    mod_name.clone()
                };
                let module_key = if !info.group_id.is_empty() && !info.artifact_id.is_empty() {
                    format!("{}:{}", info.group_id, info.artifact_id)
                } else {
                    String::new()
                };
                webapps_by_deploy.insert(
                    webapp_rel.clone(),
                    DetectedWebapp {
                        module_path: mod_rel,
                        module_name: mod_name,
                        module_key,
                        deployment_dir: webapp_rel,
                        suggested_context_path: format!("/{ctx_name}"),
                        build_tool: "maven".to_owned(),
                        has_web_xml,
                        packaging: if info.packaging.is_empty() {
                            "war".to_owned()
                        } else {
                            info.packaging
                        },
                    },
                );
            }
        }
    }

    for gradle in &gradle_files {
        if !has_call_budget(MIN_SCAN_BUDGET_MS) {
            break;
        }
        if !gradle.ends_with("build.gradle") && !gradle.ends_with("build.gradle.kts") {
            continue;
        }
        has_gradle = true;
        let mod_rel = module_dir_rel(&root, gradle);
        module_paths.insert(mod_rel.clone());
        if !auto_detect {
            continue;
        }
        if let Ok(content) = project.read_file(gradle) {
            let is_war = has_gradle_war_plugin(strip_bom(&content));
            let webapp_rel = join_rel(&mod_rel, "src/main/webapp");
            let has_web_xml = project
                .exists(&join_rel(&webapp_rel, "WEB-INF/web.xml"))
                .unwrap_or(false);
            if is_war || has_web_xml {
                let mod_name = if mod_rel == "." {
                    project_name.clone()
                } else {
                    basename(&mod_rel).to_owned()
                };
                let module_key = if mod_rel == "." {
                    ":".to_owned()
                } else {
                    format!(":{}", mod_rel.replace('/', ":"))
                };
                webapps_by_deploy
                    .entry(webapp_rel.clone())
                    .or_insert_with(|| DetectedWebapp {
                        module_path: mod_rel,
                        module_name: mod_name.clone(),
                        module_key,
                        deployment_dir: webapp_rel,
                        suggested_context_path: format!("/{mod_name}"),
                        build_tool: "gradle".to_owned(),
                        has_web_xml,
                        packaging: if is_war { "war".to_owned() } else { "jar".to_owned() },
                    });
            }
        }
    }

    for web_xml in &web_xml_files {
        let Some(deploy_rel) = deployment_dir_from_web_xml(&root, web_xml) else {
            continue;
        };
        if webapps_by_deploy.contains_key(&deploy_rel) {
            continue;
        }
        if deploy_rel.starts_with("target/")
            || deploy_rel.contains("/target/")
            || deploy_rel.starts_with("build/")
            || deploy_rel.contains("/build/")
            || deploy_rel.starts_with("out/")
            || deploy_rel.contains("/out/")
        {
            continue;
        }
        let mod_rel = infer_module_from_deploy(&deploy_rel, &module_paths);
        let mod_name = if mod_rel == "." {
            project_name.clone()
        } else {
            basename(&mod_rel).to_owned()
        };
        let build_tool = if has_maven {
            "maven"
        } else if has_gradle {
            "gradle"
        } else {
            "none"
        };
        webapps_by_deploy.insert(
            deploy_rel.clone(),
            DetectedWebapp {
                module_path: mod_rel,
                module_name: mod_name.clone(),
                module_key: String::new(),
                deployment_dir: deploy_rel,
                suggested_context_path: format!("/{mod_name}"),
                build_tool: build_tool.to_owned(),
                has_web_xml: true,
                packaging: "war".to_owned(),
            },
        );
    }

    let build_tool = if has_maven {
        "maven".to_owned()
    } else if has_gradle {
        "gradle".to_owned()
    } else {
        "none".to_owned()
    };

    let mut scan = ProjectScan {
        project_root: root,
        project_name,
        webapps: webapps_by_deploy.into_values().collect(),
        module_paths: module_paths.into_iter().collect(),
        build_tool,
    };
    if auto_detect && has_call_budget(MIN_SCAN_BUDGET_MS) {
        enrich_webapps_with_artifacts(project, &mut scan);
    }
    scan
}

/// Supplements scanned webapps with authoritative `build.artifacts` (API 1.21).
pub fn enrich_webapps_with_artifacts(project: &Project, scan: &mut ProjectScan) {
    use openidea_plugin::ArtifactKind;
    let Ok(artifacts) = project.artifacts() else {
        return;
    };
    for art in artifacts {
        if !matches!(art.kind, ArtifactKind::War | ArtifactKind::WarExploded) {
            continue;
        }
        let mod_rel = if art.module.trim().is_empty() {
            ".".to_owned()
        } else {
            relative_path(&scan.project_root, &art.module)
        };
        let deploy_rel = if !art.output_directory.trim().is_empty() {
            relative_path(&scan.project_root, &art.output_directory)
        } else {
            join_rel(&mod_rel, "src/main/webapp")
        };
        if !scan.module_paths.contains(&mod_rel) {
            scan.module_paths.push(mod_rel.clone());
        }
        if scan
            .webapps
            .iter()
            .any(|w| w.deployment_dir == deploy_rel || w.module_path == mod_rel)
        {
            continue;
        }
        let mod_name = if !art.name.trim().is_empty() {
            art.name.clone()
        } else if mod_rel == "." {
            scan.project_name.clone()
        } else {
            basename(&mod_rel).to_owned()
        };
        scan.webapps.push(DetectedWebapp {
            module_path: mod_rel,
            module_name: mod_name.clone(),
            module_key: String::new(),
            deployment_dir: deploy_rel,
            suggested_context_path: format!("/{mod_name}"),
            build_tool: art.tool,
            has_web_xml: false,
            packaging: match art.kind {
                ArtifactKind::WarExploded => "war-exploded".to_owned(),
                _ => "war".to_owned(),
            },
        });
    }
}

/// Collects resolved dependencies scoped to `module_key` (or falls back to full graph / pom.xml parsing).
pub fn collect_build_dependencies(
    project: &Project,
    module_key: Option<&str>,
    module_path: &str,
) -> Vec<DependencyCoord> {
    let nodes = module_key
        .filter(|k| !k.trim().is_empty())
        .and_then(|k| project.build_dependencies(Some(k)).ok())
        .filter(|list| !list.is_empty())
        .or_else(|| project.build_dependencies(None).ok());

    if let Some(nodes) = nodes {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for node in nodes {
            if node.group.is_empty() || node.artifact.is_empty() || node.version.is_empty() {
                continue;
            }
            let key = format!("{}:{}:{}:{}", node.group, node.artifact, node.version, node.scope);
            if seen.insert(key) {
                out.push(DependencyCoord {
                    group: node.group,
                    artifact: node.artifact,
                    version: node.version,
                    scope: node.scope,
                });
            }
        }
        if !out.is_empty() {
            return out;
        }
    }

    // Fallback: parse <dependencies> directly from the module's pom.xml when BuildGraph is unavailable.
    let pom_rel = if module_path.is_empty() || module_path == "." {
        "pom.xml".to_owned()
    } else {
        format!("{}/pom.xml", module_path.trim_end_matches('/'))
    };
    if let Ok(pom_xml) = project.read_file(&pom_rel) {
        return parse_pom_dependencies(strip_bom(&pom_xml));
    }
    Vec::new()
}

pub fn parse_pom_dependencies(xml: &str) -> Vec<DependencyCoord> {
    let stripped = strip_xml_comments(xml);
    let mut props = BTreeMap::new();
    let without_deps = remove_tag_blocks(&stripped, "dependencies");
    let top_only = remove_tag_blocks(&without_deps, "parent");
    if let Some(proj_ver) = extract_tag_text(&top_only, "version") {
        props.insert("project.version".to_owned(), proj_ver);
    }
    if let Some(parent_block) = extract_tag_block(&without_deps, "parent")
        && let Some(parent_ver) = extract_tag_text(&parent_block, "version")
    {
        props.entry("project.version".to_owned()).or_insert(parent_ver);
    }
    if let Some(props_block) = extract_tag_block(&without_deps, "properties") {
        let mut cur = props_block.as_str();
        while let Some(open_start) = cur.find('<') {
            let after = &cur[open_start + 1..];
            if after.starts_with('/') {
                if let Some(gt) = after.find('>') {
                    cur = &after[gt + 1..];
                    continue;
                }
                break;
            }
            let Some(open_end) = after.find('>') else { break };
            let tag = after[..open_end].trim();
            if tag.is_empty() || tag.ends_with('/') {
                cur = &after[open_end + 1..];
                continue;
            }
            let close = format!("</{tag}>");
            let rest = &after[open_end + 1..];
            if let Some(close_idx) = rest.find(&close) {
                let val = rest[..close_idx].trim();
                props.insert(tag.to_owned(), val.to_owned());
                cur = &rest[close_idx + close.len()..];
            } else {
                cur = rest;
            }
        }
    }

    let without_dm = remove_tag_blocks(&stripped, "dependencyManagement");
    let Some(deps_block) = extract_tag_block(&without_dm, "dependencies") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cur = deps_block.as_str();
    while let Some(start) = cur.find("<dependency>") {
        let after = &cur[start + "<dependency>".len()..];
        let Some(end) = after.find("</dependency>") else { break };
        let block = &after[..end];
        cur = &after[end + "</dependency>".len()..];

        let group = extract_tag_text(block, "groupId").unwrap_or_default();
        let artifact = extract_tag_text(block, "artifactId").unwrap_or_default();
        let raw_ver = extract_tag_text(block, "version").unwrap_or_default();
        let version = resolve_maven_props(&raw_ver, &props);
        let scope = extract_tag_text(block, "scope").unwrap_or_else(|| "compile".to_owned());
        if !group.is_empty()
            && !artifact.is_empty()
            && !version.is_empty()
            && !version.contains("${")
        {
            out.push(DependencyCoord {
                group,
                artifact,
                version,
                scope,
            });
        }
    }
    out
}

fn resolve_maven_props(raw: &str, props: &BTreeMap<String, String>) -> String {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix("${").and_then(|s| s.strip_suffix('}'))
        && let Some(val) = props.get(inner)
    {
        return val.clone();
    }
    trimmed.to_owned()
}

/// Imports SmartTomcat run configurations from IntelliJ IDEA `.idea/workspace.xml`,
/// `.idea/runConfigurations/*.xml`, and `.run/*.run.xml`.
pub fn import_idea_smart_tomcat_configs(project: &Project) -> Vec<ImportedIdeaConfig> {
    let root = project.root().unwrap_or_default();
    let mut candidates = Vec::new();
    let ws_abs = if root.is_empty() {
        String::new()
    } else {
        format!("{}/.idea/workspace.xml", root.trim_end_matches(['/', '\\']))
    };
    if let Ok(ws) = project
        .read_file(".idea/workspace.xml")
        .or_else(|_| if ws_abs.is_empty() { Err(openidea_plugin::Error::NotFound(String::new())) } else { project.read_file(&ws_abs) })
    {
        candidates.push(ws);
    }
    for glob in [".idea/runConfigurations/*.xml", ".run/*.run.xml"] {
        if let Ok(files) = project.find_files(glob, 64) {
            for f in files {
                if let Ok(text) = project.read_file(&f) {
                    candidates.push(text);
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut seen_names = BTreeSet::new();
    for xml in &candidates {
        for cfg in parse_idea_smart_tomcat_xml(strip_bom(xml), &root) {
            if seen_names.insert(cfg.name.clone()) {
                out.push(cfg);
            }
        }
    }
    out
}

pub fn parse_idea_smart_tomcat_xml(xml: &str, project_root: &str) -> Vec<ImportedIdeaConfig> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<configuration") {
        let after_start = &rest[start..];
        let Some(tag_end) = after_start.find('>') else { break };
        let open_tag = &after_start[..=tag_end];
        let is_self_closing = open_tag.ends_with("/>");
        let block_body;
        if is_self_closing {
            block_body = "";
            rest = &after_start[tag_end + 1..];
        } else if let Some(close_idx) = after_start.find("</configuration>") {
            block_body = &after_start[tag_end + 1..close_idx];
            rest = &after_start[close_idx + "</configuration>".len()..];
        } else {
            break;
        }

        let cfg_type = xml_attr(open_tag, "type").unwrap_or_default();
        let factory = xml_attr(open_tag, "factoryName").unwrap_or_default();
        let is_smart_tomcat = cfg_type.contains("com.poratu.idea.plugins.tomcat")
            || cfg_type.eq_ignore_ascii_case("SmartTomcat")
            || factory.eq_ignore_ascii_case("Smart Tomcat")
            || factory.eq_ignore_ascii_case("SmartTomcat");
        if !is_smart_tomcat {
            continue;
        }

        let name = xml_attr(open_tag, "name")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "SmartTomcat".to_owned());

        let mut item = ImportedIdeaConfig {
            name,
            pass_parent_envs: true,
            ..Default::default()
        };

        // Parse <option name="..." value="..." /> and legacy SmartTomcat tags (<server>, <webapp_path>, etc.)
        parse_idea_options(block_body, project_root, &mut item);
        if item.context_path.is_empty() {
            item.context_path = "/".to_owned();
        } else {
            item.context_path = normalize_context_path(&item.context_path);
        }
        out.push(item);
    }
    out
}

fn find_closing_option_tag(after_open_tag: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut idx = 0usize;
    let bytes = after_open_tag.as_bytes();
    while idx < bytes.len() {
        let rest = &after_open_tag[idx..];
        let next_open = rest.find("<option");
        let next_close = rest.find("</option>");
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                let tag_after = &rest[o..];
                let Some(end) = tag_after.find('>') else {
                    return None;
                };
                if !tag_after[..=end].ends_with("/>") {
                    depth += 1;
                }
                idx += o + end + 1;
            }
            (_, Some(c)) => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx + c);
                }
                idx += c + "</option>".len();
            }
            _ => return None,
        }
    }
    None
}

fn parse_idea_options(body: &str, project_root: &str, out: &mut ImportedIdeaConfig) {
    let mut cur = body;
    while let Some(pos) = cur.find("<option") {
        let after = &cur[pos..];
        let Some(end) = after.find('>') else { break };
        let tag = &after[..=end];
        cur = &after[end + 1..];
        let Some(opt_name) = xml_attr(tag, "name") else { continue };
        let opt_val = xml_attr(tag, "value");
        if opt_val.is_none() && !tag.ends_with("/>") {
            if let Some(close_idx) = find_closing_option_tag(cur) {
                let inner = &cur[..close_idx];
                if opt_name == "tomcatInfo" {
                    let mut nested = inner;
                    let mut info_path = String::new();
                    let mut info_name = String::new();
                    while let Some(npos) = nested.find("<option") {
                        let nafter = &nested[npos..];
                        let Some(nend) = nafter.find('>') else { break };
                        let ntag = &nafter[..=nend];
                        nested = &nafter[nend + 1..];
                        if let (Some(k), Some(v)) = (xml_attr(ntag, "name"), xml_attr(ntag, "value")) {
                            let val = expand_project_dir(&v, project_root);
                            if k == "path" && !val.is_empty() {
                                info_path = val;
                            } else if k == "name" && !val.is_empty() {
                                info_name = val;
                            }
                        }
                    }
                    if out.server_hint.is_empty() {
                        out.server_hint = if !info_path.is_empty() {
                            info_path
                        } else {
                            info_name
                        };
                    }
                } else if opt_name == "envOptions" {
                    let mut env_iter = inner;
                    while let Some(epos) = env_iter.find("<entry") {
                        let eafter = &env_iter[epos..];
                        let Some(eend) = eafter.find('>') else { break };
                        let etag = &eafter[..=eend];
                        env_iter = &eafter[eend + 1..];
                        if let (Some(k), Some(v)) = (xml_attr(etag, "key"), xml_attr(etag, "value"))
                            && !k.trim().is_empty()
                        {
                            out.env_vars.insert(k, v);
                        }
                    }
                }
                cur = &cur[close_idx + "</option>".len()..];
            }
            continue;
        }
        let Some(opt_val) = opt_val else { continue };
        let expanded = expand_project_dir(&opt_val, project_root);
        match opt_name.as_str() {
            "tomcatInfo" | "serverName" | "serverPath" | "tomcatHome" => {
                if !expanded.is_empty() {
                    out.server_hint = expanded;
                }
            }
            "docBase" | "webappPath" | "deploymentDir" => {
                if !expanded.is_empty() {
                    out.deployment_dir = expanded;
                }
            }
            "contextPath" => out.context_path = expanded,
            "catalinaBase" => out.catalina_base = expanded,
            "port" | "serverPort" | "httpPort" => out.http_port = expanded.parse::<u16>().ok(),
            "adminPort" | "shutdownPort" => out.admin_port = expanded.parse::<u16>().ok(),
            "ajpPort" => out.ajp_port = expanded.parse::<u16>().ok(),
            "sslPort" => out.ssl_port = expanded.parse::<u16>().ok(),
            "vmOptions" | "VM_OPTIONS" => out.vm_options = expanded,
            "passParentEnvs" | "PASS_PARENT_ENVS" => {
                out.pass_parent_envs = expanded != "false";
            }
            "extraClassPath" => {
                for p in expanded.split([';', ':']).map(str::trim).filter(|s| !s.is_empty()) {
                    out.extra_classpath.push(p.to_owned());
                }
            }
            _ => {}
        }
    }

    // Legacy tags used by older SmartTomcat versions
    if out.server_hint.is_empty()
        && let Some(v) = extract_tag_text(body, "server")
    {
        out.server_hint = expand_project_dir(&v, project_root);
    }
    if out.deployment_dir.is_empty()
        && let Some(v) = extract_tag_text(body, "webapp_path")
    {
        out.deployment_dir = expand_project_dir(&v, project_root);
    }
    if out.context_path.is_empty()
        && let Some(v) = extract_tag_text(body, "web_path")
    {
        out.context_path = v;
    }
    if out.http_port.is_none()
        && let Some(v) = extract_tag_text(body, "port")
    {
        out.http_port = v.parse::<u16>().ok();
    }
    if out.vm_options.is_empty()
        && let Some(v) = extract_tag_text(body, "vm_options")
    {
        out.vm_options = v;
    }

    // Parse <module name="..." />
    if out.module_hint.is_empty()
        && let Some(pos) = body.find("<module")
    {
        let after = &body[pos..];
        if let Some(end) = after.find('>')
            && let Some(mod_name) = xml_attr(&after[..=end], "name")
            && !mod_name.trim().is_empty()
        {
            out.module_hint = mod_name.trim().to_owned();
        }
    }

    // Parse <env name="..." value="..." />
    let mut env_cur = body;
    while let Some(pos) = env_cur.find("<env") {
        let after = &env_cur[pos..];
        let Some(end) = after.find('>') else { break };
        let tag = &after[..=end];
        env_cur = &after[end + 1..];
        if let (Some(k), Some(v)) = (xml_attr(tag, "name"), xml_attr(tag, "value"))
            && !k.trim().is_empty()
        {
            out.env_vars.insert(k, v);
        }
    }
}

fn expand_project_dir(raw: &str, project_root: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("$PROJECT_DIR$/") {
        rest.to_owned()
    } else if trimmed == "$PROJECT_DIR$" {
        ".".to_owned()
    } else if !project_root.is_empty() {
        relative_path(project_root, trimmed)
    } else {
        trimmed.to_owned()
    }
}

fn xml_attr(tag: &str, key: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{key}={quote}");
        if let Some(idx) = tag.find(&needle) {
            let after = &tag[idx + needle.len()..];
            if let Some(end) = after.find(quote) {
                return Some(unescape_xml_entities(&after[..end]));
            }
        }
    }
    None
}

fn unescape_xml_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

pub fn relative_path<'a>(root: &str, abs_or_rel: &'a str) -> String {
    let norm_root = root.trim_end_matches(['/', '\\']);
    let norm_path = abs_or_rel.replace('\\', "/");
    let norm_root_slash = norm_root.replace('\\', "/");
    if let Some(rest) = norm_path.strip_prefix(&format!("{norm_root_slash}/")) {
        if rest.is_empty() {
            ".".to_owned()
        } else {
            rest.to_owned()
        }
    } else if norm_path == norm_root_slash {
        ".".to_owned()
    } else {
        abs_or_rel.to_owned()
    }
}

pub fn find_webapp_for_path(scan: &ProjectScan, abs_or_rel: &str) -> Option<DetectedWebapp> {
    let rel = relative_path(&scan.project_root, abs_or_rel).replace('\\', "/");
    scan.webapps
        .iter()
        .filter(|w| {
            let m = w.module_path.replace('\\', "/");
            let d = w.deployment_dir.replace('\\', "/");
            rel == d
                || rel.starts_with(&format!("{d}/"))
                || m == "."
                || rel == m
                || rel.starts_with(&format!("{m}/"))
        })
        .max_by_key(|w| {
            if w.module_path == "." {
                0
            } else {
                w.module_path.len()
            }
        })
        .cloned()
        .or_else(|| scan.webapps.first().cloned())
}

#[derive(Default)]
pub struct PomSummary {
    pub group_id: String,
    pub artifact_id: String,
    pub packaging: String,
    pub final_name: String,
    pub modules: Vec<String>,
}

pub fn parse_pom_summary(xml: &str) -> PomSummary {
    let mut summary = PomSummary::default();
    let stripped = strip_xml_comments(xml);
    let without_nested = remove_tag_blocks(
        &remove_tag_blocks(
            &remove_tag_blocks(&stripped, "parent"),
            "dependencies",
        ),
        "dependencyManagement",
    );
    let top_only = remove_tag_blocks(&without_nested, "build");
    if let Some(gid) = extract_tag_text(&top_only, "groupId") {
        summary.group_id = gid;
    } else if let Some(parent_block) = extract_tag_block(&stripped, "parent")
        && let Some(pgid) = extract_tag_text(&parent_block, "groupId")
    {
        summary.group_id = pgid;
    }
    if let Some(aid) = extract_tag_text(&top_only, "artifactId") {
        summary.artifact_id = aid;
    }
    if let Some(pkg) = extract_tag_text(&top_only, "packaging") {
        summary.packaging = pkg.to_ascii_lowercase();
    }
    if let Some(build_block) = extract_tag_block(&without_nested, "build")
        && let Some(final_name) = extract_tag_text(&build_block, "finalName")
        && !final_name.contains("${")
    {
        summary.final_name = final_name;
    }
    if let Some(modules_block) = extract_tag_block(&without_nested, "modules") {
        let mut cursor = modules_block.as_str();
        while let Some(start) = cursor.find("<module>") {
            let after = &cursor[start + "<module>".len()..];
            if let Some(end) = after.find("</module>") {
                let m = after[..end].trim();
                if !m.is_empty() {
                    summary.modules.push(m.to_owned());
                }
                cursor = &after[end + "</module>".len()..];
            } else {
                break;
            }
        }
    }
    summary
}

pub fn has_gradle_war_plugin(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("id 'war'")
        || lower.contains("id \"war\"")
        || lower.contains("id(\"war\")")
        || lower.contains("apply plugin: 'war'")
        || lower.contains("apply plugin: \"war\"")
        || lower.contains("apply(plugin = \"war\")")
        || lower.contains("war {")
}

fn module_dir_rel(root: &str, file_path: &str) -> String {
    let rel = relative_path(root, file_path).replace('\\', "/");
    match rel.rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => dir.to_owned(),
        _ => ".".to_owned(),
    }
}

fn deployment_dir_from_web_xml(root: &str, web_xml_path: &str) -> Option<String> {
    let rel = relative_path(root, web_xml_path).replace('\\', "/");
    let stripped = rel.strip_suffix("/WEB-INF/web.xml")?;
    if stripped.is_empty() {
        Some(".".to_owned())
    } else {
        Some(stripped.to_owned())
    }
}

fn infer_module_from_deploy(deploy_rel: &str, modules: &BTreeSet<String>) -> String {
    for suffix in ["/src/main/webapp", "/WebContent", "/web", "/webapp"] {
        if let Some(prefix) = deploy_rel.strip_suffix(suffix) {
            return if prefix.is_empty() {
                ".".to_owned()
            } else {
                prefix.to_owned()
            };
        }
    }
    if deploy_rel == "src/main/webapp"
        || deploy_rel == "WebContent"
        || deploy_rel == "web"
        || deploy_rel == "webapp"
    {
        return ".".to_owned();
    }
    modules
        .iter()
        .filter(|m| *m != "." && deploy_rel.starts_with(&format!("{m}/")))
        .max_by_key(|m| m.len())
        .cloned()
        .unwrap_or_else(|| ".".to_owned())
}

fn join_rel(base: &str, sub: &str) -> String {
    let s = sub.trim_start_matches("./").trim_end_matches('/');
    if base.is_empty() || base == "." {
        if s.is_empty() { ".".to_owned() } else { s.to_owned() }
    } else if s.is_empty() || s == "." {
        base.to_owned()
    } else {
        format!("{}/{}", base.trim_end_matches('/'), s)
    }
}

fn basename(path: &str) -> &str {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("webapp")
}

fn strip_xml_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            rest = &after[end + 3..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn remove_tag_blocks(input: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find(&open) {
        let after_open = &rest[start + open.len()..];
        let is_exact_tag = after_open
            .chars()
            .next()
            .is_some_and(|c| c == '>' || c.is_whitespace());
        if !is_exact_tag {
            out.push_str(&rest[..start + open.len()]);
            rest = after_open;
            continue;
        }
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start..].find(&close) {
            rest = &rest[start + end + close.len()..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn extract_tag_block(input: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = input.find(&open)?;
    let after = &input[start + open.len()..];
    let end = after.find(&close)?;
    Some(after[..end].to_owned())
}

fn extract_tag_text(input: &str, tag: &str) -> Option<String> {
    let block = extract_tag_block(input, tag)?;
    let trimmed = block.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_maven_war_pom_and_dependencies() {
        let pom = r#"
            <project>
              <parent><groupId>org.example</groupId><artifactId>parent</artifactId><version>1.0.0</version></parent>
              <artifactId>shop-web</artifactId>
              <packaging>war</packaging>
              <properties><spring.version>6.1.5</spring.version></properties>
              <build><finalName>shop</finalName></build>
              <modules><module>shop-api</module></modules>
              <dependencies>
                <dependency>
                  <groupId>org.springframework</groupId>
                  <artifactId>spring-webmvc</artifactId>
                  <version>${spring.version}</version>
                </dependency>
              </dependencies>
            </project>
        "#;
        let summary = parse_pom_summary(pom);
        assert_eq!(summary.group_id, "org.example");
        assert_eq!(summary.artifact_id, "shop-web");
        assert_eq!(summary.packaging, "war");
        assert_eq!(summary.final_name, "shop");
        assert_eq!(summary.modules, vec!["shop-api"]);

        let deps = parse_pom_dependencies(pom);
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].artifact, "spring-webmvc");
        assert_eq!(deps[0].version, "6.1.5");
    }

    #[test]
    fn imports_idea_smart_tomcat_configurations() {
        let xml = r#"
        <project>
          <component name="RunManager">
            <configuration name="Shop App" type="com.poratu.idea.plugins.tomcat" factoryName="Smart Tomcat">
              <option name="tomcatInfo" value="Tomcat 10.1" />
              <option name="docBase" value="$PROJECT_DIR$/shop-web/src/main/webapp" />
              <option name="contextPath" value="/shop" />
              <option name="port" value="8090" />
              <option name="adminPort" value="8015" />
              <option name="ajpPort" value="8019" />
              <option name="vmOptions" value="-Xmx1024m" />
              <option name="passParentEnvs" value="false" />
              <env name="SPRING_PROFILES_ACTIVE" value="local" />
            </configuration>
          </component>
        </project>
        "#;
        let items = parse_idea_smart_tomcat_xml(xml, "/proj");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Shop App");
        assert_eq!(items[0].deployment_dir, "shop-web/src/main/webapp");
        assert_eq!(items[0].context_path, "/shop");
        assert_eq!(items[0].http_port, Some(8090));
        assert_eq!(items[0].admin_port, Some(8015));
        assert_eq!(items[0].ajp_port, Some(8019));
        assert_eq!(items[0].vm_options, "-Xmx1024m");
        assert!(!items[0].pass_parent_envs);
        assert_eq!(items[0].env_vars.get("SPRING_PROFILES_ACTIVE").map(String::as_str), Some("local"));

        // Upstream XmlSerializer nested <TomcatInfo>, <map><entry/></map>, <module/>, <sslPort>
        let upstream_xml = r#"
        <component name="ProjectRunConfigurationManager">
          <configuration default="false" name="Orders Tomcat" type="com.poratu.idea.plugins.tomcat" factoryName="Smart Tomcat">
            <option name="tomcatInfo">
              <TomcatInfo>
                <option name="name" value="Tomcat 10.1.28" />
                <option name="path" value="/opt/tomcat10" />
              </TomcatInfo>
            </option>
            <option name="catalinaBase" value="$PROJECT_DIR$/.smarttomcat/orders" />
            <option name="docBase" value="$PROJECT_DIR$/orders-web/src/main/webapp" />
            <option name="contextPath" value="/orders" />
            <option name="port" value="8080" />
            <option name="sslPort" value="8443" />
            <option name="adminPort" value="8005" />
            <option name="envOptions">
              <map>
                <entry key="SPRING_PROFILES_ACTIVE" value="prod" />
                <entry key="API_KEY" value="secret" />
              </map>
            </option>
            <option name="extraClassPath" value="$PROJECT_DIR$/libs/a.jar:/opt/b.jar" />
            <module name="orders-web" />
          </configuration>
        </component>
        "#;
        let parsed = parse_idea_smart_tomcat_xml(upstream_xml, "/proj");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].server_hint, "/opt/tomcat10");
        assert_eq!(parsed[0].catalina_base, ".smarttomcat/orders");
        assert_eq!(parsed[0].ssl_port, Some(8443));
        assert_eq!(parsed[0].module_hint, "orders-web");
        assert_eq!(
            parsed[0].env_vars.get("SPRING_PROFILES_ACTIVE").map(String::as_str),
            Some("prod")
        );
        assert_eq!(parsed[0].extra_classpath, vec!["libs/a.jar", "/opt/b.jar"]);
    }

    #[test]
    fn detects_gradle_war_plugin() {
        assert!(has_gradle_war_plugin("plugins {\n  id 'war'\n}"));
        assert!(has_gradle_war_plugin("plugins {\n  id(\"war\")\n}"));
        assert!(!has_gradle_war_plugin("plugins {\n  id 'java'\n}"));
    }
}
