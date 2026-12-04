## 0.3.0
- 升级至 OpenIDEA Plugin API 1.21（`engines.openidea = "^1.21"`）。
- 接入 `build.sdks` 与 `build.artifacts`（API 1.21），直接获取 IDE 项目 JDK 与 Project Structure / 构建模型 WAR 制品。
- 支持自定义 JDK 与隔离环境变量下的断点调试（`prepareCommand` `mode` + 环回 `javaDebug` JDWP 附加）。
- 接入 `run-started`、`run-exited` 与 `run.stop`，实现工具栏/面板/Services 双向运行状态同步，并支持 `run.upsert-configuration` 与原生编辑窗跳转。
- 新增 `ownsBeforeLaunch`、运行控制台日志页签（`logFiles`）与工具栏按钮（`runConsole.toolbar`）、`Run Anything`（`tomcat ...`）、原生文件选择框（`ui.pick-file`）、权限说明与分段设置控件。

## 0.2.1
- 新增基于 API 1.20 `contributes.runConfigTypes` 的原生运行配置表单，并自动识别 OpenIDEA 项目/模块/Auto JDK。
