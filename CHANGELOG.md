## 0.3.0
- Upgrade to OpenIDEA Plugin API 1.21 (`engines.openidea = "^1.21"`).
- Use `build.sdks` and `build.artifacts` (API 1.21) for authoritative IDE Project JDK and Maven/Gradle/Project Structure WAR artifact discovery.
- Support custom-JRE and isolated-environment Java debugging via `prepareCommand` `mode` and loopback `javaDebug` JDWP attach.
- Sync user-launched and plugin-launched sessions via `run-started`, `run-exited`, and `run.stop`, and upsert/open configs directly in Run/Debug Configurations (`run.upsert-configuration`, `run.open-edit-configurations`).
- Add `ownsBeforeLaunch`, transient console `logFiles` tabs, `runConsole.toolbar` quick actions, `Run Anything` (`tomcat ...`), native `ui.pick-file` browse buttons, `settings.open`, `[capabilities.reasons]`, and API 1.21 segmented settings controls.

## 0.2.1
- Add native Run/Debug Configurations UI via `contributes.runConfigTypes` (API 1.20) with `java-debug` JDWP adapter, `prepareCommand`, and DirectStop, and automatically detect & apply OpenIDEA Project/Module/Auto JDKs.
