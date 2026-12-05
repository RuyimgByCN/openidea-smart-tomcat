## 0.2.3
- Fix work/temp/logs cleanup to refuse following symbolic links (including symlinked `work`, `Catalina`, or `localhost` ancestors) and enforce strict `CATALINA_BASE` real-path boundaries so external files are never deleted.

## 0.2.2
- Compatible with OpenIDEA Plugin API 1.20 (`openidea` `v0.1.57`).
- Align Run/Debug Configurations form and WebView theme tokens with native OpenIDEA Islands Light/Dark UI.
- Achieve upstream SmartTomcat v4.8.0 parity: `.smarttomcat/<module>/conf/` bootstrap & edit preservation, `META-INF/context_local.xml` priority, session `.ser`-preserving `work/` cleanup, Extra JVM `-cp`, `StartupUrlTracker`, upstream `<TomcatInfo>`/`<envOptions>` IDEA import, and `defaultAllowLinking` / `defaultCacheMaxSize` / `disableRunConfigurationProducer` settings.
- Full-stack performance optimization: pure-Rust log tailing (`host::fs`), lazy JDK invalidation, active-view-scoped snapshots, launch-spec/XML write deduplication, single-JVM safe env forwarding, backwards `RandomAccessFile` tailing, incremental directory copy, and frontend lazy splitting + 100ms debounced IPC.

## 0.2.1
- Add native Run/Debug Configurations UI via `contributes.runConfigTypes` (API 1.20) with `java-debug` JDWP adapter, `prepareCommand`, and DirectStop, and automatically detect & apply OpenIDEA Project/Module/Auto JDKs.
