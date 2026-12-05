package io.openidea.smarttomcat;

import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.io.PrintStream;
import java.io.RandomAccessFile;
import java.lang.management.ManagementFactory;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Pure-Java 8 launcher and tooling CLI for OpenIDEA SmartTomcat.
 * Supports: probe, detect, resolve-classpath, preview, materialize, build, boot, stop, clean, read-logs.
 */
public final class SmartTomcatLauncher {

    private SmartTomcatLauncher() {}

    public static void main(String[] args) {
        try {
            execute(args);
        } catch (InvocationTargetException e) {
            Throwable cause = e.getCause() != null ? e.getCause() : e;
            fail(cause.getMessage() != null ? cause.getMessage() : cause.toString());
        } catch (Exception e) {
            fail(e.getMessage() != null ? e.getMessage() : e.toString());
        }
    }

    static void execute(String[] args) throws Exception {
        Map<String, String> flags = parseArgs(args);
        String action = flags.get("action");
        if (action == null || action.trim().isEmpty()) {
            throw new IllegalArgumentException("Missing required --action flag");
        }
        switch (action) {
            case "probe":
                handleProbe(flags);
                break;
            case "detect":
                handleDetect();
                break;
            case "detect-jdks":
                handleDetectJdks(flags);
                break;
            case "resolve-classpath":
                handleResolveClasspath(flags);
                break;
            case "preview":
                handlePreview(flags);
                break;
            case "materialize":
                handleMaterialize(flags);
                break;
            case "build":
                handleBuild(flags);
                break;
            case "boot":
                handleBoot(flags);
                break;
            case "stop":
                handleStop(flags);
                break;
            case "clean":
                handleClean(flags);
                break;
            case "read-logs":
                handleReadLogs(flags);
                break;
            default:
                throw new IllegalArgumentException("Unknown action: " + action);
        }
    }

    private static void handleProbe(Map<String, String> flags) throws Exception {
        String home = requireFlag(flags, "tomcat-home");
        Map<String, Object> info = ServerDetector.probe(new File(home));
        System.out.println(JsonUtil.stringify(info));
    }

    private static void handleDetect() {
        List<Map<String, Object>> servers = ServerDetector.detectAll();
        System.out.println(JsonUtil.stringify(servers));
    }

    private static void handleDetectJdks(Map<String, String> flags) {
        String projectRootRaw = flags.get("project-root");
        String dataDirRaw = flags.get("openidea-data-dir");
        String modulePathRaw = flags.get("module-path");
        File projectRoot = (projectRootRaw != null && !projectRootRaw.trim().isEmpty())
                ? new File(projectRootRaw.trim())
                : null;
        File dataDir = (dataDirRaw != null && !dataDirRaw.trim().isEmpty())
                ? new File(dataDirRaw.trim())
                : null;
        List<Map<String, Object>> jdks = ServerDetector.detectJdks(projectRoot, dataDir, modulePathRaw);
        System.out.println(JsonUtil.stringify(jdks));
    }

    private static void handleResolveClasspath(Map<String, String> flags) throws Exception {
        Map<String, Object> spec = readSpec(requireFlag(flags, "spec"));
        ClasspathResolver.Result resolved = ClasspathResolver.resolve(spec);
        System.out.println(JsonUtil.stringify(resolved.toMap()));
    }

    private static void handlePreview(Map<String, String> flags) throws Exception {
        Map<String, Object> spec = readSpec(requireFlag(flags, "spec"));
        PreparedConfig prep = prepareDocuments(spec, false);
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("serverXml", prep.serverXml);
        out.put("contextXml", prep.contextXml);
        out.put("contextFileName", prep.contextFileName);
        out.put("catalinaBase", prep.catalinaBase.getAbsolutePath());
        out.put("classesDirs", prep.classpath.classesDirs);
        out.put("jarFiles", prep.classpath.jarFiles);
        out.put("missingArtifacts", prep.classpath.missingArtifacts);
        System.out.println(JsonUtil.stringify(out));
    }

    private static void handleMaterialize(Map<String, String> flags) throws Exception {
        Map<String, Object> spec = readSpec(requireFlag(flags, "spec"));
        PreparedConfig prep = prepareDocuments(spec, true);
        materializeCatalinaBase(spec, prep);
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("catalinaBase", prep.catalinaBase.getAbsolutePath());
        out.put("serverXmlPath", new File(prep.catalinaBase, "conf/server.xml").getAbsolutePath());
        out.put("contextXmlPath", new File(prep.catalinaBase, "conf/Catalina/localhost/" + prep.contextFileName).getAbsolutePath());
        System.out.println(JsonUtil.stringify(out));
    }

    private static void handleBuild(Map<String, String> flags) throws Exception {
        Map<String, Object> spec = readSpec(requireFlag(flags, "spec"));
        String projectRoot = JsonUtil.str(spec, "projectRoot", "");
        String modulePath = JsonUtil.str(spec, "modulePath", ".");
        String mode = JsonUtil.str(spec, "beforeLaunchBuild", "auto");
        String effectiveMode = resolveBuildMode(mode, projectRoot);
        if ("none".equals(effectiveMode)) {
            Map<String, Object> out = new LinkedHashMap<String, Object>();
            out.put("ok", Boolean.TRUE);
            out.put("command", "");
            out.put("output", "No Maven/Gradle build configuration detected.");
            System.out.println(JsonUtil.stringify(out));
            return;
        }
        StringBuilder outputBuf = new StringBuilder();
        String cmdStr = runBeforeLaunchBuild(effectiveMode, projectRoot, modulePath, outputBuf);
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("ok", Boolean.TRUE);
        out.put("command", cmdStr);
        out.put("output", outputBuf.toString());
        System.out.println(JsonUtil.stringify(out));
    }

    private static void handleBoot(Map<String, String> flags) throws Exception {
        Map<String, Object> spec = readSpec(requireFlag(flags, "spec"));
        String configName = JsonUtil.str(spec, "configName", "SmartTomcat");
        String projectRoot = JsonUtil.str(spec, "projectRoot", "");
        String modulePath = JsonUtil.str(spec, "modulePath", ".");
        String beforeLaunchBuild = JsonUtil.str(spec, "beforeLaunchBuild", "none");
        int httpPort = JsonUtil.integer(spec, "httpPort", 8080);
        int sslPort = JsonUtil.integer(spec, "sslPort", 8443);
        boolean sslEnabled = JsonUtil.bool(spec, "sslEnabled", false);
        final int adminPort = JsonUtil.integer(spec, "adminPort", 8005);
        String contextPath = TomcatXmlUtil.normalizeContextPath(JsonUtil.str(spec, "contextPath", "/"));
        String appUrl = JsonUtil.str(spec, "appUrl", "").trim();
        if (appUrl.isEmpty()) {
            appUrl = (sslEnabled ? "https://localhost:" + sslPort : "http://localhost:" + httpPort)
                    + ("/".equals(contextPath) ? "/" : contextPath + "/");
        }

        System.out.println("[SmartTomcat] Configuration: " + configName);
        System.out.println("[SmartTomcat] Server Home:   " + JsonUtil.str(spec, "tomcatHome", ""));
        System.out.println("[SmartTomcat] Context Path:  " + contextPath);
        System.out.println("[SmartTomcat] Target URL:    " + appUrl);

        if (!"none".equals(beforeLaunchBuild) && !beforeLaunchBuild.isEmpty()) {
            String effectiveMode = resolveBuildMode(beforeLaunchBuild, projectRoot);
            if (!"none".equals(effectiveMode)) {
                runBeforeLaunchBuild(effectiveMode, projectRoot, modulePath, null);
            }
        }

        PreparedConfig prep = prepareDocuments(spec, true);
        System.out.println("[SmartTomcat] CATALINA_BASE: " + prep.catalinaBase.getAbsolutePath());
        System.out.println("[SmartTomcat] Mounted classes dirs: " + prep.classpath.classesDirs.size()
                + ", virtual JARs: " + prep.classpath.jarFiles.size());

        materializeCatalinaBase(spec, prep);

        long existingPid = readPidFile(prep.catalinaBase);
        if (existingPid > 0 && isTomcatPidAlive(existingPid)) {
            sendShutdownQuietly(new String[]{"127.0.0.1"}, adminPort, "SHUTDOWN");
            terminateTomcatPid(existingPid, 3000L);
            deletePidFileQuietly(prep.catalinaBase);
        }

        boolean openBrowser = JsonUtil.bool(spec, "openBrowser", false);
        int probePort = sslEnabled && sslPort > 0 ? sslPort : httpPort;
        if (openBrowser && probePort > 0) {
            startBrowserOpenerWhenReady(probePort, appUrl);
        }

        String jreHome = JsonUtil.str(spec, "jreHome", "").trim();
        if (jreHome.isEmpty()) {
            File projRootDir = !projectRoot.isEmpty() ? new File(projectRoot) : null;
            String dataDirRaw = JsonUtil.str(spec, "openIdeaDataDir", "").trim();
            File dataDirFile = !dataDirRaw.isEmpty() ? new File(dataDirRaw) : null;
            Map<String, Object> projectJdk = ServerDetector.resolveEffectiveProjectJdk(projRootDir, dataDirFile, modulePath);
            if (projectJdk != null) {
                String detectedHome = JsonUtil.str(projectJdk, "home", "").trim();
                if (!detectedHome.isEmpty()) {
                    jreHome = detectedHome;
                    System.out.println("[SmartTomcat] Using OpenIDEA Project JDK: "
                            + JsonUtil.str(projectJdk, "name", detectedHome)
                            + " (" + detectedHome + ")");
                }
            }
        } else {
            System.out.println("[SmartTomcat] Using Custom JRE: " + jreHome);
        }
        Map<String, String> envVars = JsonUtil.stringMap(spec, "envVars");
        Map<String, String> childEnvOverrides = JsonUtil.stringMap(spec, "childEnvOverrides");
        boolean passParentEnvs = JsonUtil.bool(spec, "passParentEnvs", true);
        boolean applyEnvInChild = JsonUtil.bool(spec, "applyEnvInChild", false);
        boolean debugChild = JsonUtil.bool(spec, "debugChild", false);

        String currentJavaHome = canonicalOrRaw(System.getProperty("java.home", ""));
        String normalizedJreHome = jreHome;
        if (!jreHome.isEmpty()) {
            File normalized = ServerDetector.normalizeJdkHome(new File(jreHome));
            if (normalized != null) {
                normalizedJreHome = normalized.getAbsolutePath();
            }
        }
        String canonicalJre = canonicalOrRaw(normalizedJreHome);
        String currentParentHome = "";
        if (!currentJavaHome.isEmpty()) {
            File curDir = new File(currentJavaHome);
            if ("jre".equalsIgnoreCase(curDir.getName()) && curDir.getParentFile() != null) {
                currentParentHome = canonicalOrRaw(curDir.getParentFile().getAbsolutePath());
            }
        }
        boolean matchesCurrentJava = !canonicalJre.isEmpty()
                && (canonicalJre.equals(currentJavaHome) || (!currentParentHome.isEmpty() && canonicalJre.equals(currentParentHome)));
        boolean customJre = !jreHome.isEmpty() && !matchesCurrentJava;
        boolean jdwpActive = isJdwpActive();

        boolean needsChildProcess = customJre
                || debugChild
                || (!jdwpActive && (!passParentEnvs || !childEnvOverrides.isEmpty()
                        || (applyEnvInChild && !envVars.isEmpty())));

        final File bootBase = prep.catalinaBase;
        final long launcherPid = currentPid();
        if (launcherPid > 0) {
            writePidFileQuietly(bootBase, launcherPid);
        }

        if (needsChildProcess) {
            try {
                runTomcatInChildProcess(spec, prep, jreHome, passParentEnvs, envVars, childEnvOverrides);
            } finally {
                deletePidFileIfMatches(bootBase, launcherPid);
            }
            return;
        }

        // In-process launch: preserves JDWP Debug & HotSwap attachment seamlessly.
        for (Map.Entry<String, String> e : envVars.entrySet()) {
            if (System.getenv(e.getKey()) == null && System.getProperty(e.getKey()) == null) {
                System.setProperty(e.getKey(), e.getValue());
            }
        }
        System.setProperty("catalina.home", prep.tomcatHome.getAbsolutePath());
        System.setProperty("catalina.base", prep.catalinaBase.getAbsolutePath());
        System.setProperty("java.io.tmpdir", new File(prep.catalinaBase, "temp").getAbsolutePath());
        File loggingProps = new File(prep.catalinaBase, "conf/logging.properties");
        if (loggingProps.isFile()) {
            System.setProperty("java.util.logging.config.file", loggingProps.getAbsolutePath());
            System.setProperty("java.util.logging.manager", "org.apache.juli.ClassLoaderLogManager");
        }

        Runtime.getRuntime().addShutdownHook(new Thread("smart-tomcat-shutdown") {
            @Override
            public void run() {
                sendShutdownQuietly(new String[]{"127.0.0.1"}, adminPort, "SHUTDOWN");
                deletePidFileIfMatches(bootBase, launcherPid);
            }
        });

        final StartupUrlTracker tracker = new StartupUrlTracker(contextPath, httpPort, sslEnabled, sslPort);
        final PrintStream origOut = System.out;
        final PrintStream origErr = System.err;
        try {
            LineObservingPrintStream outProxy = new LineObservingPrintStream(origOut, origOut, tracker);
            LineObservingPrintStream errProxy = new LineObservingPrintStream(origErr, origOut, tracker);
            System.setOut(outProxy);
            System.setErr(errProxy);
            Class<?> bootstrapClass = Class.forName("org.apache.catalina.startup.Bootstrap");
            Method mainMethod = bootstrapClass.getMethod("main", String[].class);
            mainMethod.invoke(null, (Object) new String[]{"start"});
            outProxy.flush();
            errProxy.flush();
        } finally {
            System.setOut(origOut);
            System.setErr(origErr);
            deletePidFileIfMatches(bootBase, launcherPid);
        }
    }

    private static boolean isJdwpActive() {
        String toolOpts = System.getenv("JAVA_TOOL_OPTIONS");
        if (toolOpts != null && toolOpts.toLowerCase(Locale.ROOT).contains("jdwp")) {
            return true;
        }
        try {
            for (String arg : java.lang.management.ManagementFactory.getRuntimeMXBean().getInputArguments()) {
                if (arg.toLowerCase(Locale.ROOT).contains("jdwp")) {
                    return true;
                }
            }
        } catch (Throwable ignored) {
        }
        return false;
    }

    private static void startBrowserOpenerWhenReady(final int port, final String url) {
        Thread opener = new Thread("smart-tomcat-browser-opener") {
            @Override
            public void run() {
                long deadline = System.currentTimeMillis() + 60000L;
                while (System.currentTimeMillis() < deadline) {
                    if (isLoopbackPortListening(port, 300)) {
                        try {
                            Thread.sleep(350L);
                        } catch (InterruptedException ignored) {
                            return;
                        }
                        openSystemBrowser(url);
                        return;
                    }
                    try {
                        Thread.sleep(400L);
                    } catch (InterruptedException ignored) {
                        return;
                    }
                }
            }
        };
        opener.setDaemon(true);
        opener.start();
    }

    private static void openSystemBrowser(String url) {
        try {
            String os = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
            if (os.contains("mac")) {
                new ProcessBuilder("open", url).start();
            } else if (os.contains("win")) {
                new ProcessBuilder("cmd", "/c", "start", "", url).start();
            } else {
                new ProcessBuilder("xdg-open", url).start();
            }
        } catch (Exception e) {
            System.err.println("[SmartTomcat] Failed to open browser: " + e.getMessage());
        }
    }

    static List<String> buildChildTomcatCommand(
            Map<String, Object> spec,
            PreparedConfig prep,
            String jreHome) {
        String javaBin = findJavaBinary(jreHome);
        boolean childIsJava9Plus = false;
        if (jreHome != null && !jreHome.trim().isEmpty()) {
            int releaseMajor = ServerDetector.probeJdkMajorVersion(new File(jreHome.trim()));
            if (releaseMajor > 0) {
                childIsJava9Plus = releaseMajor >= 9;
            } else {
                childIsJava9Plus = isJava9OrNewer(javaBin);
            }
        } else {
            childIsJava9Plus = isJava9OrNewer(javaBin);
        }

        List<String> cmd = new ArrayList<String>();
        cmd.add(javaBin);
        cmd.add("-XX:+IgnoreUnrecognizedVMOptions");
        if (JsonUtil.bool(spec, "debugChild", false)) {
            cmd.add(childIsJava9Plus
                    ? "-agentlib:jdwp=transport=dt_socket,server=y,suspend=y,address=127.0.0.1:0"
                    : "-agentlib:jdwp=transport=dt_socket,server=y,suspend=y,address=0");
        }
        if (childIsJava9Plus) {
            cmd.add("--add-opens=java.base/java.lang=ALL-UNNAMED");
            cmd.add("--add-opens=java.base/java.io=ALL-UNNAMED");
            cmd.add("--add-opens=java.base/java.util=ALL-UNNAMED");
            cmd.add("--add-opens=java.base/java.util.concurrent=ALL-UNNAMED");
            cmd.add("--add-opens=java.rmi/sun.rmi.transport=ALL-UNNAMED");
        }
        for (String opt : JsonUtil.stringList(spec, "vmOptionsList")) {
            if (!opt.trim().isEmpty()) {
                cmd.add(opt.trim());
            }
        }
        cmd.add("-Dcatalina.home=" + prep.tomcatHome.getAbsolutePath());
        cmd.add("-Dcatalina.base=" + prep.catalinaBase.getAbsolutePath());
        cmd.add("-Djava.io.tmpdir=" + new File(prep.catalinaBase, "temp").getAbsolutePath());
        File loggingProps = new File(prep.catalinaBase, "conf/logging.properties");
        if (loggingProps.isFile()) {
            cmd.add("-Djava.util.logging.config.file=" + loggingProps.getAbsolutePath());
            cmd.add("-Djava.util.logging.manager=org.apache.juli.ClassLoaderLogManager");
        }
        Set<String> cpEntries = new LinkedHashSet<String>();
        cpEntries.add(new File(prep.tomcatHome, "bin/bootstrap.jar").getAbsolutePath());
        cpEntries.add(new File(prep.tomcatHome, "bin/tomcat-juli.jar").getAbsolutePath());
        String projectRoot = JsonUtil.str(spec, "projectRoot", "");
        File rootDir = projectRoot.trim().isEmpty() ? null : new File(projectRoot.trim());
        for (String extra : JsonUtil.stringList(spec, "extraClasspath")) {
            String trimmed = extra == null ? "" : extra.trim();
            if (trimmed.isEmpty()) {
                continue;
            }
            File f = new File(trimmed);
            if (!f.isAbsolute() && rootDir != null) {
                f = new File(rootDir, trimmed);
            }
            cpEntries.add(f.getAbsolutePath());
        }
        StringBuilder cp = new StringBuilder();
        for (String entry : cpEntries) {
            if (cp.length() > 0) {
                cp.append(File.pathSeparator);
            }
            cp.append(entry);
        }
        cmd.add("-cp");
        cmd.add(cp.toString());
        cmd.add("org.apache.catalina.startup.Bootstrap");
        cmd.add("start");
        return cmd;
    }

    private static void runTomcatInChildProcess(
            Map<String, Object> spec,
            PreparedConfig prep,
            String jreHome,
            boolean passParentEnvs,
            Map<String, String> envVars,
            Map<String, String> envOverrides) throws Exception {
        List<String> cmd = buildChildTomcatCommand(spec, prep, jreHome);

        ProcessBuilder pb = new ProcessBuilder(cmd);
        pb.directory(prep.catalinaBase);
        pb.redirectErrorStream(true);
        if (!passParentEnvs) {
            String path = pb.environment().get("PATH");
            String sysRoot = pb.environment().get("SystemRoot");
            pb.environment().clear();
            if (path != null) {
                pb.environment().put("PATH", path);
            }
            if (sysRoot != null) {
                pb.environment().put("SystemRoot", sysRoot);
            }
        }
        if (!envVars.isEmpty()) {
            pb.environment().putAll(envVars);
        }
        if (!envOverrides.isEmpty()) {
            pb.environment().putAll(envOverrides);
        }
        final Process proc = pb.start();
        final int adminPort = JsonUtil.integer(spec, "adminPort", 8005);
        Thread hook = new Thread("smart-tomcat-child-shutdown") {
            @Override
            public void run() {
                sendShutdownQuietly(new String[]{"127.0.0.1"}, adminPort, "SHUTDOWN");
                proc.destroy();
            }
        };
        Runtime.getRuntime().addShutdownHook(hook);

        String contextPath = TomcatXmlUtil.normalizeContextPath(JsonUtil.str(spec, "contextPath", "/"));
        int httpPort = JsonUtil.integer(spec, "httpPort", 8080);
        boolean sslEnabled = JsonUtil.bool(spec, "sslEnabled", false);
        int sslPort = JsonUtil.integer(spec, "sslPort", 8443);
        StartupUrlTracker tracker = new StartupUrlTracker(contextPath, httpPort, sslEnabled, sslPort);

        try (BufferedReader reader = new BufferedReader(new InputStreamReader(proc.getInputStream(), StandardCharsets.UTF_8))) {
            String line;
            while ((line = reader.readLine()) != null) {
                System.out.println(line);
                for (String url : tracker.onLine(line)) {
                    System.out.println(url);
                }
            }
        }
        int code = proc.waitFor();
        try {
            Runtime.getRuntime().removeShutdownHook(hook);
        } catch (IllegalStateException ignored) {
        }
        if (code != 0) {
            System.exit(code);
        }
    }

    private static void handleStop(Map<String, String> flags) throws Exception {
        int port = Integer.parseInt(requireFlag(flags, "admin-port"));
        String cmd = flags.containsKey("shutdown-cmd") ? flags.get("shutdown-cmd") : "SHUTDOWN";
        int waitPort = flags.containsKey("wait-port") ? Integer.parseInt(flags.get("wait-port")) : 0;
        long timeoutMs = flags.containsKey("timeout-ms") ? Long.parseLong(flags.get("timeout-ms")) : 20000L;

        String rawBase = flags.get("catalina-base");
        File base = (rawBase != null && !rawBase.trim().isEmpty()) ? new File(rawBase.trim()) : null;
        String configuredAddress = null;
        long trackedPid = -1L;
        if (base != null) {
            assertNotTomcatInstallation(base);
            trackedPid = readPidFile(base);
            TomcatXmlUtil.ServerShutdownInfo shutInfo =
                    TomcatXmlUtil.readServerShutdownInfo(new File(base, "conf/server.xml"));
            if (!flags.containsKey("shutdown-cmd") && shutInfo.shutdown != null && !shutInfo.shutdown.trim().isEmpty()) {
                cmd = shutInfo.shutdown;
            }
            if (shutInfo.address != null && isLoopbackHost(shutInfo.address)) {
                configuredAddress = shutInfo.address;
            }
            if (shutInfo.port != null && shutInfo.port.intValue() > 0 && port <= 0) {
                port = shutInfo.port.intValue();
            }
        }

        List<String> hostList = new ArrayList<String>();
        if (configuredAddress != null) {
            hostList.add(configuredAddress);
        }
        if (!hostList.contains("127.0.0.1")) {
            hostList.add("127.0.0.1");
        }
        String[] hosts = hostList.toArray(new String[0]);

        boolean pidAliveBefore = trackedPid > 0 && isTomcatPidAlive(trackedPid);
        boolean portOpenBefore = waitPort > 0 && isLoopbackPortListening(waitPort, 200);
        long retryBudgetMs = (pidAliveBefore || portOpenBefore) ? 1500L : 250L;

        boolean shutdownSent = false;
        IOException lastShutdownError = null;
        if (port > 0) {
            try {
                sendShutdownAnyHost(hosts, port, cmd, retryBudgetMs);
                shutdownSent = true;
            } catch (IOException e) {
                lastShutdownError = e;
            }
        }

        boolean released = true;
        String method = "shutdown";
        boolean alreadyStopped = false;

        if (shutdownSent) {
            if (waitPort > 0) {
                released = waitForPortRelease("127.0.0.1", waitPort, timeoutMs);
            }
            if (trackedPid > 0 && isTomcatPidAlive(trackedPid)) {
                if (!waitForPidExit(trackedPid, Math.min(4000L, timeoutMs))) {
                    terminateTomcatPid(trackedPid, 3000L);
                }
            }
            if (base != null) {
                deletePidFileQuietly(base);
            }
        } else if (pidAliveBefore) {
            method = "pid";
            terminateTomcatPid(trackedPid, 4000L);
            if (waitPort > 0) {
                released = waitForPortRelease("127.0.0.1", waitPort, 5000L);
            }
            deletePidFileQuietly(base);
        } else if (waitPort <= 0 || !isLoopbackPortListening(waitPort, 250)) {
            method = "already-stopped";
            alreadyStopped = true;
            released = true;
            if (base != null) {
                deletePidFileQuietly(base);
            }
        } else {
            String detail = lastShutdownError != null && lastShutdownError.getMessage() != null
                    ? " (" + lastShutdownError.getMessage() + ")"
                    : "";
            throw new IllegalStateException("Tomcat admin port " + port
                    + " did not accept SHUTDOWN while application port " + waitPort
                    + " is still listening" + detail);
        }

        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("stopped", Boolean.TRUE);
        out.put("method", method);
        out.put("alreadyStopped", Boolean.valueOf(alreadyStopped));
        out.put("adminPort", Integer.valueOf(port));
        out.put("portReleased", Boolean.valueOf(released));
        System.out.println(JsonUtil.stringify(out));
    }

    static boolean waitForPortRelease(String host, int port, long timeoutMs) {
        long deadline = System.currentTimeMillis() + Math.max(500L, timeoutMs);
        while (System.currentTimeMillis() < deadline) {
            if (!isLoopbackPortListening(port, 250)) {
                return true;
            }
            try {
                Thread.sleep(200L);
            } catch (InterruptedException ignored) {
                return false;
            }
        }
        return !isLoopbackPortListening(port, 200);
    }

    static boolean isLoopbackPortListening(int port, int timeoutMs) {
        return isTcpListening("127.0.0.1", port, timeoutMs);
    }

    static boolean isLoopbackHost(String host) {
        String h = host == null ? "" : host.trim().toLowerCase(Locale.ROOT);
        return "127.0.0.1".equals(h) || "::1".equals(h) || "0:0:0:0:0:0:0:1".equals(h) || "localhost".equals(h);
    }

    static boolean isTcpListening(String host, int port, int timeoutMs) {
        try (Socket socket = new Socket()) {
            socket.connect(new InetSocketAddress(host, port), timeoutMs);
            return true;
        } catch (IOException ignored) {
            return false;
        }
    }

    private static void handleClean(Map<String, String> flags) throws Exception {
        File base = new File(requireFlag(flags, "catalina-base"));
        cleanCatalinaBaseDirs(base);
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("cleaned", Boolean.TRUE);
        out.put("catalinaBase", base.getAbsolutePath());
        System.out.println(JsonUtil.stringify(out));
    }

    static boolean hasTomcatBootstrapMarker(File dir) throws IOException {
        if (dir == null) {
            return false;
        }
        if (new File(dir, "bin/bootstrap.jar").exists()) {
            return true;
        }
        File resolved = FileUtil.resolveRealOrCanonical(dir).toFile();
        return new File(resolved, "bin/bootstrap.jar").exists();
    }

    static void assertNotTomcatInstallation(File dir) throws IOException {
        if (dir == null) {
            throw new IllegalArgumentException("Missing catalina-base directory");
        }
        if (hasTomcatBootstrapMarker(dir)) {
            throw new IllegalArgumentException(
                    "Refusing unsafe CATALINA_BASE containing bin/bootstrap.jar: " + dir);
        }
    }

    static void validateIsolatedCatalinaBase(File tomcatHome, File catalinaBase) throws IOException {
        if (tomcatHome == null || catalinaBase == null) {
            throw new IllegalArgumentException("Both tomcatHome and catalinaBase are required");
        }
        Path realHome = FileUtil.resolveRealOrCanonical(tomcatHome);
        Path realBase = FileUtil.resolveRealOrCanonical(catalinaBase);
        if (FileUtil.isSamePath(catalinaBase, tomcatHome)
                || realBase.startsWith(realHome)
                || realHome.startsWith(realBase)) {
            throw new IllegalArgumentException(
                    "Refusing CATALINA_BASE overlapping with CATALINA_HOME ("
                            + tomcatHome
                            + "): "
                            + catalinaBase);
        }
        assertNotTomcatInstallation(catalinaBase);
    }

    static void cleanCatalinaBaseDirs(File base) throws IOException {
        assertNotTomcatInstallation(base);
        for (String sub : Arrays.asList("work", "temp", "logs")) {
            FileUtil.deleteContentsWithin(base, sub);
        }
    }

    private static void handleReadLogs(Map<String, String> flags) throws Exception {
        File base = new File(requireFlag(flags, "catalina-base"));
        File logsDir = new File(base, "logs");
        boolean clear = "true".equalsIgnoreCase(flags.get("clear"));
        String requestedFile = flags.get("file");
        int tail = flags.containsKey("tail") ? Math.max(1, Integer.parseInt(flags.get("tail"))) : 300;

        if (clear) {
            assertNotTomcatInstallation(base);
            FileUtil.deleteContentsWithin(base, "logs");
            Map<String, Object> out = new LinkedHashMap<String, Object>();
            out.put("files", Collections.emptyList());
            out.put("selectedFile", "");
            out.put("content", "");
            System.out.println(JsonUtil.stringify(out));
            return;
        }

        List<String> files = listLogFiles(logsDir);
        String selected = (requestedFile != null && files.contains(requestedFile))
                ? requestedFile
                : (files.isEmpty() ? "" : files.get(0));
        String content = "";
        if (!selected.isEmpty()) {
            File target = new File(logsDir, selected);
            if (target.isFile()) {
                content = readTailLines(target, tail);
            }
        }

        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("files", files);
        out.put("selectedFile", selected);
        out.put("content", content);
        System.out.println(JsonUtil.stringify(out));
    }

    static List<String> listLogFiles(File logsDir) {
        if (!logsDir.isDirectory()) {
            return Collections.emptyList();
        }
        File[] children = logsDir.listFiles();
        if (children == null) {
            return Collections.emptyList();
        }
        List<File> files = new ArrayList<File>();
        for (File f : children) {
            if (f.isFile()) {
                files.add(f);
            }
        }
        Collections.sort(files, new Comparator<File>() {
            @Override
            public int compare(File a, File b) {
                int cmp = Long.compare(b.lastModified(), a.lastModified());
                return cmp != 0 ? cmp : a.getName().compareTo(b.getName());
            }
        });
        List<String> names = new ArrayList<String>(files.size());
        for (File f : files) {
            names.add(f.getName());
        }
        return names;
    }

    static String readTailLines(File file, int maxLines) throws IOException {
        final long MAX_TAIL_BYTES = 4L * 1024L * 1024L;
        final int CHUNK_SIZE = 8192;
        int limit = Math.max(1, maxLines);
        try (RandomAccessFile raf = new RandomAccessFile(file, "r")) {
            long fileLen = raf.length();
            if (fileLen == 0L) {
                return "";
            }
            long minPos = Math.max(0L, fileLen - MAX_TAIL_BYTES);
            long end = fileLen;
            long startOffset = minPos;
            int newlineCount = 0;
            byte[] chunk = new byte[CHUNK_SIZE];

            while (end > minPos) {
                long chunkStart = Math.max(minPos, end - CHUNK_SIZE);
                int toRead = (int) (end - chunkStart);
                raf.seek(chunkStart);
                raf.readFully(chunk, 0, toRead);
                boolean found = false;
                for (int i = toRead - 1; i >= 0; i--) {
                    if (chunk[i] == '\n') {
                        newlineCount++;
                        if (newlineCount == limit) {
                            startOffset = chunkStart + i + 1;
                            found = true;
                            break;
                        }
                    }
                }
                if (found) {
                    break;
                }
                end = chunkStart;
            }

            if (newlineCount < limit && minPos == 0L) {
                startOffset = 0L;
            }

            int tailLen = (int) (fileLen - startOffset);
            if (tailLen <= 0) {
                return "";
            }
            byte[] tailBytes = new byte[tailLen];
            raf.seek(startOffset);
            raf.readFully(tailBytes);

            int textOffset = 0;
            if (startOffset > 0L) {
                while (textOffset < tailBytes.length && (tailBytes[textOffset] & 0xC0) == 0x80) {
                    textOffset++;
                }
            }
            String text = new String(tailBytes, textOffset, tailBytes.length - textOffset, StandardCharsets.UTF_8);
            return text.indexOf('\r') >= 0 ? text.replace("\r\n", "\n") : text;
        }
    }

    static PreparedConfig prepareDocuments(Map<String, Object> spec, boolean materializeCert) throws Exception {
        File tomcatHome = new File(requireStr(spec, "tomcatHome"));
        if (!new File(tomcatHome, "bin/bootstrap.jar").isFile()) {
            throw new IllegalArgumentException("Invalid Tomcat Home (missing bin/bootstrap.jar): " + tomcatHome);
        }

        String rawCatalinaBase = JsonUtil.str(spec, "catalinaBase", "").trim();
        if (rawCatalinaBase.isEmpty()) {
            throw new IllegalArgumentException("Missing catalinaBase in SmartTomcat launch spec");
        }
        File catalinaBase = new File(rawCatalinaBase);
        validateIsolatedCatalinaBase(tomcatHome, catalinaBase);

        String projectRoot = JsonUtil.str(spec, "projectRoot", "");
        String docBaseRaw = requireStr(spec, "deploymentDir");
        File docBaseFile = new File(docBaseRaw);
        if (!docBaseFile.isAbsolute() && !projectRoot.isEmpty()) {
            docBaseFile = new File(projectRoot, docBaseRaw);
        }
        if (!docBaseFile.isDirectory()) {
            throw new IllegalArgumentException("Deployment directory does not exist: " + docBaseFile);
        }
        String docBase = docBaseFile.getCanonicalPath();

        int majorVersion = JsonUtil.integer(spec, "majorVersion", 0);
        if (majorVersion <= 0) {
            try {
                Map<String, Object> probed = ServerDetector.probe(tomcatHome);
                majorVersion = JsonUtil.integer(probed, "majorVersion", 9);
            } catch (Exception ignored) {
                majorVersion = 9;
            }
        }

        int httpPort = JsonUtil.integer(spec, "httpPort", 8080);
        int adminPort = JsonUtil.integer(spec, "adminPort", 8005);
        boolean ajpEnabled = JsonUtil.bool(spec, "ajpEnabled", false);
        int ajpPort = JsonUtil.integer(spec, "ajpPort", 8009);
        boolean sslEnabled = JsonUtil.bool(spec, "sslEnabled", false);
        int sslPort = JsonUtil.integer(spec, "sslPort", 8443);
        String sslKeystorePath = JsonUtil.str(spec, "sslKeystorePath", "").trim();
        String sslKeystorePass = JsonUtil.str(spec, "sslKeystorePass", "");
        String sslKeystoreType = "PKCS12";

        if (sslEnabled) {
            if (!sslKeystorePath.isEmpty()) {
                File ksFile = new File(sslKeystorePath);
                if (!ksFile.isAbsolute() && !projectRoot.isEmpty()) {
                    ksFile = new File(projectRoot, sslKeystorePath);
                }
                sslKeystorePath = ksFile.getAbsolutePath();
                if (sslKeystorePath.toLowerCase(Locale.ROOT).endsWith(".jks")) {
                    sslKeystoreType = "JKS";
                }
                if (sslKeystorePass.isEmpty()) {
                    sslKeystorePass = "changeit";
                }
            } else {
                File devKeystore = new File(catalinaBase, "conf/smarttomcat-dev.p12");
                sslKeystorePath = devKeystore.getAbsolutePath();
                if (sslKeystorePass.isEmpty()) {
                    sslKeystorePass = "changeit";
                }
                if (materializeCert && !devKeystore.isFile()) {
                    generateDevKeystore(devKeystore, sslKeystorePass);
                }
            }
        }

        String uriEncoding = JsonUtil.str(spec, "uriEncoding", "UTF-8");
        boolean reloadable = JsonUtil.bool(spec, "reloadable", true);
        boolean allowLinking = JsonUtil.bool(spec, "allowLinking", false);
        boolean cachingAllowed = JsonUtil.bool(spec, "cachingAllowed", true);
        int cacheMaxSize = JsonUtil.integer(spec, "cacheMaxSize", 102400);
        String contextPath = TomcatXmlUtil.normalizeContextPath(JsonUtil.str(spec, "contextPath", "/"));
        String contextFileName = TomcatXmlUtil.contextXmlBaseName(contextPath) + ".xml";

        String modulePath = JsonUtil.str(spec, "modulePath", ".");
        File projectConfDir = resolveProjectConfDir(projectRoot, modulePath);
        File sourceServerXml = new File(catalinaBase, "conf/server.xml");
        boolean preserveCustomConf = JsonUtil.bool(spec, "preserveCustomConf", false);
        if (!preserveCustomConf || !sourceServerXml.isFile()) {
            File projectServerXml = (projectConfDir != null && !overlapsTomcatHome(tomcatHome, projectConfDir))
                    ? new File(projectConfDir, "server.xml")
                    : null;
            if (projectServerXml != null && projectServerXml.isFile()) {
                sourceServerXml = projectServerXml;
            } else {
                sourceServerXml = new File(tomcatHome, "conf/server.xml");
            }
        }
        if (!sourceServerXml.isFile()) {
            throw new IllegalArgumentException("Missing conf/server.xml in " + tomcatHome);
        }
        String patchedServerXml = TomcatXmlUtil.patchServerXml(
                FileUtil.readText(sourceServerXml),
                httpPort,
                adminPort,
                ajpEnabled,
                ajpPort,
                sslEnabled,
                sslPort,
                sslKeystorePath,
                sslKeystorePass,
                sslKeystoreType,
                majorVersion,
                uriEncoding
        );

        File customContextXml = null;
        String customCtxPath = JsonUtil.str(spec, "contextXmlPath", "").trim();
        if (!customCtxPath.isEmpty()) {
            File f = new File(customCtxPath);
            if (!f.isAbsolute() && !projectRoot.isEmpty()) {
                f = new File(projectRoot, customCtxPath);
            }
            if (f.isFile()) {
                customContextXml = f;
            }
        } else {
            File localMetaInfContext = new File(docBaseFile, "META-INF/context_local.xml");
            File metaInfContext = new File(docBaseFile, "META-INF/context.xml");
            if (localMetaInfContext.isFile()) {
                customContextXml = localMetaInfContext;
            } else if (metaInfContext.isFile()) {
                customContextXml = metaInfContext;
            }
        }

        ClasspathResolver.Result classpath = ClasspathResolver.resolve(spec);
        String contextXml = TomcatXmlUtil.buildContextXml(
                majorVersion,
                contextPath,
                docBase,
                reloadable,
                allowLinking,
                cachingAllowed,
                cacheMaxSize,
                classpath.classesDirs,
                classpath.jarFiles,
                customContextXml
        );

        PreparedConfig prep = new PreparedConfig();
        prep.tomcatHome = tomcatHome;
        prep.catalinaBase = catalinaBase;
        prep.serverXml = patchedServerXml;
        prep.contextXml = contextXml;
        prep.contextFileName = contextFileName;
        prep.classpath = classpath;
        return prep;
    }

    private static void generateDevKeystore(File target, String password) {
        try {
            File parent = target.getParentFile();
            if (parent != null && !parent.exists()) {
                parent.mkdirs();
            }
            boolean windows = System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("win");
            String keytoolName = windows ? "keytool.exe" : "keytool";
            File keytool = new File(new File(System.getProperty("java.home", ""), "bin"), keytoolName);
            String bin = keytool.isFile() ? keytool.getAbsolutePath() : keytoolName;
            Process p = new ProcessBuilder(
                    bin,
                    "-genkeypair",
                    "-alias", "tomcat",
                    "-keyalg", "RSA",
                    "-keysize", "2048",
                    "-storetype", "PKCS12",
                    "-keystore", target.getAbsolutePath(),
                    "-storepass", password,
                    "-keypass", password,
                    "-dname", "CN=localhost, OU=SmartTomcat, O=OpenIDEA, L=Local, ST=Local, C=US",
                    "-validity", "3650"
            ).redirectErrorStream(true).start();
            try (BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
                while (r.readLine() != null) {
                    // Drain output
                }
            }
            p.waitFor();
        } catch (Exception e) {
            System.err.println("[SmartTomcat] Warning: could not auto-generate dev keystore: " + e.getMessage());
        }
    }

    static void materializeCatalinaBase(Map<String, Object> spec, PreparedConfig prep) throws IOException {
        File base = prep.catalinaBase;
        validateIsolatedCatalinaBase(prep.tomcatHome, base);
        boolean preserveCustomConf = JsonUtil.bool(spec, "preserveCustomConf", false);
        boolean deployTomcatApps = JsonUtil.bool(spec, "deployTomcatApps", false);
        boolean cleanWorkDir = JsonUtil.bool(spec, "cleanWorkDir", false);

        for (String sub : Arrays.asList("conf", "conf/Catalina/localhost", "logs", "temp", "work", "webapps")) {
            File d = new File(base, sub);
            if (!d.exists() && !d.mkdirs()) {
                throw new IOException("Failed to create CATALINA_BASE directory: " + d);
            }
        }

        File targetConf = new File(base, "conf");
        if (!preserveCustomConf || !new File(targetConf, "server.xml").isFile()) {
            String projectRoot = JsonUtil.str(spec, "projectRoot", "");
            String modulePath = JsonUtil.str(spec, "modulePath", ".");
            File projectConfDir = resolveProjectConfDir(projectRoot, modulePath);
            if (projectConfDir != null && !overlapsTomcatHome(prep.tomcatHome, projectConfDir)) {
                if (!projectConfDir.isDirectory() || isDirectoryEmpty(projectConfDir)) {
                    if (!projectConfDir.exists() && !projectConfDir.mkdirs()) {
                        throw new IOException("Failed to create project SmartTomcat conf directory: " + projectConfDir);
                    }
                    FileUtil.copyDirectory(new File(prep.tomcatHome, "conf"), projectConfDir);
                }
                FileUtil.copyDirectory(projectConfDir, targetConf);
            } else {
                FileUtil.copyDirectory(new File(prep.tomcatHome, "conf"), targetConf);
            }
        }

        File localhostDir = new File(base, "conf/Catalina/localhost");
        if (!deployTomcatApps) {
            Path safeLocalhost = FileUtil.resolveSafeSubdirectory(base, "conf", "Catalina", "localhost");
            if (safeLocalhost != null) {
                try (DirectoryStream<Path> stream = Files.newDirectoryStream(safeLocalhost)) {
                    for (Path child : stream) {
                        BasicFileAttributes attrs = Files.readAttributes(child, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
                        if (attrs.isSymbolicLink() || !attrs.isRegularFile()) {
                            continue;
                        }
                        Path realChild = child.toRealPath();
                        String fileName = child.getFileName() != null ? child.getFileName().toString() : "";
                        if (FileUtil.isPathStrictlyInsideBoundary(safeLocalhost, realChild)
                                && fileName.toLowerCase(Locale.ROOT).endsWith(".xml")) {
                            Files.deleteIfExists(realChild);
                        }
                    }
                }
            }
        }
        if (deployTomcatApps) {
            File srcWebapps = new File(prep.tomcatHome, "webapps");
            if (srcWebapps.isDirectory()) {
                FileUtil.copyDirectory(srcWebapps, new File(base, "webapps"));
            }
        }

        if (cleanWorkDir) {
            FileUtil.deleteContentsWithin(base, "work");
        } else {
            cleanWorkDirPreservingSessions(base);
        }

        FileUtil.writeTextIfChanged(new File(base, "conf/server.xml"), prep.serverXml);
        FileUtil.writeTextIfChanged(new File(localhostDir, prep.contextFileName), prep.contextXml);
    }

    static File resolveProjectConfDir(String projectRoot, String modulePath) {
        if (projectRoot == null || projectRoot.trim().isEmpty()) {
            return null;
        }
        File rootDir = new File(projectRoot.trim());
        String rawMod = modulePath == null ? "" : modulePath.trim().replace('\\', '/');
        while (rawMod.endsWith("/")) {
            rawMod = rawMod.substring(0, rawMod.length() - 1);
        }
        String moduleName;
        if (!rawMod.isEmpty() && !".".equals(rawMod)) {
            int slash = rawMod.lastIndexOf('/');
            moduleName = slash >= 0 ? rawMod.substring(slash + 1) : rawMod;
        } else {
            moduleName = rootDir.getName();
        }
        String safeModule = sanitizeFolderName(moduleName);
        return new File(new File(new File(rootDir, ".smarttomcat"), safeModule), "conf");
    }

    private static String sanitizeFolderName(String raw) {
        if (raw == null || raw.trim().isEmpty()) {
            return "default";
        }
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < raw.length(); i++) {
            char c = raw.charAt(i);
            if ((c >= 'a' && c <= 'z')
                    || (c >= 'A' && c <= 'Z')
                    || (c >= '0' && c <= '9')
                    || c == '.'
                    || c == '_'
                    || c == '-') {
                sb.append(c);
            } else {
                sb.append('_');
            }
        }
        String out = sb.toString();
        if (out.isEmpty() || ".".equals(out) || "..".equals(out)) {
            return "default";
        }
        return out;
    }

    private static boolean overlapsTomcatHome(File tomcatHome, File dir) {
        if (tomcatHome == null || dir == null) {
            return false;
        }
        try {
            Path realHome = FileUtil.resolveRealOrCanonical(tomcatHome);
            Path realDir = FileUtil.resolveRealOrCanonical(dir);
            return FileUtil.isSamePath(dir, tomcatHome)
                    || realDir.startsWith(realHome)
                    || realHome.startsWith(realDir);
        } catch (IOException ignored) {
            return false;
        }
    }

    private static boolean isDirectoryEmpty(File dir) {
        if (dir == null || !dir.isDirectory()) {
            return false;
        }
        String[] entries = dir.list();
        return entries == null || entries.length == 0;
    }

    static void cleanWorkDirPreservingSessions(File catalinaBase) {
        if (catalinaBase == null) {
            return;
        }
        try {
            Path safeWorkLocalhost = FileUtil.resolveSafeSubdirectory(catalinaBase, "work", "Catalina", "localhost");
            if (safeWorkLocalhost == null) {
                return;
            }
            deleteNonSessionFilesRecursively(safeWorkLocalhost, safeWorkLocalhost);
        } catch (IOException ignored) {
        }
    }

    private static void deleteNonSessionFilesRecursively(Path dir, Path cleanupRoot) {
        try {
            if (!Files.exists(dir, LinkOption.NOFOLLOW_LINKS)
                    || Files.isSymbolicLink(dir)
                    || !Files.isDirectory(dir, LinkOption.NOFOLLOW_LINKS)) {
                return;
            }
            Path realDir = dir.toRealPath();
            if (!FileUtil.isPathStrictlyInsideBoundary(cleanupRoot, realDir)) {
                return;
            }
            try (DirectoryStream<Path> stream = Files.newDirectoryStream(realDir)) {
                for (Path child : stream) {
                    BasicFileAttributes attrs = Files.readAttributes(child, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
                    if (attrs.isSymbolicLink()) {
                        continue;
                    }
                    Path realChild = child.toRealPath();
                    if (!FileUtil.isPathStrictlyInsideBoundary(cleanupRoot, realChild)) {
                        continue;
                    }
                    if (attrs.isDirectory()) {
                        deleteNonSessionFilesRecursively(realChild, cleanupRoot);
                    } else if (attrs.isRegularFile()) {
                        String name = child.getFileName() != null ? child.getFileName().toString() : "";
                        if (!name.toLowerCase(Locale.ROOT).endsWith(".ser")) {
                            Files.deleteIfExists(realChild);
                        }
                    }
                }
            }
        } catch (IOException ignored) {
        }
    }

    static final class StartupUrlTracker {
        private static final Pattern HTTP_NIO = Pattern.compile("http-nio-(\\d+)");
        private static final Pattern HTTPS_NIO = Pattern.compile("https-jsse-nio-(\\d+)");

        private final String contextPath;
        private final int configuredHttpPort;
        private final boolean sslEnabled;
        private final int configuredSslPort;
        private final List<String> httpPorts = new ArrayList<String>();
        private final List<String> httpsPorts = new ArrayList<String>();
        private boolean printed;

        StartupUrlTracker(String contextPath, int configuredHttpPort, boolean sslEnabled, int configuredSslPort) {
            this.contextPath = TomcatXmlUtil.normalizeContextPath(contextPath);
            this.configuredHttpPort = configuredHttpPort;
            this.sslEnabled = sslEnabled;
            this.configuredSslPort = configuredSslPort;
        }

        synchronized List<String> onLine(String line) {
            if (printed || line == null) {
                return Collections.emptyList();
            }
            if (line.trim().startsWith("at ")) {
                return Collections.emptyList();
            }
            Matcher httpMatcher = HTTP_NIO.matcher(line);
            if (httpMatcher.find()) {
                String p = httpMatcher.group(1);
                if (!httpPorts.contains(p)) {
                    httpPorts.add(p);
                }
                return Collections.emptyList();
            }
            Matcher httpsMatcher = HTTPS_NIO.matcher(line);
            if (httpsMatcher.find()) {
                String p = httpsMatcher.group(1);
                if (!httpsPorts.contains(p)) {
                    httpsPorts.add(p);
                }
                return Collections.emptyList();
            }
            if (line.contains("org.apache.catalina.startup.Catalina start")
                    || line.contains("org.apache.catalina.startup.Catalina.start")) {
                if (httpPorts.isEmpty() && httpsPorts.isEmpty()) {
                    if (configuredHttpPort > 0) {
                        httpPorts.add(Integer.toString(configuredHttpPort));
                    }
                    if (sslEnabled && configuredSslPort > 0) {
                        httpsPorts.add(Integer.toString(configuredSslPort));
                    }
                }
                List<String> urls = new ArrayList<String>();
                String pathSuffix = "/".equals(contextPath) ? "/" : contextPath + "/";
                for (String p : httpPorts) {
                    String hostPart = "80".equals(p) ? "localhost" : "localhost:" + p;
                    urls.add("http://" + hostPart + pathSuffix);
                }
                for (String p : httpsPorts) {
                    String hostPart = "443".equals(p) ? "localhost" : "localhost:" + p;
                    urls.add("https://" + hostPart + pathSuffix);
                }
                printed = true;
                return urls;
            }
            return Collections.emptyList();
        }
    }

    private static final class LineObservingPrintStream extends PrintStream {
        private final PrintStream urlSink;
        private final StartupUrlTracker tracker;
        private final ByteArrayOutputStream lineBuf = new ByteArrayOutputStream();

        LineObservingPrintStream(PrintStream delegate, PrintStream urlSink, StartupUrlTracker tracker) {
            super(delegate, true);
            this.urlSink = urlSink;
            this.tracker = tracker;
        }

        @Override
        public synchronized void write(int b) {
            super.write(b);
            if (b == '\n') {
                dispatchBufferedLine();
            } else if (b != '\r') {
                lineBuf.write(b);
            }
        }

        @Override
        public synchronized void write(byte[] buf, int off, int len) {
            super.write(buf, off, len);
            if (buf == null) {
                return;
            }
            for (int i = off; i < off + len; i++) {
                byte b = buf[i];
                if (b == '\n') {
                    dispatchBufferedLine();
                } else if (b != '\r') {
                    lineBuf.write(b);
                }
            }
        }

        @Override
        public synchronized void flush() {
            if (lineBuf.size() > 0) {
                dispatchBufferedLine();
            }
            super.flush();
        }

        private void dispatchBufferedLine() {
            byte[] bytes = lineBuf.toByteArray();
            lineBuf.reset();
            String line = new String(bytes, StandardCharsets.UTF_8);
            for (String url : tracker.onLine(line)) {
                urlSink.println(url);
            }
        }
    }

    private static String resolveBuildMode(String mode, String projectRoot) {
        if ("maven-compile".equals(mode) || "gradle-classes".equals(mode)) {
            return mode;
        }
        if ("auto".equals(mode) && projectRoot != null && !projectRoot.isEmpty()) {
            File root = new File(projectRoot);
            if (new File(root, "pom.xml").isFile()) {
                return "maven-compile";
            }
            if (new File(root, "build.gradle").isFile() || new File(root, "build.gradle.kts").isFile()) {
                return "gradle-classes";
            }
        }
        return "none";
    }

    private static String runBeforeLaunchBuild(
            String mode,
            String projectRoot,
            String modulePath,
            StringBuilder captured) throws Exception {
        if (projectRoot == null || projectRoot.isEmpty()) {
            return "";
        }
        File root = new File(projectRoot);
        if (!root.isDirectory()) {
            return "";
        }
        boolean windows = System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("win");
        List<String> cmd = new ArrayList<String>();
        if ("maven-compile".equals(mode)) {
            File wrapper = new File(root, windows ? "mvnw.cmd" : "mvnw");
            if (wrapper.isFile()) {
                if (windows) {
                    cmd.add("cmd");
                    cmd.add("/c");
                    cmd.add(wrapper.getAbsolutePath());
                } else {
                    cmd.add(wrapper.canExecute() ? wrapper.getAbsolutePath() : "sh");
                    if (!wrapper.canExecute()) {
                        cmd.add(wrapper.getAbsolutePath());
                    }
                }
            } else {
                cmd.add(windows ? "mvn.cmd" : "mvn");
            }
            if (modulePath != null && !modulePath.isEmpty() && !".".equals(modulePath)) {
                cmd.add("-pl");
                cmd.add(modulePath);
                cmd.add("-am");
            }
            cmd.add("compile");
        } else if ("gradle-classes".equals(mode)) {
            File wrapper = new File(root, windows ? "gradlew.bat" : "gradlew");
            if (wrapper.isFile()) {
                if (windows) {
                    cmd.add("cmd");
                    cmd.add("/c");
                    cmd.add(wrapper.getAbsolutePath());
                } else {
                    cmd.add(wrapper.canExecute() ? wrapper.getAbsolutePath() : "sh");
                    if (!wrapper.canExecute()) {
                        cmd.add(wrapper.getAbsolutePath());
                    }
                }
            } else {
                cmd.add(windows ? "gradle.bat" : "gradle");
            }
            cmd.add("classes");
        } else {
            return "";
        }

        String cmdLine = joinArgs(cmd);
        if (captured == null) {
            System.out.println("[SmartTomcat] Before launch build: " + cmdLine);
        }
        ProcessBuilder pb = new ProcessBuilder(cmd);
        pb.directory(root);
        pb.redirectErrorStream(true);
        Process p = pb.start();
        try (BufferedReader reader = new BufferedReader(new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
            String line;
            while ((line = reader.readLine()) != null) {
                if (captured != null) {
                    captured.append(line).append('\n');
                } else {
                    System.out.println(line);
                }
            }
        }
        int exit = p.waitFor();
        if (exit != 0) {
            throw new IllegalStateException("Before-launch build failed with exit code " + exit
                    + (captured != null && captured.length() > 0 ? ":\n" + captured : ""));
        }
        return cmdLine;
    }

    static void sendShutdownWithRetry(String host, int port, String command, long retryMs) throws IOException {
        sendShutdownAnyHost(new String[]{host}, port, command, retryMs);
    }

    static void sendShutdownAnyHost(String[] hosts, int port, String command, long retryMs) throws IOException {
        long deadline = System.currentTimeMillis() + Math.max(0L, retryMs);
        IOException lastErr = null;
        while (true) {
            for (String h : hosts) {
                if (h == null || h.trim().isEmpty()) {
                    continue;
                }
                try {
                    sendShutdown(h, port, command);
                    return;
                } catch (IOException e) {
                    lastErr = e;
                }
            }
            if (System.currentTimeMillis() >= deadline) {
                throw lastErr != null ? lastErr : new IOException("Connection refused on port " + port);
            }
            try {
                Thread.sleep(200L);
            } catch (InterruptedException ignored) {
                throw lastErr != null ? lastErr : new IOException("Interrupted");
            }
        }
    }

    static void sendShutdown(String host, int port, String command) throws IOException {
        try (Socket socket = new Socket()) {
            socket.connect(new InetSocketAddress(host, port), 1500);
            OutputStream out = socket.getOutputStream();
            out.write((command + "\r\n").getBytes(StandardCharsets.UTF_8));
            out.flush();
        }
    }

    private static void sendShutdownQuietly(String[] hosts, int port, String command) {
        for (String h : hosts) {
            try {
                sendShutdown(h, port, command);
                return;
            } catch (Exception ignored) {
            }
        }
    }

    private static long currentPid() {
        try {
            String name = ManagementFactory.getRuntimeMXBean().getName();
            int at = name.indexOf('@');
            if (at > 0) {
                return Long.parseLong(name.substring(0, at));
            }
        } catch (Exception ignored) {
        }
        return -1L;
    }

    private static File pidFile(File base) {
        return new File(base, "smarttomcat.pid");
    }

    private static void writePidFileQuietly(File base, long pid) {
        if (base == null || pid <= 1L) {
            return;
        }
        try {
            FileUtil.writeText(pidFile(base), pid + "\n");
        } catch (Exception ignored) {
        }
    }

    private static long readPidFile(File base) {
        if (base == null) {
            return -1L;
        }
        File f = pidFile(base);
        if (!f.isFile()) {
            return -1L;
        }
        try {
            String raw = FileUtil.readText(f).trim();
            long pid = Long.parseLong(raw);
            return (pid > 1L && pid != currentPid()) ? pid : -1L;
        } catch (Exception ignored) {
            return -1L;
        }
    }

    private static void deletePidFileQuietly(File base) {
        if (base == null) {
            return;
        }
        try {
            File f = pidFile(base);
            if (f.isFile()) {
                f.delete();
            }
        } catch (Exception ignored) {
        }
    }

    private static void deletePidFileIfMatches(File base, long expectedPid) {
        if (base == null || expectedPid <= 1L) {
            return;
        }
        try {
            File f = pidFile(base);
            if (f.isFile() && Long.toString(expectedPid).equals(FileUtil.readText(f).trim())) {
                f.delete();
            }
        } catch (Exception ignored) {
        }
    }

    static boolean isTomcatPidAlive(long pid) {
        if (pid <= 1L || pid == currentPid()) {
            return false;
        }
        boolean windows = System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("win");
        try {
            if (windows) {
                Process p = new ProcessBuilder("tasklist", "/FI", "PID eq " + pid, "/NH")
                        .redirectErrorStream(true).start();
                String out = readProcessOutput(p);
                p.waitFor();
                return out.contains(Long.toString(pid)) && out.toLowerCase(Locale.ROOT).contains("java");
            }
            Process p = new ProcessBuilder("ps", "-p", Long.toString(pid), "-o", "command=")
                    .redirectErrorStream(true).start();
            String out = readProcessOutput(p);
            int code = p.waitFor();
            return code == 0 && (out.contains("SmartTomcatLauncher")
                    || out.contains("org.apache.catalina.startup.Bootstrap")
                    || out.contains("catalina.base"));
        } catch (Exception ignored) {
            return false;
        }
    }

    private static boolean waitForPidExit(long pid, long waitMs) {
        long deadline = System.currentTimeMillis() + Math.max(200L, waitMs);
        while (System.currentTimeMillis() < deadline) {
            if (!isTomcatPidAlive(pid)) {
                return true;
            }
            try {
                Thread.sleep(150L);
            } catch (InterruptedException ignored) {
                return !isTomcatPidAlive(pid);
            }
        }
        return !isTomcatPidAlive(pid);
    }

    private static void terminateTomcatPid(long pid, long waitMs) {
        if (!isTomcatPidAlive(pid)) {
            return;
        }
        boolean windows = System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("win");
        try {
            if (windows) {
                new ProcessBuilder("taskkill", "/PID", Long.toString(pid), "/T").start().waitFor();
                if (!waitForPidExit(pid, waitMs) && isTomcatPidAlive(pid)) {
                    new ProcessBuilder("taskkill", "/PID", Long.toString(pid), "/T", "/F").start().waitFor();
                }
            } else {
                new ProcessBuilder("kill", "-TERM", Long.toString(pid)).start().waitFor();
                if (!waitForPidExit(pid, waitMs) && isTomcatPidAlive(pid)) {
                    new ProcessBuilder("kill", "-KILL", Long.toString(pid)).start().waitFor();
                    waitForPidExit(pid, 1500L);
                }
            }
        } catch (Exception ignored) {
        }
    }

    private static String readProcessOutput(Process p) throws IOException {
        StringBuilder sb = new StringBuilder();
        try (BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
            String line;
            while ((line = r.readLine()) != null) {
                sb.append(line).append('\n');
            }
        }
        return sb.toString();
    }

    private static String findJavaBinary(String jreHome) {
        boolean windows = System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("win");
        String exe = windows ? "java.exe" : "java";
        if (jreHome != null && !jreHome.trim().isEmpty()) {
            File normalized = ServerDetector.normalizeJdkHome(new File(jreHome.trim()));
            File base = normalized != null ? normalized : new File(jreHome.trim());
            File candidate = new File(new File(base, "bin"), exe);
            if (candidate.isFile()) {
                return candidate.getAbsolutePath();
            }
        }
        File current = new File(new File(System.getProperty("java.home", ""), "bin"), exe);
        return current.isFile() ? current.getAbsolutePath() : exe;
    }

    private static boolean isJava9OrNewer(String javaBin) {
        try {
            Process p = new ProcessBuilder(javaBin, "-version").redirectErrorStream(true).start();
            try (BufferedReader r = new BufferedReader(new InputStreamReader(p.getInputStream(), StandardCharsets.UTF_8))) {
                String line;
                boolean detected9Plus = false;
                while ((line = r.readLine()) != null) {
                    if (line.contains("version \"")) {
                        detected9Plus = !line.contains("\"1.");
                        break;
                    }
                }
                while (r.readLine() != null) {
                    // Drain remaining output
                }
                p.waitFor();
                return detected9Plus;
            }
        } catch (Exception ignored) {
        }
        return false;
    }

    private static Map<String, Object> readSpec(String specPath) throws IOException {
        File f = new File(specPath);
        if (!f.isFile()) {
            throw new IllegalArgumentException("Launch spec file not found: " + specPath);
        }
        return JsonUtil.parseObject(FileUtil.readText(f));
    }

    private static Map<String, String> parseArgs(String[] args) {
        Map<String, String> out = new LinkedHashMap<String, String>();
        for (int i = 0; i < args.length; i++) {
            String a = args[i];
            if (a.startsWith("--")) {
                String key = a.substring(2);
                int eq = key.indexOf('=');
                if (eq >= 0) {
                    out.put(key.substring(0, eq), key.substring(eq + 1));
                } else if (i + 1 < args.length && !args[i + 1].startsWith("--")) {
                    out.put(key, args[++i]);
                } else {
                    out.put(key, "true");
                }
            }
        }
        return out;
    }

    private static String requireFlag(Map<String, String> flags, String key) {
        String val = flags.get(key);
        if (val == null || val.trim().isEmpty()) {
            throw new IllegalArgumentException("Missing required --" + key + " flag");
        }
        return val.trim();
    }

    private static String requireStr(Map<String, Object> map, String key) {
        String val = JsonUtil.str(map, key, "").trim();
        if (val.isEmpty()) {
            throw new IllegalArgumentException("Missing required field: " + key);
        }
        return val;
    }

    private static String canonicalOrRaw(String path) {
        if (path == null || path.isEmpty()) {
            return "";
        }
        try {
            return new File(path).getCanonicalPath();
        } catch (Exception ignored) {
            return path;
        }
    }

    private static String joinArgs(List<String> args) {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < args.size(); i++) {
            if (i > 0) {
                sb.append(' ');
            }
            sb.append(args.get(i));
        }
        return sb.toString();
    }

    private static void fail(String message) {
        System.err.println("[SmartTomcat] Error: " + message);
        System.exit(1);
    }

    public static final class PreparedConfig {
        public File tomcatHome;
        public File catalinaBase;
        public String serverXml;
        public String contextXml;
        public String contextFileName;
        public ClasspathResolver.Result classpath;
    }
}
