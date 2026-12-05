use openidea_plugin::language_features::{Document, GutterAction};

/// Provides Run & Debug SmartTomcat gutter icons in WEB-INF/web.xml and Java/Kotlin servlet entrypoints.
pub fn compute_gutter_actions(doc: &Document, zh: bool) -> Vec<GutterAction> {
    let mut actions = Vec::new();
    let norm_path = doc.path.replace('\\', "/");
    if norm_path.contains("/src/test/") || norm_path.starts_with("src/test/") {
        return actions;
    }
    let text = doc.text.strip_prefix('\u{feff}').unwrap_or(&doc.text);

    if norm_path.ends_with("/WEB-INF/web.xml") || norm_path == "WEB-INF/web.xml" {
        for (idx, line) in text.lines().enumerate() {
            if line.contains("<web-app") {
                actions.push(GutterAction {
                    line: idx as u32,
                    icon: Some("run".to_owned()),
                    tooltip: if zh {
                        "使用 SmartTomcat 运行此 Web 应用".to_owned()
                    } else {
                        "Run Webapp with SmartTomcat".to_owned()
                    },
                    command: "quick-run-here".to_owned(),
                    argument: Some(doc.path.clone()),
                });
                actions.push(GutterAction {
                    line: idx as u32,
                    icon: Some("debug".to_owned()),
                    tooltip: if zh {
                        "使用 SmartTomcat 调试此 Web 应用".to_owned()
                    } else {
                        "Debug Webapp with SmartTomcat".to_owned()
                    },
                    command: "quick-debug-here".to_owned(),
                    argument: Some(doc.path.clone()),
                });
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
                actions.push(GutterAction {
                    line: idx as u32,
                    icon: Some("run".to_owned()),
                    tooltip: if zh {
                        "使用 SmartTomcat 运行所在 Web 模块".to_owned()
                    } else {
                        "Run Web Module with SmartTomcat".to_owned()
                    },
                    command: "quick-run-here".to_owned(),
                    argument: Some(doc.path.clone()),
                });
                actions.push(GutterAction {
                    line: idx as u32,
                    icon: Some("debug".to_owned()),
                    tooltip: if zh {
                        "使用 SmartTomcat 调试所在 Web 模块".to_owned()
                    } else {
                        "Debug Web Module with SmartTomcat".to_owned()
                    },
                    command: "quick-debug-here".to_owned(),
                    argument: Some(doc.path.clone()),
                });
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
