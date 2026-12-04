# SmartTomcat (OpenIDEA 版)

面向 OpenIDEA 的 IntelliJ IDEA 风格 **SmartTomcat** 插件：

- **免打包虚拟类路径挂载**：直接将模块编译输出、Maven/Gradle 依赖与 Web 资源挂载至隔离的 `CATALINA_BASE`（支持 Tomcat 7–11 与 TomEE）。
- **原生运行/调试配置集成**：完整支持 `Run | Edit Configurations… → Servers → SmartTomcat`、自定义 JDK 与隔离环境变量下的 JDWP 断点调试/热替换、以及 `Run Anything`（`tomcat ...`）。
- **IDE SDK 与制品识别**：直接接入 OpenIDEA 已配置 JDK（`build.sdks`）、Project Structure 制品（`build.artifacts`）以及 IntelliJ IDEA SmartTomcat 配置导入。
- **Services 与控制台联动**：Services 工具窗节点与多页签详情、运行控制台快捷工具栏与 Catalina/Localhost/Access 实时日志页签。
