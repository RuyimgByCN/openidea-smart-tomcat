package io.openidea.smarttomcat;

import java.io.BufferedReader;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStreamReader;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

/**
 * Self-tests for the SmartTomcat pure-Java 8 launcher.
 */
public final class SmartTomcatLauncherTest {

    public static void main(String[] args) throws Exception {
        testJsonRoundTrip();
        testServerProbeAndTomeeDetection();
        testXmlPatchingAjpSslAndContextOptions();
        testClasspathResolver();
        testMaterializeAndCleanSafetyGuard();
        testRejectsCatalinaBaseAliasingHomeAndCopyAliases();
        testTcpShutdownAndPortRelease();
        testStopAlreadyStoppedAndServerShutdownInfo();
        testDetectOpenIdeaJdks();
        testChildTomcatCommandAddOpensByJdkVersion();
        testOpenIdeaModuleInlineAndAutoJdkResolution();
        testUpstreamServerXmlContextLocalWorkSessionsExtraCpAndStartupUrl();
        testTailLinesAndIncrementalCopy();
        testWorkCleanupRefusesSymlinksAndPreservesOutsideTargets();
        System.out.println("All SmartTomcatLauncherTest assertions passed.");
    }

    private static void testJsonRoundTrip() {
        Map<String, Object> obj = new LinkedHashMap<String, Object>();
        obj.put("name", "Tomcat \"10\"");
        obj.put("port", Integer.valueOf(8080));
        obj.put("enabled", Boolean.TRUE);
        obj.put("list", Arrays.asList("a", "b"));
        String json = JsonUtil.stringify(obj);
        Map<String, Object> parsed = JsonUtil.parseObject(json);
        assertEq("Tomcat \"10\"", JsonUtil.str(parsed, "name", ""));
        assertEq(8080, JsonUtil.integer(parsed, "port", 0));
        assertTrue(JsonUtil.bool(parsed, "enabled", false));
        assertEq(Arrays.asList("a", "b"), JsonUtil.stringList(parsed, "list"));
    }

    private static void testServerProbeAndTomeeDetection() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-probe-test").toFile();
        try {
            File bin = new File(tmp, "bin");
            File conf = new File(tmp, "conf");
            File lib = new File(tmp, "lib");
            bin.mkdirs();
            conf.mkdirs();
            lib.mkdirs();

            FileUtil.writeText(new File(bin, "bootstrap.jar"), "stub");
            FileUtil.writeText(new File(conf, "server.xml"),
                    "<Server port=\"8005\" shutdown=\"SHUTDOWN\">"
                            + "<Service name=\"Catalina\">"
                            + "<Connector port=\"8080\" protocol=\"HTTP/1.1\"/>"
                            + "<Connector port=\"8443\" protocol=\"HTTP/1.1\" SSLEnabled=\"true\" scheme=\"https\"/>"
                            + "<Connector port=\"8009\" protocol=\"AJP/1.3\"/>"
                            + "</Service></Server>");

            try (ZipOutputStream zos = new ZipOutputStream(new FileOutputStream(new File(lib, "catalina.jar")))) {
                zos.putNextEntry(new ZipEntry("org/apache/catalina/util/ServerInfo.properties"));
                zos.write("server.info=Apache Tomcat/10.1.28\nserver.number=10.1.28.0\n".getBytes(StandardCharsets.UTF_8));
                zos.closeEntry();
            }

            Map<String, Object> info = ServerDetector.probe(tmp);
            assertEq("10.1.28", JsonUtil.str(info, "version", ""));
            assertEq("Tomcat 10.1.28", JsonUtil.str(info, "name", ""));
            assertEq(10, JsonUtil.integer(info, "majorVersion", 0));
            assertEq(false, JsonUtil.bool(info, "isTomee", true));
            assertEq(8080, JsonUtil.integer(info, "defaultHttpPort", 0));
            assertEq(8005, JsonUtil.integer(info, "defaultAdminPort", 0));
            assertEq(8443, JsonUtil.integer(info, "defaultHttpsPort", 0));
            assertEq(8009, JsonUtil.integer(info, "defaultAjpPort", 0));

            FileUtil.writeText(new File(lib, "tomee-catalina-9.1.0.jar"), "stub");
            Map<String, Object> tomeeInfo = ServerDetector.probe(tmp);
            assertEq(true, JsonUtil.bool(tomeeInfo, "isTomee", false));
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testXmlPatchingAjpSslAndContextOptions() throws Exception {
        // Default Tomcat server.xml has no uncommented SSL or AJP connector; verify insertion for Tomcat 9+ and Tomcat 7
        String rawServer = "<Server port=\"8005\" shutdown=\"SHUTDOWN\">"
                + "<Service name=\"Catalina\">"
                + "<Connector port=\"8080\" protocol=\"HTTP/1.1\"/>"
                + "<Engine name=\"Catalina\" defaultHost=\"localhost\"/>"
                + "</Service></Server>";

        String patched9 = TomcatXmlUtil.patchServerXml(
                rawServer,
                9090,
                9005,
                true,
                9009,
                true,
                9443,
                "/tmp/dev.p12",
                "secret",
                "PKCS12",
                10,
                "UTF-8"
        );
        assertTrue(patched9.contains("port=\"9005\""));
        assertTrue(patched9.contains("port=\"9090\""));
        assertTrue(patched9.contains("AJP/1.3"));
        assertTrue(patched9.contains("port=\"9009\""));
        assertTrue(patched9.contains("SSLEnabled=\"true\""));
        assertTrue(patched9.contains("SSLHostConfig"));
        assertTrue(patched9.contains("certificateKeystoreFile=\"/tmp/dev.p12\""));

        String patched7 = TomcatXmlUtil.patchServerXml(
                rawServer,
                8080,
                8005,
                false,
                8009,
                true,
                8443,
                "/tmp/dev.jks",
                "changeit",
                "JKS",
                7,
                "UTF-8"
        );
        assertTrue(patched7.contains("keystoreFile=\"/tmp/dev.jks\""));
        assertTrue(!patched7.contains("AJP/1.3"));

        assertEq("ROOT", TomcatXmlUtil.contextXmlBaseName("/"));
        assertEq("demo", TomcatXmlUtil.contextXmlBaseName("/demo"));
        assertEq("api#v1", TomcatXmlUtil.contextXmlBaseName("/api/v1/"));

        File tmp = Files.createTempDirectory("smart-tomcat-xml-test").toFile();
        try {
            File metaCtx = new File(tmp, "context.xml");
            FileUtil.writeText(metaCtx,
                    "<Context crossContext=\"true\"><Resource name=\"jdbc/app\" auth=\"Container\"/></Context>");

            String ctx9 = TomcatXmlUtil.buildContextXml(
                    9,
                    "/demo",
                    "/tmp/webapp",
                    true,
                    true,
                    false,
                    204800,
                    Arrays.asList("/tmp/target/classes"),
                    Arrays.asList("/tmp/repo/spring-web-6.1.0.jar"),
                    metaCtx
            );
            assertTrue(ctx9.contains("crossContext=\"true\""));
            assertTrue(ctx9.contains("jdbc/app"));
            assertTrue(ctx9.contains("StandardRoot"));
            assertTrue(ctx9.contains("allowLinking=\"true\""));
            assertTrue(ctx9.contains("cachingAllowed=\"false\""));
            assertTrue(ctx9.contains("cacheMaxSize=\"204800\""));
            assertTrue(ctx9.contains("DirResourceSet"));
            assertTrue(ctx9.contains("FileResourceSet"));

            String ctx7 = TomcatXmlUtil.buildContextXml(
                    7,
                    "/",
                    "/tmp/webapp",
                    false,
                    true,
                    true,
                    51200,
                    Arrays.asList("/tmp/target/classes"),
                    Arrays.asList("/tmp/repo/a.jar"),
                    null
            );
            assertTrue(ctx7.contains("VirtualWebappLoader"));
            assertTrue(ctx7.contains("VirtualDirContext"));
            assertTrue(ctx7.contains("allowLinking=\"true\""));
            assertTrue(ctx7.contains("cacheMaxSize=\"51200\""));
            assertTrue(!ctx7.contains("path=\"/\""));
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testClasspathResolver() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-cp-test").toFile();
        try {
            File mod = new File(tmp, "web-app");
            File classes = new File(mod, "target/classes");
            File targetDep = new File(mod, "target/dependency");
            File deploy = new File(mod, "src/main/webapp");
            File webInfLib = new File(deploy, "WEB-INF/lib");
            File extraDir = new File(tmp, "extra-classes");
            classes.mkdirs();
            targetDep.mkdirs();
            webInfLib.mkdirs();
            extraDir.mkdirs();

            FileUtil.writeText(new File(webInfLib, "bundled.jar"), "jar");
            FileUtil.writeText(new File(targetDep, "dep-copied.jar"), "jar");
            File extraJar = new File(tmp, "custom.jar");
            FileUtil.writeText(extraJar, "jar");

            Map<String, Object> spec = new LinkedHashMap<String, Object>();
            spec.put("projectRoot", tmp.getAbsolutePath());
            spec.put("modulePath", "web-app");
            spec.put("deploymentDir", "web-app/src/main/webapp");
            spec.put("extraClasspath", Arrays.asList(extraDir.getAbsolutePath(), extraJar.getAbsolutePath()));
            spec.put("includeProvided", Boolean.FALSE);

            ClasspathResolver.Result res = ClasspathResolver.resolve(spec);
            assertTrue(res.classesDirs.contains(classes.getCanonicalPath()));
            assertTrue(res.classesDirs.contains(extraDir.getCanonicalPath()));
            assertTrue(res.jarFiles.contains(new File(webInfLib, "bundled.jar").getCanonicalPath()));
            assertTrue(res.jarFiles.contains(new File(targetDep, "dep-copied.jar").getCanonicalPath()));
            assertTrue(res.jarFiles.contains(extraJar.getCanonicalPath()));
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testMaterializeAndCleanSafetyGuard() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-clean-test").toFile();
        try {
            File fakeHome = new File(tmp, "home");
            new File(fakeHome, "bin").mkdirs();
            new File(fakeHome, "conf").mkdirs();
            new File(fakeHome, "work").mkdirs();
            FileUtil.writeText(new File(fakeHome, "bin/bootstrap.jar"), "stub");
            FileUtil.writeText(new File(fakeHome, "conf/server.xml"),
                    "<Server port=\"8005\" shutdown=\"SHUTDOWN\"><Service name=\"Catalina\"><Connector port=\"8080\" protocol=\"HTTP/1.1\"/></Service></Server>");

            boolean rejected = false;
            try {
                SmartTomcatLauncher.cleanCatalinaBaseDirs(fakeHome);
            } catch (IllegalArgumentException expected) {
                rejected = true;
            }
            assertTrue(rejected);

            File webapp = new File(tmp, "webapp");
            webapp.mkdirs();
            File base = new File(tmp, "base");

            Map<String, Object> spec = new LinkedHashMap<String, Object>();
            spec.put("tomcatHome", fakeHome.getAbsolutePath());
            spec.put("catalinaBase", base.getAbsolutePath());
            spec.put("projectRoot", tmp.getAbsolutePath());
            spec.put("deploymentDir", webapp.getAbsolutePath());
            spec.put("contextPath", "/shop");
            spec.put("httpPort", Integer.valueOf(8088));
            spec.put("adminPort", Integer.valueOf(8008));
            spec.put("ajpEnabled", Boolean.TRUE);
            spec.put("ajpPort", Integer.valueOf(8019));
            spec.put("majorVersion", Integer.valueOf(10));

            SmartTomcatLauncher.PreparedConfig prep = SmartTomcatLauncher.prepareDocuments(spec, false);
            SmartTomcatLauncher.materializeCatalinaBase(spec, prep);
            assertTrue(new File(base, "conf/server.xml").isFile());
            assertTrue(new File(base, "conf/Catalina/localhost/shop.xml").isFile());

            File work = new File(base, "work");
            File logs = new File(base, "logs");
            FileUtil.writeText(new File(work, "cached.txt"), "stale");
            FileUtil.writeText(new File(logs, "catalina.out"), "line1\nline2\nline3\n");

            List<String> files = SmartTomcatLauncher.listLogFiles(logs);
            assertEq(Arrays.asList("catalina.out"), files);
            String tail = SmartTomcatLauncher.readTailLines(new File(logs, "catalina.out"), 2);
            assertEq("line3\n", tail);

            SmartTomcatLauncher.cleanCatalinaBaseDirs(base);
            assertTrue(!new File(work, "cached.txt").exists());
            assertTrue(!new File(logs, "catalina.out").exists());
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testTcpShutdownAndPortRelease() throws Exception {
        final ServerSocket server = new ServerSocket(0);
        final int port = server.getLocalPort();
        final String[] received = new String[1];
        Thread listener = new Thread(new Runnable() {
            @Override
            public void run() {
                try (Socket client = server.accept();
                     BufferedReader reader = new BufferedReader(new InputStreamReader(client.getInputStream(), StandardCharsets.UTF_8))) {
                    received[0] = reader.readLine();
                } catch (IOException ignored) {
                }
            }
        });
        listener.start();
        SmartTomcatLauncher.sendShutdown("127.0.0.1", port, "SHUTDOWN");
        listener.join(3000);
        server.close();
        assertEq("SHUTDOWN", received[0]);
        assertTrue(SmartTomcatLauncher.waitForPortRelease("127.0.0.1", port, 2000));
    }

    private static void testRejectsCatalinaBaseAliasingHomeAndCopyAliases() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-alias-test").toFile();
        try {
            File home = new File(tmp, "tomcat-home");
            File otherHome = new File(tmp, "other-tomcat");
            File webapp = new File(tmp, "webapp");
            File separateBase = new File(tmp, "isolated-base");
            new File(home, "bin").mkdirs();
            new File(home, "conf/Catalina/localhost").mkdirs();
            new File(home, "work").mkdirs();
            new File(home, "logs").mkdirs();
            new File(otherHome, "bin").mkdirs();
            new File(otherHome, "conf").mkdirs();
            webapp.mkdirs();

            byte[] bootstrapBytes = "stub-bootstrap-jar".getBytes(StandardCharsets.UTF_8);
            byte[] serverXmlBytes = "<Server port=\"8005\" shutdown=\"SHUTDOWN\"><Service name=\"Catalina\"><Connector port=\"8080\" protocol=\"HTTP/1.1\"/></Service></Server>"
                    .getBytes(StandardCharsets.UTF_8);
            byte[] webXmlBytes = "<?xml version=\"1.0\"?><web-app><!-- keep 57b --></web-app>"
                    .getBytes(StandardCharsets.UTF_8);
            byte[] loggingBytes = "handlers = java.util.logging.ConsoleHandler\n# original logging\n"
                    .getBytes(StandardCharsets.UTF_8);
            byte[] keepCtxBytes = "<Context docBase=\"/keep\" />".getBytes(StandardCharsets.UTF_8);
            byte[] keepWorkBytes = "keep-work".getBytes(StandardCharsets.UTF_8);
            byte[] keepLogBytes = "keep-log".getBytes(StandardCharsets.UTF_8);

            File fBootstrap = new File(home, "bin/bootstrap.jar");
            File fServerXml = new File(home, "conf/server.xml");
            File fWebXml = new File(home, "conf/web.xml");
            File fLogging = new File(home, "conf/logging.properties");
            File fKeepCtx = new File(home, "conf/Catalina/localhost/keep.xml");
            File fKeepWork = new File(home, "work/keep.txt");
            File fKeepLog = new File(home, "logs/keep.log");

            Files.write(fBootstrap.toPath(), bootstrapBytes);
            Files.write(fServerXml.toPath(), serverXmlBytes);
            Files.write(fWebXml.toPath(), webXmlBytes);
            Files.write(fLogging.toPath(), loggingBytes);
            Files.write(fKeepCtx.toPath(), keepCtxBytes);
            Files.write(fKeepWork.toPath(), keepWorkBytes);
            Files.write(fKeepLog.toPath(), keepLogBytes);
            Files.write(new File(otherHome, "bin/bootstrap.jar").toPath(), bootstrapBytes);

            // 1) Direct materialize CLI entry point with catalinaBase == tomcatHome (with sslEnabled=true) must fail and preserve all bytes.
            File specEqual = new File(tmp, "spec-equal.json");
            Map<String, Object> equalMap = new LinkedHashMap<String, Object>();
            equalMap.put("tomcatHome", home.getAbsolutePath());
            equalMap.put("catalinaBase", home.getAbsolutePath());
            equalMap.put("projectRoot", tmp.getAbsolutePath());
            equalMap.put("deploymentDir", webapp.getAbsolutePath());
            equalMap.put("contextPath", "/shop");
            equalMap.put("httpPort", Integer.valueOf(8080));
            equalMap.put("adminPort", Integer.valueOf(8005));
            equalMap.put("sslEnabled", Boolean.TRUE);
            equalMap.put("sslPort", Integer.valueOf(8443));
            equalMap.put("majorVersion", Integer.valueOf(10));
            FileUtil.writeText(specEqual, JsonUtil.stringify(equalMap));

            boolean rejectedEqual = false;
            try {
                SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", specEqual.getAbsolutePath()});
            } catch (IllegalArgumentException expected) {
                rejectedEqual = true;
            }
            assertTrue(rejectedEqual);
            assertTrue(!new File(home, "conf/smarttomcat-dev.p12").exists());
            assertTrue(Arrays.equals(webXmlBytes, Files.readAllBytes(fWebXml.toPath())));
            assertTrue(Arrays.equals(loggingBytes, Files.readAllBytes(fLogging.toPath())));
            assertTrue(Arrays.equals(serverXmlBytes, Files.readAllBytes(fServerXml.toPath())));
            assertTrue(Arrays.equals(keepCtxBytes, Files.readAllBytes(fKeepCtx.toPath())));

            // 2) Symlinked catalinaBase -> tomcatHome must fail materialize and clean without modifying a single byte.
            File linkBase = new File(tmp, "link-to-home");
            Files.createSymbolicLink(linkBase.toPath(), home.toPath());
            assertTrue(Files.isSymbolicLink(linkBase.toPath()));

            File specSymlink = new File(tmp, "spec-symlink.json");
            equalMap.put("catalinaBase", linkBase.getAbsolutePath());
            FileUtil.writeText(specSymlink, JsonUtil.stringify(equalMap));

            boolean rejectedSymlink = false;
            try {
                SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", specSymlink.getAbsolutePath()});
            } catch (IllegalArgumentException expected) {
                rejectedSymlink = true;
            }
            assertTrue(rejectedSymlink);
            assertTrue(!new File(home, "conf/smarttomcat-dev.p12").exists());
            assertTrue(Arrays.equals(webXmlBytes, Files.readAllBytes(fWebXml.toPath())));
            assertTrue(Arrays.equals(loggingBytes, Files.readAllBytes(fLogging.toPath())));
            assertTrue(Arrays.equals(serverXmlBytes, Files.readAllBytes(fServerXml.toPath())));
            assertTrue(Arrays.equals(keepCtxBytes, Files.readAllBytes(fKeepCtx.toPath())));

            boolean rejectedSymlinkClean = false;
            try {
                SmartTomcatLauncher.execute(new String[]{"--action", "clean", "--catalina-base", linkBase.getAbsolutePath()});
            } catch (IllegalArgumentException expected) {
                rejectedSymlinkClean = true;
            }
            assertTrue(rejectedSymlinkClean);
            assertTrue(Arrays.equals(keepWorkBytes, Files.readAllBytes(fKeepWork.toPath())));
            assertTrue(Arrays.equals(keepLogBytes, Files.readAllBytes(fKeepLog.toPath())));

            // 3) Nested child inside tomcatHome & symlinked child & different Tomcat home with bin/bootstrap.jar must all fail.
            File specNested = new File(tmp, "spec-nested.json");
            equalMap.put("catalinaBase", new File(linkBase, "nested-base").getAbsolutePath());
            FileUtil.writeText(specNested, JsonUtil.stringify(equalMap));
            boolean rejectedNested = false;
            try {
                SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", specNested.getAbsolutePath()});
            } catch (IllegalArgumentException expected) {
                rejectedNested = true;
            }
            assertTrue(rejectedNested);
            assertTrue(!new File(home, "nested-base").exists());

            File specOtherHome = new File(tmp, "spec-other-home.json");
            equalMap.put("catalinaBase", otherHome.getAbsolutePath());
            FileUtil.writeText(specOtherHome, JsonUtil.stringify(equalMap));
            boolean rejectedOtherHome = false;
            try {
                SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", specOtherHome.getAbsolutePath()});
            } catch (IllegalArgumentException expected) {
                rejectedOtherHome = true;
            }
            assertTrue(rejectedOtherHome);
            assertTrue(!new File(otherHome, "conf/server.xml").exists());

            // 4) Direct FileUtil copyFile / copyDirectory alias rejection leaves source files untouched.
            boolean rejectedCopyFile = false;
            try {
                FileUtil.copyFile(fWebXml, fWebXml);
            } catch (IOException expected) {
                rejectedCopyFile = true;
            }
            assertTrue(rejectedCopyFile);
            assertTrue(Arrays.equals(webXmlBytes, Files.readAllBytes(fWebXml.toPath())));

            boolean rejectedCopyFileAlias = false;
            try {
                FileUtil.copyFile(fWebXml, new File(linkBase, "conf/web.xml"));
            } catch (IOException expected) {
                rejectedCopyFileAlias = true;
            }
            assertTrue(rejectedCopyFileAlias);
            assertTrue(Arrays.equals(webXmlBytes, Files.readAllBytes(fWebXml.toPath())));

            boolean rejectedCopyDir = false;
            try {
                FileUtil.copyDirectory(new File(home, "conf"), new File(linkBase, "conf"));
            } catch (IOException expected) {
                rejectedCopyDir = true;
            }
            assertTrue(rejectedCopyDir);
            assertTrue(Arrays.equals(webXmlBytes, Files.readAllBytes(fWebXml.toPath())));
            assertTrue(Arrays.equals(loggingBytes, Files.readAllBytes(fLogging.toPath())));

            // 5) Control: isolated separate catalinaBase succeeds while keeping all tomcatHome files byte-identical.
            File specControl = new File(tmp, "spec-control.json");
            equalMap.put("catalinaBase", separateBase.getAbsolutePath());
            equalMap.put("sslEnabled", Boolean.FALSE);
            FileUtil.writeText(specControl, JsonUtil.stringify(equalMap));
            SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", specControl.getAbsolutePath()});
            assertTrue(new File(separateBase, "conf/server.xml").isFile());
            assertTrue(new File(separateBase, "conf/Catalina/localhost/shop.xml").isFile());
            assertTrue(Arrays.equals(webXmlBytes, Files.readAllBytes(fWebXml.toPath())));
            assertTrue(Arrays.equals(loggingBytes, Files.readAllBytes(fLogging.toPath())));
            assertTrue(Arrays.equals(serverXmlBytes, Files.readAllBytes(fServerXml.toPath())));
            assertTrue(Arrays.equals(keepCtxBytes, Files.readAllBytes(fKeepCtx.toPath())));
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testStopAlreadyStoppedAndServerShutdownInfo() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-stop-test").toFile();
        try {
            File base = new File(tmp, "isolated-base");
            File conf = new File(base, "conf");
            conf.mkdirs();
            File serverXml = new File(conf, "server.xml");
            String patched = TomcatXmlUtil.patchServerXml(
                    "<Server port=\"8005\" shutdown=\"SHUTDOWN\"><Service name=\"Catalina\"><Connector port=\"8080\" protocol=\"HTTP/1.1\"/></Service></Server>",
                    18090,
                    18095,
                    false,
                    8009,
                    false,
                    8443,
                    "",
                    "",
                    "PKCS12",
                    10,
                    "UTF-8"
            );
            assertTrue(patched.contains("address=\"127.0.0.1\""));
            FileUtil.writeText(serverXml, patched);

            TomcatXmlUtil.ServerShutdownInfo info = TomcatXmlUtil.readServerShutdownInfo(serverXml);
            assertEq(Integer.valueOf(18095), info.port);
            assertEq("127.0.0.1", info.address);
            assertEq("SHUTDOWN", info.shutdown);

            // Find unused ephemeral ports
            int unusedAdmin;
            int unusedWait;
            try (ServerSocket s1 = new ServerSocket(0); ServerSocket s2 = new ServerSocket(0)) {
                unusedAdmin = s1.getLocalPort();
                unusedWait = s2.getLocalPort();
            }

            // Stopping an already-stopped server must succeed cleanly without Connection refused error.
            File stalePid = new File(base, "smarttomcat.pid");
            FileUtil.writeText(stalePid, "999999\n");
            SmartTomcatLauncher.execute(new String[]{
                    "--action", "stop",
                    "--admin-port", Integer.toString(unusedAdmin),
                    "--wait-port", Integer.toString(unusedWait),
                    "--catalina-base", base.getAbsolutePath()
            });
            assertTrue(!stalePid.exists());
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testDetectOpenIdeaJdks() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-jdk-test").toFile();
        try {
            File dataDir = new File(tmp, "openidea-data");
            File projRoot = new File(tmp, "sample-project");
            File projConfDir = new File(projRoot, ".openidea");
            dataDir.mkdirs();
            projConfDir.mkdirs();

            boolean windows = System.getProperty("os.name", "").toLowerCase().contains("win");
            String javaExeName = windows ? "java.exe" : "java";

            // 1) Project JDK (JDK 8)
            File jdk8 = new File(tmp, "jdks/corretto-8");
            new File(jdk8, "bin").mkdirs();
            FileUtil.writeText(new File(jdk8, "bin/" + javaExeName), "#!/bin/sh\n");
            FileUtil.writeText(new File(jdk8, "release"), "JAVA_VERSION=\"1.8.0_402\"\nIMPLEMENTOR=\"Amazon.com Inc.\"\n");

            // 2) Global OpenIDEA downloaded macOS-bundle JDK (Temurin 21)
            File jdk21Bundle = new File(dataDir, "tools/jdks/temurin-21");
            File jdk21Home = new File(jdk21Bundle, "Contents/Home");
            new File(jdk21Home, "bin").mkdirs();
            FileUtil.writeText(new File(jdk21Home, "bin/" + javaExeName), "#!/bin/sh\n");
            FileUtil.writeText(new File(jdk21Home, "release"), "JAVA_VERSION=\"21.0.5\"\nIMPLEMENTOR=\"Eclipse Adoptium\"\n");

            // 3) Manually added JDK in OpenIDEA settings (JDK 17)
            File jdk17 = new File(tmp, "jdks/zulu-17");
            new File(jdk17, "bin").mkdirs();
            FileUtil.writeText(new File(jdk17, "bin/" + javaExeName), "#!/bin/sh\n");
            FileUtil.writeText(new File(jdk17, "release"), "JAVA_VERSION=\"17.0.12\"\nIMPLEMENTOR=\"Azul Systems, Inc.\"\n");

            String globalToml = "[languages.java]\n"
                    + "jdk = \"" + jdk21Bundle.getAbsolutePath().replace("\\", "\\\\") + "\"\n"
                    + "addedJdks = [\n"
                    + "  \"" + jdk17.getAbsolutePath().replace("\\", "\\\\") + "\",\n"
                    + "  \"" + jdk21Home.getAbsolutePath().replace("\\", "\\\\") + "\"\n"
                    + "]\n";
            FileUtil.writeText(new File(dataDir, "settings.toml"), globalToml);

            String projToml = "[languages.java]\n"
                    + "jdk = \"" + jdk8.getAbsolutePath().replace("\\", "\\\\") + "\"\n";
            FileUtil.writeText(new File(projConfDir, "settings.toml"), projToml);

            List<Map<String, Object>> jdks = ServerDetector.detectJdks(projRoot, dataDir);
            assertTrue(!jdks.isEmpty());

            // Project JDK should appear first with isProjectDefault == true
            Map<String, Object> first = jdks.get(0);
            assertEq(jdk8.getCanonicalPath(), String.valueOf(first.get("home")));
            assertEq("project", String.valueOf(first.get("source")));
            assertEq(Boolean.TRUE, first.get("isProjectDefault"));
            assertEq(Integer.valueOf(8), first.get("majorVersion"));

            // Find Temurin 21 (deduplicated from bundle + Contents/Home, normalized to Contents/Home)
            Map<String, Object> found21 = null;
            int count21 = 0;
            Map<String, Object> found17 = null;
            for (Map<String, Object> item : jdks) {
                String h = String.valueOf(item.get("home"));
                if (jdk21Home.getCanonicalPath().equals(h)) {
                    found21 = item;
                    count21++;
                } else if (jdk17.getCanonicalPath().equals(h)) {
                    found17 = item;
                }
            }
            assertEq(1, count21);
            assertTrue(found21 != null);
            assertEq("openidea-settings", String.valueOf(found21.get("source")));
            assertEq(Integer.valueOf(21), found21.get("majorVersion"));
            assertEq(Boolean.FALSE, found21.get("isProjectDefault"));
            assertTrue(found17 != null);
            assertEq("openidea-added", String.valueOf(found17.get("source")));
            assertEq(Integer.valueOf(17), found17.get("majorVersion"));
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testChildTomcatCommandAddOpensByJdkVersion() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-child-cmd-test").toFile();
        try {
            boolean windows = System.getProperty("os.name", "").toLowerCase().contains("win");
            String javaExeName = windows ? "java.exe" : "java";

            File tomcatHome = new File(tmp, "tomcat");
            File catalinaBase = new File(tmp, "base");
            new File(tomcatHome, "bin").mkdirs();
            new File(catalinaBase, "conf").mkdirs();
            FileUtil.writeText(new File(catalinaBase, "conf/logging.properties"), "");

            File jdk8 = new File(tmp, "jdk-8");
            new File(jdk8, "bin").mkdirs();
            FileUtil.writeText(new File(jdk8, "bin/" + javaExeName), "#!/bin/sh\n");
            FileUtil.writeText(new File(jdk8, "release"), "JAVA_VERSION=\"1.8.0_402\"\n");

            File jdk21Bundle = new File(tmp, "jdk-21.jdk");
            File jdk21Home = new File(jdk21Bundle, "Contents/Home");
            new File(jdk21Home, "bin").mkdirs();
            FileUtil.writeText(new File(jdk21Home, "bin/" + javaExeName), "#!/bin/sh\n");
            FileUtil.writeText(new File(jdk21Home, "release"), "JAVA_VERSION=\"21.0.5\"\n");

            SmartTomcatLauncher.PreparedConfig prep = new SmartTomcatLauncher.PreparedConfig();
            prep.tomcatHome = tomcatHome;
            prep.catalinaBase = catalinaBase;
            Map<String, Object> spec = new LinkedHashMap<String, Object>();
            spec.put("vmOptionsList", Arrays.asList("-Xmx512m"));

            List<String> cmd8 = SmartTomcatLauncher.buildChildTomcatCommand(spec, prep, jdk8.getAbsolutePath());
            assertEq(new File(jdk8, "bin/" + javaExeName).getAbsolutePath(), cmd8.get(0));
            for (String arg : cmd8) {
                assertTrue(!arg.startsWith("--add-opens="));
            }

            List<String> cmd21 = SmartTomcatLauncher.buildChildTomcatCommand(spec, prep, jdk21Bundle.getAbsolutePath());
            assertEq(new File(jdk21Home, "bin/" + javaExeName).getAbsolutePath(), cmd21.get(0));
            assertTrue(cmd21.contains("--add-opens=java.base/java.lang=ALL-UNNAMED"));

            Map<String, Object> debugSpec = new LinkedHashMap<String, Object>(spec);
            debugSpec.put("debugChild", Boolean.TRUE);
            List<String> debugCmd8 = SmartTomcatLauncher.buildChildTomcatCommand(debugSpec, prep, jdk8.getAbsolutePath());
            assertTrue(debugCmd8.contains("-agentlib:jdwp=transport=dt_socket,server=y,suspend=y,address=0"));
            List<String> debugCmd21 = SmartTomcatLauncher.buildChildTomcatCommand(debugSpec, prep, jdk21Bundle.getAbsolutePath());
            assertTrue(debugCmd21.contains("-agentlib:jdwp=transport=dt_socket,server=y,suspend=y,address=127.0.0.1:0"));

            File jdkNoReleaseFailingProbe = new File(tmp, "jdk-broken");
            new File(jdkNoReleaseFailingProbe, "bin").mkdirs();
            File brokenJava = new File(jdkNoReleaseFailingProbe, "bin/" + javaExeName);
            FileUtil.writeText(brokenJava, "#!/bin/sh\nexit 1\n");
            brokenJava.setExecutable(true);

            List<String> cmdBroken = SmartTomcatLauncher.buildChildTomcatCommand(
                    spec, prep, jdkNoReleaseFailingProbe.getAbsolutePath());
            assertEq(brokenJava.getAbsolutePath(), cmdBroken.get(0));
            for (String arg : cmdBroken) {
                assertTrue(!arg.startsWith("--add-opens="));
            }
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testOpenIdeaModuleInlineAndAutoJdkResolution() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-auto-jdk-test").toFile();
        try {
            boolean windows = System.getProperty("os.name", "").toLowerCase().contains("win");
            String javaExeName = windows ? "java.exe" : "java";

            File dataDir = new File(tmp, "openidea-data");
            File jdk11 = new File(dataDir, "tools/jdks/temurin-11");
            File jdk17 = new File(dataDir, "tools/jdks/temurin-17");
            File jdk21 = new File(dataDir, "tools/jdks/temurin-21");
            for (Object[] pair : new Object[][]{{jdk11, "11.0.22"}, {jdk17, "17.0.10"}, {jdk21, "21.0.5"}}) {
                File dir = (File) pair[0];
                new File(dir, "bin").mkdirs();
                FileUtil.writeText(new File(dir, "bin/" + javaExeName), "#!/bin/sh\n");
                FileUtil.writeText(new File(dir, "release"),
                        "JAVA_VERSION=\"" + pair[1] + "\"\nIMPLEMENTOR=\"Eclipse Adoptium\"\n");
            }

            // 1) Inline table [languages] java = { jdk = ... } + module override [projectStructure.modules."web-app"]
            File proj1 = new File(tmp, "proj-inline");
            new File(proj1, ".openidea").mkdirs();
            String proj1Toml = "[languages]\n"
                    + "java = { jdk = \"" + jdk21.getAbsolutePath().replace("\\", "\\\\") + "/bin/" + javaExeName + "\" }\n"
                    + "[projectStructure.modules.\"web-app\"]\n"
                    + "jdk = \"" + jdk11.getAbsolutePath().replace("\\", "\\\\") + "\"\n";
            FileUtil.writeText(new File(proj1, ".openidea/settings.toml"), proj1Toml);

            Map<String, Object> rootDefault = ServerDetector.resolveEffectiveProjectJdk(proj1, dataDir, ".");
            assertTrue(rootDefault != null);
            assertEq(jdk21.getCanonicalPath(), String.valueOf(rootDefault.get("home")));
            assertEq("project", String.valueOf(rootDefault.get("source")));

            Map<String, Object> modDefault = ServerDetector.resolveEffectiveProjectJdk(proj1, dataDir, "web-app");
            assertTrue(modDefault != null);
            assertEq(jdk11.getCanonicalPath(), String.valueOf(modDefault.get("home")));
            assertEq("project-module", String.valueOf(modDefault.get("source")));

            // 2) Auto mode (no explicit jdk in settings.toml) -> inferred from pom.xml <java.version>17</java.version>
            File projAuto = new File(tmp, "proj-auto");
            projAuto.mkdirs();
            FileUtil.writeText(
                    new File(projAuto, "pom.xml"),
                    "<project><properties><java.version>17</java.version></properties></project>"
            );
            Map<String, Object> autoResolved = ServerDetector.resolveEffectiveProjectJdk(projAuto, dataDir, ".");
            assertTrue(autoResolved != null);
            assertEq(jdk17.getCanonicalPath(), String.valueOf(autoResolved.get("home")));
            assertEq("project-auto", String.valueOf(autoResolved.get("source")));
            assertEq(Boolean.TRUE, autoResolved.get("isProjectDefault"));
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testUpstreamServerXmlContextLocalWorkSessionsExtraCpAndStartupUrl() throws Exception {
        // 1) patchServerXml strips <Host><Context> and removes SSL connector + redirectPort when sslEnabled == false
        String serverWithContextAndSsl = "<Server port=\"8005\" shutdown=\"SHUTDOWN\">"
                + "<Service name=\"Catalina\">"
                + "<Connector port=\"8080\" protocol=\"HTTP/1.1\" redirectPort=\"8443\"/>"
                + "<Connector port=\"8443\" protocol=\"org.apache.coyote.http11.Http11NioProtocol\" SSLEnabled=\"true\"/>"
                + "<Engine name=\"Catalina\" defaultHost=\"localhost\">"
                + "<Host name=\"localhost\" appBase=\"webapps\">"
                + "<Context path=\"/legacy\" docBase=\"/tmp/legacy\"/>"
                + "</Host></Engine></Service></Server>";
        String patchedNoSsl = TomcatXmlUtil.patchServerXml(
                serverWithContextAndSsl,
                8081,
                8006,
                false,
                8009,
                false,
                8443,
                "",
                "",
                "PKCS12",
                10,
                "UTF-8"
        );
        assertTrue(patchedNoSsl.contains("port=\"8081\""));
        assertTrue(patchedNoSsl.contains("port=\"8006\""));
        assertTrue(!patchedNoSsl.contains("/legacy"));
        assertTrue(!patchedNoSsl.contains("SSLEnabled=\"true\""));
        assertTrue(!patchedNoSsl.contains("redirectPort=\"8443\""));

        File tmp = Files.createTempDirectory("smart-tomcat-upstream-parity-test").toFile();
        try {
            File tomcatHome = new File(tmp, "tomcat-home");
            new File(tomcatHome, "bin").mkdirs();
            new File(tomcatHome, "conf").mkdirs();
            FileUtil.writeText(new File(tomcatHome, "bin/bootstrap.jar"), "stub");
            FileUtil.writeText(new File(tomcatHome, "conf/server.xml"),
                    "<Server port=\"8005\" shutdown=\"SHUTDOWN\"><Service name=\"Catalina\"><Connector port=\"8080\" protocol=\"HTTP/1.1\"/><Engine name=\"Catalina\"/></Service></Server>");
            FileUtil.writeText(new File(tomcatHome, "conf/catalina.properties"), "default.prop=1\n");

            File proj = new File(tmp, "shop-proj");
            File deploy = new File(proj, "web-mod/src/main/webapp");
            new File(deploy, "META-INF").mkdirs();
            FileUtil.writeText(new File(deploy, "META-INF/context.xml"),
                    "<Context><Parameter name=\"ctxSource\" value=\"base\"/></Context>");
            FileUtil.writeText(new File(deploy, "META-INF/context_local.xml"),
                    "<Context><Parameter name=\"ctxSource\" value=\"local\"/></Context>");

            File base = new File(tmp, "isolated-base");
            File extraDir = new File(proj, "libs-dir");
            extraDir.mkdirs();

            Map<String, Object> spec = new LinkedHashMap<String, Object>();
            spec.put("tomcatHome", tomcatHome.getAbsolutePath());
            spec.put("catalinaBase", base.getAbsolutePath());
            spec.put("projectRoot", proj.getAbsolutePath());
            spec.put("modulePath", "web-mod");
            spec.put("deploymentDir", "web-mod/src/main/webapp");
            spec.put("contextPath", "/shop");
            spec.put("httpPort", Integer.valueOf(8080));
            spec.put("adminPort", Integer.valueOf(8005));
            spec.put("extraClasspath", Arrays.asList("libs-dir", "/abs/extra.jar"));

            // 2) Empty .smarttomcat/<module>/conf triggers population (#141), and META-INF/context_local.xml wins
            File projectConfDir = SmartTomcatLauncher.resolveProjectConfDir(proj.getAbsolutePath(), "web-mod");
            assertTrue(projectConfDir != null);
            projectConfDir.mkdirs();

            SmartTomcatLauncher.PreparedConfig prep1 = SmartTomcatLauncher.prepareDocuments(spec, false);
            assertTrue(prep1.contextXml.contains("value=\"local\""));
            SmartTomcatLauncher.materializeCatalinaBase(spec, prep1);
            assertTrue(new File(projectConfDir, "catalina.properties").isFile());

            // 3) User edits .smarttomcat/<module>/conf/server.xml -> preserved on subsequent launch
            FileUtil.writeText(new File(projectConfDir, "server.xml"),
                    "<Server port=\"8005\" shutdown=\"SHUTDOWN\"><Service name=\"Catalina\"><Connector port=\"8080\" protocol=\"HTTP/1.1\" maxThreads=\"300\"/><Engine name=\"Catalina\"/></Service></Server>");
            SmartTomcatLauncher.PreparedConfig prep2 = SmartTomcatLauncher.prepareDocuments(spec, false);
            assertTrue(prep2.serverXml.contains("maxThreads=\"300\""));

            // 4) Work cleanup deletes compiled JSPs but preserves SESSIONS.ser
            File sessionFile = new File(base, "work/Catalina/localhost/shop/SESSIONS.ser");
            File classFile = new File(base, "work/Catalina/localhost/shop/org/apache/jsp/index_jsp.class");
            sessionFile.getParentFile().mkdirs();
            classFile.getParentFile().mkdirs();
            FileUtil.writeText(sessionFile, "ser");
            FileUtil.writeText(classFile, "cls");
            SmartTomcatLauncher.materializeCatalinaBase(spec, prep2);
            assertTrue(sessionFile.isFile());
            assertTrue(!classFile.exists());

            // 5) buildChildTomcatCommand appends extraClasspath entries to -cp
            List<String> cmd = SmartTomcatLauncher.buildChildTomcatCommand(spec, prep2, "");
            int cpIdx = cmd.indexOf("-cp");
            assertTrue(cpIdx >= 0 && cpIdx + 1 < cmd.size());
            String cpArg = cmd.get(cpIdx + 1);
            assertTrue(cpArg.contains(extraDir.getAbsolutePath()));
            assertTrue(cpArg.contains(new File("/abs/extra.jar").getAbsolutePath()));

            // 6) StartupUrlTracker skips stackframes, parses ports, and omits :80/:443
            SmartTomcatLauncher.StartupUrlTracker tracker =
                    new SmartTomcatLauncher.StartupUrlTracker("/shop", 8080, true, 8443);
            assertEq(0, tracker.onLine("\tat org.apache.catalina.startup.Catalina.start(Catalina.java:772)").size());
            assertEq(0, tracker.onLine("Initializing ProtocolHandler [\"http-nio-80\"]").size());
            assertEq(0, tracker.onLine("Initializing ProtocolHandler [\"https-jsse-nio-443\"]").size());
            List<String> urls = tracker.onLine("Server startup in [123] milliseconds org.apache.catalina.startup.Catalina.start");
            assertEq(Arrays.asList("http://localhost/shop/", "https://localhost/shop/"), urls);
            assertEq(0, tracker.onLine("org.apache.catalina.startup.Catalina start").size());
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testTailLinesAndIncrementalCopy() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-perf-io-test").toFile();
        try {
            File empty = new File(tmp, "empty.log");
            FileUtil.writeText(empty, "");
            assertEq("", SmartTomcatLauncher.readTailLines(empty, 50));

            File trailing = new File(tmp, "trailing.log");
            FileUtil.writeText(trailing, "a\nb\nc\n");
            assertEq("c\n", SmartTomcatLauncher.readTailLines(trailing, 2));

            File noTrailing = new File(tmp, "notrailing.log");
            FileUtil.writeText(noTrailing, "a\nb\nc");
            assertEq("b\nc", SmartTomcatLauncher.readTailLines(noTrailing, 2));

            File crlf = new File(tmp, "crlf.log");
            FileUtil.writeText(crlf, "a\r\nb\r\nc\r\n");
            assertEq("c\n", SmartTomcatLauncher.readTailLines(crlf, 2));

            File bigLog = new File(tmp, "big.log");
            StringBuilder big = new StringBuilder();
            for (int i = 0; i < 5000; i++) {
                big.append("line-").append(i).append("-payload-0123456789abcdef0123456789\n");
            }
            FileUtil.writeText(bigLog, big.toString());
            assertTrue(bigLog.length() > 150000L);
            StringBuilder expectedTail = new StringBuilder();
            for (int i = 4951; i < 5000; i++) {
                expectedTail.append("line-").append(i).append("-payload-0123456789abcdef0123456789\n");
            }
            assertEq(expectedTail.toString(), SmartTomcatLauncher.readTailLines(bigLog, 50));

            // Incremental copyDirectory & writeTextIfChanged
            File srcDir = new File(tmp, "src-dir");
            File dstDir = new File(tmp, "dst-dir");
            srcDir.mkdirs();
            File srcFile = new File(srcDir, "app.properties");
            FileUtil.writeText(srcFile, "ab");
            FileUtil.copyDirectory(srcDir, dstDir);
            File dstFile = new File(dstDir, "app.properties");
            assertEq("ab", FileUtil.readText(dstFile));

            // Mutate dst content while keeping identical length & mtime: second copy must skip
            long mtime = srcFile.lastModified();
            FileUtil.writeText(dstFile, "XX");
            dstFile.setLastModified(mtime);
            FileUtil.copyDirectory(srcDir, dstDir);
            assertEq("XX", FileUtil.readText(dstFile));

            // Change src content/length: copy must update dst
            FileUtil.writeText(srcFile, "abc");
            FileUtil.copyDirectory(srcDir, dstDir);
            assertEq("abc", FileUtil.readText(dstFile));

            File xmlFile = new File(tmp, "conf/server.xml");
            assertTrue(FileUtil.writeTextIfChanged(xmlFile, "<Server/>"));
            assertTrue(!FileUtil.writeTextIfChanged(xmlFile, "<Server/>"));
            assertTrue(FileUtil.writeTextIfChanged(xmlFile, "<Server port=\"8006\"/>"));
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void testWorkCleanupRefusesSymlinksAndPreservesOutsideTargets() throws Exception {
        File tmp = Files.createTempDirectory("smart-tomcat-symlink-cleanup-test").toFile();
        try {
            File tomcatHome = new File(tmp, "tomcat-home");
            new File(tomcatHome, "bin").mkdirs();
            new File(tomcatHome, "conf").mkdirs();
            FileUtil.writeText(new File(tomcatHome, "bin/bootstrap.jar"), "stub");
            FileUtil.writeText(new File(tomcatHome, "conf/server.xml"),
                    "<Server port=\"8005\" shutdown=\"SHUTDOWN\"><Service name=\"Catalina\"><Connector port=\"8080\" protocol=\"HTTP/1.1\"/><Engine name=\"Catalina\"/></Service></Server>");

            File webapp = new File(tmp, "app/src/main/webapp");
            new File(webapp, "WEB-INF").mkdirs();
            FileUtil.writeText(new File(webapp, "WEB-INF/web.xml"), "<web-app/>");

            File outsideDir = new File(tmp, "outside-user-data");
            outsideDir.mkdirs();
            File outsideKeep = new File(outsideDir, "must-keep.txt");
            FileUtil.writeText(outsideKeep, "important-data");

            // Case 1: nested directory symlink under work/Catalina/localhost/ROOT via public materialize (cleanWorkDir = false)
            File base = new File(tmp, "isolated-base");
            File rootWork = new File(base, "work/Catalina/localhost/ROOT");
            File jspDir = new File(rootWork, "org/apache/jsp");
            jspDir.mkdirs();
            File sessionFile = new File(rootWork, "SESSIONS.ser");
            File cacheClass = new File(jspDir, "index_jsp.class");
            FileUtil.writeText(sessionFile, "ser");
            FileUtil.writeText(cacheClass, "cls");
            Files.createSymbolicLink(new File(rootWork, "linked-user-directory").toPath(), outsideDir.toPath());

            Map<String, Object> spec = new LinkedHashMap<String, Object>();
            spec.put("tomcatHome", tomcatHome.getAbsolutePath());
            spec.put("catalinaBase", base.getAbsolutePath());
            spec.put("projectRoot", new File(tmp, "app").getAbsolutePath());
            spec.put("modulePath", ".");
            spec.put("deploymentDir", "src/main/webapp");
            spec.put("contextPath", "/");
            spec.put("httpPort", Integer.valueOf(8080));
            spec.put("adminPort", Integer.valueOf(8005));
            spec.put("cleanWorkDir", Boolean.FALSE);
            File specFile = new File(tmp, "spec-default.json");
            FileUtil.writeText(specFile, JsonUtil.stringify(spec));

            SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", specFile.getAbsolutePath()});
            assertTrue(outsideKeep.isFile());
            assertEq("important-data", FileUtil.readText(outsideKeep));
            assertTrue(sessionFile.isFile());
            assertTrue(!cacheClass.exists());

            // Case 2: nested symlinked directory also survives cleanWorkDir = true & cleanCatalinaBaseDirs
            spec.put("cleanWorkDir", Boolean.TRUE);
            File specCleanFile = new File(tmp, "spec-clean.json");
            FileUtil.writeText(specCleanFile, JsonUtil.stringify(spec));
            SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", specCleanFile.getAbsolutePath()});
            assertTrue(outsideKeep.isFile());
            assertEq("important-data", FileUtil.readText(outsideKeep));

            // Case 3: symlinked ancestors (work, Catalina, localhost) refuse traversal for both materialize modes & cleanCatalinaBaseDirs
            for (String linkedAncestor : Arrays.asList("work", "work/Catalina", "work/Catalina/localhost")) {
                File ancestorBase = new File(tmp, "base-" + linkedAncestor.replace('/', '-'));
                ancestorBase.mkdirs();
                File outsideAncestor = new File(tmp, "outside-" + linkedAncestor.replace('/', '-'));
                File outsideNested = new File(outsideAncestor, "Catalina/localhost/ROOT");
                outsideNested.mkdirs();
                File keepTop = new File(outsideAncestor, "must-keep.txt");
                File keepNested = new File(outsideNested, "must-keep-nested.txt");
                FileUtil.writeText(keepTop, "top");
                FileUtil.writeText(keepNested, "nested");

                File linkTarget = new File(ancestorBase, linkedAncestor);
                linkTarget.getParentFile().mkdirs();
                Files.createSymbolicLink(linkTarget.toPath(), outsideAncestor.toPath());

                Map<String, Object> ancSpec = new LinkedHashMap<String, Object>(spec);
                ancSpec.put("catalinaBase", ancestorBase.getAbsolutePath());

                ancSpec.put("cleanWorkDir", Boolean.FALSE);
                File f1 = new File(tmp, "spec-anc-false-" + linkedAncestor.replace('/', '-') + ".json");
                FileUtil.writeText(f1, JsonUtil.stringify(ancSpec));
                SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", f1.getAbsolutePath()});
                assertTrue(keepTop.isFile());
                assertTrue(keepNested.isFile());

                ancSpec.put("cleanWorkDir", Boolean.TRUE);
                File f2 = new File(tmp, "spec-anc-true-" + linkedAncestor.replace('/', '-') + ".json");
                FileUtil.writeText(f2, JsonUtil.stringify(ancSpec));
                SmartTomcatLauncher.execute(new String[]{"--action", "materialize", "--spec", f2.getAbsolutePath()});
                assertTrue(keepTop.isFile());
                assertTrue(keepNested.isFile());

                SmartTomcatLauncher.cleanCatalinaBaseDirs(ancestorBase);
                assertTrue(keepTop.isFile());
                assertTrue(keepNested.isFile());
            }
        } finally {
            FileUtil.deleteRecursively(tmp);
        }
    }

    private static void assertTrue(boolean condition) {
        if (!condition) {
            throw new AssertionError("Assertion failed");
        }
    }

    private static void assertEq(Object expected, Object actual) {
        if (expected == null ? actual != null : !expected.equals(actual)) {
            throw new AssertionError("Expected <" + expected + "> but got <" + actual + ">");
        }
    }
}
