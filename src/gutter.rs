use openidea_plugin::language_features::{Document, GutterAction};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveGutterSession {
    pub config_id: String,
    pub config_name: String,
}

fn gutter_arg(path: &str, line: u32) -> String {
    serde_json::json!({ "path": path, "line": line }).to_string()
}

fn append_live_session_actions(
    actions: &mut Vec<GutterAction>,
    line: u32,
    zh: bool,
    active: Option<&ActiveGutterSession>,
) {
    let Some(sess) = active else {
        return;
    };
    actions.push(GutterAction {
        line,
        icon: Some("refresh".to_owned()),
        tooltip: if zh {
            format!("重启 {}", sess.config_name)
        } else {
            format!("Restart {}", sess.config_name)
        },
        command: "restart-config".to_owned(),
        argument: Some(sess.config_id.clone()),
    });
    actions.push(GutterAction {
        line,
        icon: Some("stop".to_owned()),
        tooltip: if zh {
            format!("停止 {}", sess.config_name)
        } else {
            format!("Stop {}", sess.config_name)
        },
        command: "stop-config".to_owned(),
        argument: Some(sess.config_id.clone()),
    });
}

/// Provides Run & Debug SmartTomcat gutter icons in WEB-INF/web.xml and Java/Kotlin servlet entrypoints.
pub fn compute_gutter_actions(doc: &Document, zh: bool) -> Vec<GutterAction> {
    compute_gutter_actions_with_state(doc, zh, None)
}

/// Provides Run, Debug, and active Restart/Stop SmartTomcat gutter icons.
pub fn compute_gutter_actions_with_state(
    doc: &Document,
    zh: bool,
    active: Option<&ActiveGutterSession>,
) -> Vec<GutterAction> {
    let mut actions = Vec::new();
    let norm_path = doc.path.replace('\\', "/");
    if norm_path.contains("/src/test/") || norm_path.starts_with("src/test/") {
        return actions;
    }
    let text = doc.text.strip_prefix('\u{feff}').unwrap_or(&doc.text);

    if norm_path.ends_with("/WEB-INF/web.xml") || norm_path == "WEB-INF/web.xml" {
        for (idx, line) in text.lines().enumerate() {
            if line.contains("<web-app") {
                let line_no = idx as u32;
                let arg = gutter_arg(&doc.path, line_no);
                actions.push(GutterAction {
                    line: line_no,
                    icon: Some("run".to_owned()),
                    tooltip: if zh {
                        "使用 SmartTomcat 运行此 Web 应用".to_owned()
                    } else {
                        "Run Webapp with SmartTomcat".to_owned()
                    },
                    command: "quick-run-here".to_owned(),
                    argument: Some(arg.clone()),
                });
                actions.push(GutterAction {
                    line: line_no,
                    icon: Some("debug".to_owned()),
                    tooltip: if zh {
                        "使用 SmartTomcat 调试此 Web 应用".to_owned()
                    } else {
                        "Debug Webapp with SmartTomcat".to_owned()
                    },
                    command: "quick-debug-here".to_owned(),
                    argument: Some(arg),
                });
                append_live_session_actions(&mut actions, line_no, zh, active);
                break;
            }
        }
        return actions;
    }

    if doc.language == "java" || doc.language == "kotlin" {
        // Align with upstream TomcatRunConfigurationProducer (#100): skip files defining a `main` entrypoint.
        if text.contains("public static void main") || text.contains("fun main(") {
            return actions;
        }
        for (idx, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") || trimmed.starts_with('*') || trimmed.starts_with("/*") {
                continue;
            }
            if trimmed.contains("@WebServlet")
                || trimmed.contains("@WebFilter")
                || trimmed.contains("@WebListener")
                || trimmed.contains("SpringBootServletInitializer")
            {
                let line_no = idx as u32;
                let arg = gutter_arg(&doc.path, line_no);
                actions.push(GutterAction {
                    line: line_no,
                    icon: Some("run".to_owned()),
                    tooltip: if zh {
                        "使用 SmartTomcat 运行所在 Web 模块".to_owned()
                    } else {
                        "Run Web Module with SmartTomcat".to_owned()
                    },
                    command: "quick-run-here".to_owned(),
                    argument: Some(arg.clone()),
                });
                actions.push(GutterAction {
                    line: line_no,
                    icon: Some("debug".to_owned()),
                    tooltip: if zh {
                        "使用 SmartTomcat 调试所在 Web 模块".to_owned()
                    } else {
                        "Debug Web Module with SmartTomcat".to_owned()
                    },
                    command: "quick-debug-here".to_owned(),
                    argument: Some(arg),
                });
                append_live_session_actions(&mut actions, line_no, zh, active);
                break;
            }
        }
    }

    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_gutter_actions_on_web_xml_and_servlet() {
        let web_xml = Document {
            path: "/proj/src/main/webapp/WEB-INF/web.xml".into(),
            language: "xml".into(),
            version: 1,
            text: "<web-app version=\"4.0\">\n</web-app>".into(),
        };
        let actions = compute_gutter_actions(&web_xml, false);
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].command, "quick-run-here");
        assert_eq!(actions[1].command, "quick-debug-here");

        let servlet = Document {
            path: "/proj/src/main/java/DemoServlet.java".into(),
            language: "java".into(),
            version: 1,
            text: "import jakarta.servlet.annotation.WebServlet;\n@WebServlet(\"/hello\")\npublic class DemoServlet {}".into(),
        };
        let servlet_actions = compute_gutter_actions(&servlet, true);
        assert_eq!(servlet_actions.len(), 2);
        assert_eq!(servlet_actions[0].line, 1);

        let test_servlet = Document {
            path: "/proj/src/test/java/DemoServletTest.java".into(),
            language: "java".into(),
            version: 1,
            text: "@WebServlet(\"/test\")\npublic class DemoServletTest {}".into(),
        };
        assert!(compute_gutter_actions(&test_servlet, false).is_empty());

        let main_app = Document {
            path: "/proj/src/main/java/DemoApp.java".into(),
            language: "java".into(),
            version: 1,
            text: "@WebServlet(\"/app\")\npublic class DemoApp { public static void main(String[] args) {} }".into(),
        };
        assert!(compute_gutter_actions(&main_app, false).is_empty());
    }
}
