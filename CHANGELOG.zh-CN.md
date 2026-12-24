## 0.3.7（适配 OpenIDEA API 1.26）
- 升级至 OpenIDEA Plugin API 1.26（`engines.openidea = "^1.26"`）。
- 接入跨调用分离式启动任务（`begin_detached_task`）并在收到 `task-cancelled` 时执行清理。
- 为多模块扫描与外部命令执行增加 `call_budget` 预算保护。

## 0.3.5（适配 OpenIDEA v0.1.61 / API 1.24）
- 基于 OpenIDEA `v0.1.61`（`engines.openidea = "^1.24"`）构建。
- 在配置增删改或构建同步完成时通过 `host::refresh_run_configurations` 实时刷新动态运行配置。
- 新增装订线 `pick_at` 多配置菜单与运行中会话一键重启/停止（支持多模块与根路径边界隔离），并新增 `smart-tomcat-webapp` WAR 新建项目生成器。

## 0.3.4（适配 OpenIDEA v0.1.60 / API 1.23）
- 基于 OpenIDEA `v0.1.60`（`engines.openidea = "^1.23"`）构建。
- 订阅 `build-synced`（失败同步跳过刷新）与按运行会话过滤的 `java-classes-redefined` 热替换事件。
- 将内部命令 `prepare-run-config` 标记为 `hidden = true`，并对齐 `#9865` 暗色控件主题令牌。

## 0.3.3
- 基于 OpenIDEA `v0.1.58`（`engines.openidea = "^1.21"`）构建。
- 新增运行/调试控制台本地访问 URL 可点击跳转（`host::set_console_links` -> `open-browser`）以及工具窗口运行实例数量实时角标（`host::set_view_badge`）。

## 0.3.2
- 修复 `work`/`temp`/`logs` 清理逻辑（含祖先目录为符号链接的场景），禁止跟随符号链接并严格校验 `CATALINA_BASE` 真实路径边界，防止误删隔离目录外部文件。

## 0.3.1
- 统一运行/调试配置表单与 WebView 面板的原生 OpenIDEA Islands 亮/暗色 UI 风格。
- 对齐上游 SmartTomcat v4.8.0 特性：`.smarttomcat/<module>/conf/` 持久化配置、`META-INF/context_local.xml` 优先、`work/` 保留 Session 的 `.ser` 清理、Extra JVM `-cp`、`StartupUrlTracker`、上游 `<TomcatInfo>`/`<envOptions>` 导入、5 类日志文件分类及 `defaultAllowLinking` / `defaultCacheMaxSize` / `disableRunConfigurationProducer` 设置。
- 全栈性能优化：纯 Rust 日志尾读与 IDE JDK 快路径、懒失效 JDK 检测、按活跃视图精准下发轻量化快照、Spec/XML 去重写盘、安全环境变量单 JVM 直传、`RandomAccessFile` 反向分块尾读、增量目录拷贝，以及前端懒加载拆包与 100ms 防抖 IPC。

## 0.3.0
- 升级至 OpenIDEA Plugin API 1.21（`engines.openidea = "^1.21"`）。
- 接入 `build.sdks` 与 `build.artifacts`（API 1.21），直接获取 IDE 项目 JDK 与 Project Structure / 构建模型 WAR 制品。
- 支持自定义 JDK 与隔离环境变量下的断点调试（`prepareCommand` `mode` + 环回 `javaDebug` JDWP 附加）。
- 接入 `run-started`、`run-exited` 与 `run.stop`，实现工具栏/面板/Services 双向运行状态同步，并支持 `run.upsert-configuration` 与原生编辑窗跳转。
- 新增 `ownsBeforeLaunch`、运行控制台日志页签（`logFiles`）与工具栏按钮（`runConsole.toolbar`）、`Run Anything`（`tomcat ...`）、原生文件选择框（`ui.pick-file`）、权限说明与分段设置控件。

## 0.2.1
- 新增基于 API 1.20 `contributes.runConfigTypes` 的原生运行配置表单，并自动识别 OpenIDEA 项目/模块/Auto JDK。
