## 0.3.7 (OpenIDEA API 1.26)
- Upgraded to OpenIDEA Plugin API 1.26 (`engines.openidea = "^1.26"`).
- Added cross-call detached startup task (`begin_detached_task`) with `task-cancelled` cleanup.
- Added `call_budget` guards for multi-module scanning and external commands.

## 0.3.6 (OpenIDEA v0.1.61 / API 1.24)
- Assigned distinct OpenIDEA built-in icons (`web`, `trash`, `eyedropper`) to the `runConsole.toolbar` commands (`open-browser`, `clean-cache`, `toggle-console-highlight`) so toolbar buttons no longer repeat the plugin icon.

## 0.3.5 (OpenIDEA v0.1.61 / API 1.24)
- Built against OpenIDEA `v0.1.61` (`engines.openidea = "^1.24"`).
- Refreshes dynamic Run/Debug configurations via `host::refresh_run_configurations` when servers change or builds finish.
- Added gutter `pick_at` multi-config picker, live session `restart-config` / `stop-config` actions with multi-module/root boundary guards, and `smart-tomcat-webapp` WAR project generator (`[[contributes.projectGenerators]]`).

## 0.3.4 (OpenIDEA v0.1.60 / API 1.23)
- Built against OpenIDEA `v0.1.60` (`engines.openidea = "^1.23"`).
- Subscribed to `build-synced` (skipping failed syncs) and session-scoped `java-classes-redefined` HotSwap class-reload events.
- Marked internal `prepare-run-config` with `hidden = true` and aligned dark-theme controls with `#9865` CSS tokens.

## 0.3.3
- Built against OpenIDEA `v0.1.58` (`engines.openidea = "^1.21"`).
- Added clickable local Tomcat URL links in Run/Debug Console output (`host::set_console_links` -> `open-browser`) and live running session badge (`host::set_view_badge` on `smart-tomcat`).

## 0.3.2
- Fix work/temp/logs cleanup to refuse following symbolic links (including symlinked `work`, `Catalina`, or `localhost` ancestors) and enforce strict `CATALINA_BASE` real-path boundaries so external files are never deleted.

## 0.3.1
- Align Run/Debug Configurations form and WebView theme tokens with native OpenIDEA Islands Light/Dark UI.
- Achieve upstream SmartTomcat v4.8.0 parity: `.smarttomcat/<module>/conf/` bootstrap & edit preservation, `META-INF/context_local.xml` priority, session `.ser`-preserving `work/` cleanup, Extra JVM `-cp`, `StartupUrlTracker`, upstream `<TomcatInfo>`/`<envOptions>` IDEA import, 5 log categories, and `defaultAllowLinking` / `defaultCacheMaxSize` / `disableRunConfigurationProducer` settings.
- Full-stack performance optimization: pure-Rust log tailing & IDE JDK fast path, lazy JDK invalidation, active-view-scoped snapshots, launch-spec/XML write deduplication, single-JVM safe env forwarding, backwards `RandomAccessFile` tailing, incremental directory copy, and frontend lazy splitting + 100ms debounced IPC.

## 0.3.0
- Upgrade to OpenIDEA Plugin API 1.21 (`engines.openidea = "^1.21"`).
- Use `build.sdks` and `build.artifacts` (API 1.21) for authoritative IDE Project JDK and Maven/Gradle/Project Structure WAR artifact discovery.
- Support custom-JRE and isolated-environment Java debugging via `prepareCommand` `mode` and loopback `javaDebug` JDWP attach.
- Sync user-launched and plugin-launched sessions via `run-started`, `run-exited`, and `run.stop`, and upsert/open configs directly in Run/Debug Configurations (`run.upsert-configuration`, `run.open-edit-configurations`).
- Add `ownsBeforeLaunch`, transient console `logFiles` tabs, `runConsole.toolbar` quick actions, `Run Anything` (`tomcat ...`), native `ui.pick-file` browse buttons, `settings.open`, `[capabilities.reasons]`, and API 1.21 segmented settings controls.

## 0.2.1
- Add native Run/Debug Configurations UI via `contributes.runConfigTypes` (API 1.20) with `java-debug` JDWP adapter, `prepareCommand`, and DirectStop, and automatically detect & apply OpenIDEA Project/Module/Auto JDKs.
