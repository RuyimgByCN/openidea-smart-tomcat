# SmartTomcat for OpenIDEA (`ruyimg.smart-tomcat`)

IntelliJ IDEA-style **SmartTomcat** plugin ported to OpenIDEA (`engines.openidea = "^1.14"`): fast, **zero-WAR-packaging** local Apache Tomcat & TomEE development with virtual classpath & resource mounting, isolated `CATALINA_BASE`, automatic Tomcat/IDEA server & configuration detection, HTTP/AJP/HTTPS support, live Java Debug & HotSwap, Left-Bottom Tool Window & Services tree integration, and a bilingual EN/zh-CN WebView panel.

## Why SmartTomcat vs. OpenIDEA Built-in Tomcat?

| Area | OpenIDEA Built-in Tomcat (`ide-run`) | `openidea-smart-tomcat` (`ruyimg.smart-tomcat`) |
| --- | --- | --- |
| **Deployment Model** | Builds / explodes a WAR artifact or directory | **Zero WAR packaging**: mounts compiled `classes` dirs & Maven/Gradle dependency JARs directly via `StandardRoot` (`PreResources`/`PostResources` for Tomcat 8–11) or `VirtualWebappLoader` + `VirtualDirContext` (Tomcat 7) |
| **Configuration Scope** | Uses OpenIDEA Run Configuration fields + WAR artifacts | Dedicated SmartTomcat panel (docked Left-Bottom) & `LaunchConfigurations` with Context Path, HTTP/Admin/AJP/HTTPS ports, auto-generated local dev PKCS12 keystore, `META-INF/context.xml` merging, custom `CATALINA_BASE`, VM options, env vars (`passParentEnvs`), extra classpath, and one-click Build Module / before-launch compile |
| **Server & Config Discovery** | Scans standard paths + IDEA `appServers.xml` | Probes Tomcat 7–11 & TomEE installations and imports existing IntelliJ IDEA **`smartTomcat.xml`**, **`appServers.xml`**, `.idea/workspace.xml`, and `.run/*.run.xml` SmartTomcat configurations |
| **Workbench Integration** | Built-in Run / Services UI | Left-Bottom WebView tool window (`Alt+Shift+T` / `Cmd+Shift+T`), Services tree (`Overview`, `Context XML`, `Classpath`, `Logs` detail tabs), Status Bar quick-launch menu, `WEB-INF/web.xml` / `@WebServlet` / `SpringBootServletInitializer` gutter actions, Project View & Editor context menus, and ANSI-free console highlighting |

## Key Features

- **Zero-WAR Virtual Classpath Mounting**:
  - **Tomcat 8 / 9 / 10 / 11 & TomEE**: Generates `conf/Catalina/localhost/<context>.xml` with `<Resources className="org.apache.catalina.webresources.StandardRoot">` (`allowLinking`, `cachingAllowed`, `cacheMaxSize`), mounting module + sibling reactor output directories (`target/classes`, `build/classes/java/main`, `build/classes/kotlin/main`, `build/resources/main`, `out/production/...`) as `PreResources` (`/WEB-INF/classes`) and resolved Maven/Gradle/local JARs as `PostResources` (`/WEB-INF/lib/<jar>`).
  - **Tomcat 7**: Generates `<Loader className="org.apache.catalina.loader.VirtualWebappLoader">` + `<Resources className="org.apache.naming.resources.VirtualDirContext">`.
  - Automatically merges attributes and `<Resource>` / `<Parameter>` children from a custom `context.xml` or `<deploymentDir>/META-INF/context.xml`.
- **Isolated `CATALINA_BASE` (Never Modifies `CATALINA_HOME`)**:
  - Copies `conf/` to an isolated per-configuration `CATALINA_BASE` directory under the plugin's private directory (or a user-specified directory), patches `server.xml` HTTP/Admin/AJP/SSL connectors and `URIEncoding`, generates a local dev PKCS12 keystore via `keytool` when HTTPS is enabled without a custom keystore, and protects `CATALINA_HOME` (`clean` refuses any directory containing `bin/bootstrap.jar`).
- **Live Java Debugging & HotSwap**:
  - Exposes `Debugger::Launch { language: "java" }` via OpenIDEA's `LaunchConfigurations` and runs Tomcat `Bootstrap.main` in-process by default so OpenIDEA's JDWP debugger attaches immediately for breakpoints, stepping, and HotSwap (`redefineClasses`).
- **Before-Launch Compilation & Build Integration**:
  - Supports `Auto` (Maven `compile` / Gradle `classes`), `Maven compile`, `Gradle classes`, or `None`, plus a one-click **Build Module** command.
- **Port-Ready Browser Launch & Graceful Stop**:
  - Waits for HTTP/HTTPS port readiness before opening the browser, supports graceful shutdown via `--wait-port` against the loopback admin port, and provides a one-click **Restart**.
- **Bilingual UI (English & 简体中文)**:
  - Full localization for manifest commands, settings, Services tree/detail tabs, Status Bar menu, gutter tooltips, and WebView UI.

## Capabilities & Security Model

### Required Capabilities
- `project.read`: Scans project modules, `pom.xml`, `build.gradle(.kts)`, `WEB-INF/web.xml`, `META-INF/context.xml`, `.idea/workspace.xml`, and `.run/*.run.xml` for webapp detection, virtual classpath assembly, and IntelliJ IDEA SmartTomcat configuration import.
- `storage`: Persists configured Tomcat servers and SmartTomcat run configurations.
- `events`: Observes `run-exited` and `settings-changed` events to keep running session badges, status bar state, and the Services tree synchronized.
- `process:java` *(High risk)*: Invokes the pure-Java 8 launcher (`launcher-src/`, compiled to `launcher/smart-tomcat-launcher.jar` and embedded into `plugin.wasm`) strictly to:
  1. Probe local Tomcat/TomEE installations (`catalina.jar` version and default `server.xml` ports).
  2. Prepare an isolated per-configuration `CATALINA_BASE` (`conf/server.xml` port/AJP/SSL patching, virtual `StandardRoot` / `VirtualWebappLoader` `context.xml` generation, optional local dev self-signed PKCS12 keystore via `keytool`).
  3. Launch `org.apache.catalina.startup.Bootstrap` (including JDWP debug/HotSwap via OpenIDEA `LaunchConfigurations`).
  4. Send a loopback shutdown command (`127.0.0.1:<adminPort>`) to stop Tomcat gracefully.
  5. Read/clear log files and clean `work/`/`temp/` inside the isolated `CATALINA_BASE` (explicitly refusing any directory containing `bin/bootstrap.jar` so `CATALINA_HOME` is never modified).

### Optional Capabilities
- `build.read`: Reads OpenIDEA's resolved Maven/Gradle module dependencies and output directories for zero-WAR virtual classpath mounting.
- `clipboard`: Copies generated `context.xml`, `server.xml`, classpath entries, or Tomcat logs on explicit user action.
- `editor.read`: Resolves the active editor file/module for quick-run/debug context menu actions.
- `net:127.0.0.1`, `net:localhost`: Probes local loopback HTTP/HTTPS ports for startup readiness before opening the application URL in the browser; never contacts external hosts.

## Repository Structure

```text
openidea-smart-tomcat/
├── plugin.toml              # Plugin manifest, commands, menus, views, providers, keymaps
├── settings.schema.json     # Plugin settings schema
├── Cargo.toml               # Rust WASI Preview 2 crate (openidea-plugin v0.1.50)
├── src/                     # Rust backend: model, scanner, xml_gen, launcher, services, gutter, lib
├── launcher-src/            # Pure-Java 8 Tomcat bootstrapper & tooling CLI + build.sh + tests
├── web-src/                 # Vite + React 19 + TypeScript WebView UI source + Vitest tests
├── icons/                   # Light/dark SVG icon assets
└── locales/                 # zh-CN.json localization catalog
```

## Build, Test & Verify

### 1. Build & Self-Test the Pure-Java 8 Launcher (requires JDK 8+)
```bash
bash launcher-src/build.sh
```

### 2. Test & Build the WebView UI
```bash
cd web-src
pnpm install --frozen-lockfile
pnpm test
pnpm build
```

### 3. Run Rust Unit & `MockHost` Integration Tests
```bash
cargo test
```

### 4. Compile `wasm32-wasip2` Release Component
```bash
cargo build --release --target wasm32-wasip2
mkdir -p dist
cp target/wasm32-wasip2/release/openidea_smart_tomcat.wasm dist/plugin.wasm
```

### 5. Validate, Sign & Package `.oiplugin`
```bash
openidea-plugin check .
openidea-plugin pack . --key /path/to/publisher.key --publisher ruyimg
openidea-plugin check ruyimg.smart-tomcat-0.1.0.oiplugin
```

## License

Apache License 2.0 — see [LICENSE](LICENSE).
