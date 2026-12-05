## 0.2.3
- 修复 `work`/`temp`/`logs` 清理逻辑（含祖先目录为符号链接的场景），禁止跟随符号链接并严格校验 `CATALINA_BASE` 真实路径边界，防止误删隔离目录外部文件。

## 0.2.2
- 兼容 OpenIDEA Plugin API 1.20（对应正式版 `v0.1.57`）。
- 统一运行/调试配置表单与 WebView 面板的原生 OpenIDEA Islands 亮/暗色 UI 风格。
- 对齐上游 SmartTomcat v4.8.0 特性：`.smarttomcat/<module>/conf/` 持久化配置、`META-INF/context_local.xml` 优先、`work/` 保留 Session 的 `.ser` 清理、Extra JVM `-cp`、`StartupUrlTracker`、上游 `<TomcatInfo>`/`<envOptions>` 导入，以及 `defaultAllowLinking` / `defaultCacheMaxSize` / `disableRunConfigurationProducer` 设置。
- 全栈性能优化：纯 Rust 日志尾读（`host::fs`）、懒失效 JDK 检测、按活跃视图精准下发轻量化快照、Spec/XML 去重写盘、安全环境变量单 JVM 直传、`RandomAccessFile` 反向分块尾读、增量目录拷贝，以及前端懒加载拆包与 100ms 防抖 IPC。

## 0.2.1
- 新增基于 API 1.20 `contributes.runConfigTypes` 的原生运行配置表单，并自动识别 OpenIDEA 项目/模块/Auto JDK。
