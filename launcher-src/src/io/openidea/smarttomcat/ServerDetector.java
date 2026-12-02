package io.openidea.smarttomcat;

import org.w3c.dom.Document;
import org.w3c.dom.Element;
import org.w3c.dom.NodeList;
import org.xml.sax.InputSource;

import javax.xml.parsers.DocumentBuilder;
import java.io.File;
import java.io.InputStream;
import java.io.StringReader;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Properties;
import java.util.Set;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/**
 * Probes local Tomcat/TomEE installations and scans common OS paths + IntelliJ IDEA configs.
 */
public final class ServerDetector {

    private ServerDetector() {}

    public static Map<String, Object> probe(File home) throws Exception {
        if (home == null || !home.isDirectory()) {
            throw new IllegalArgumentException("Tomcat directory does not exist: " + home);
        }
        File canonicalHome = home.getCanonicalFile();
        File bootstrap = new File(canonicalHome, "bin/bootstrap.jar");
        File serverXml = new File(canonicalHome, "conf/server.xml");
        if (!bootstrap.isFile()) {
            throw new IllegalArgumentException("Missing bin/bootstrap.jar in " + canonicalHome);
        }
        if (!serverXml.isFile()) {
            throw new IllegalArgumentException("Missing conf/server.xml in " + canonicalHome);
        }

        String serverInfo = "Apache Tomcat";
        String version = "";
        int majorVersion = 0;

        File catalinaJar = new File(canonicalHome, "lib/catalina.jar");
        if (catalinaJar.isFile()) {
            try (ZipFile zip = new ZipFile(catalinaJar)) {
                ZipEntry entry = zip.getEntry("org/apache/catalina/util/ServerInfo.properties");
                if (entry != null) {
                    try (InputStream in = zip.getInputStream(entry)) {
                        Properties props = new Properties();
                        props.load(in);
                        String info = props.getProperty("server.info", "").trim();
                        String number = props.getProperty("server.number", "").trim();
                        if (!info.isEmpty()) {
                            serverInfo = info;
                            int slash = info.indexOf('/');
                            if (slash >= 0 && slash + 1 < info.length()) {
                                version = info.substring(slash + 1).trim();
                            }
                        }
                        if (version.isEmpty() && !number.isEmpty()) {
                            version = stripFourPartTrailingZero(number);
                        }
                    }
                }
            } catch (Exception ignored) {
                // Fall back to directory name parsing if catalina.jar cannot be opened.
            }
        }

        if (version.isEmpty()) {
            version = guessVersionFromName(canonicalHome.getName());
        }
        majorVersion = parseMajorVersion(version);
        boolean isTomee = detectTomee(canonicalHome);

        String xmlText = FileUtil.readText(serverXml);
        TomcatXmlUtil.PortsSummary ports = TomcatXmlUtil.readServerXmlPorts(xmlText);

        String displayName = isTomee
                ? ("TomEE" + (version.isEmpty() ? "" : " (" + shortVersion(version) + ")"))
                : ("Tomcat " + (version.isEmpty() ? canonicalHome.getName() : shortVersion(version)));

        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("name", displayName);
        out.put("tomcatHome", canonicalHome.getAbsolutePath());
        out.put("serverInfo", serverInfo);
        out.put("version", version);
        out.put("majorVersion", Integer.valueOf(majorVersion));
        out.put("isTomee", Boolean.valueOf(isTomee));
        out.put("defaultHttpPort", Integer.valueOf(ports.httpPort != null ? ports.httpPort.intValue() : 8080));
        out.put("defaultAdminPort", Integer.valueOf(ports.shutdownPort != null ? ports.shutdownPort.intValue() : 8005));
        if (ports.httpsPort != null) {
            out.put("defaultHttpsPort", ports.httpsPort);
        }
        if (ports.ajpPort != null) {
            out.put("defaultAjpPort", ports.ajpPort);
        }
        return out;
    }

    public static List<Map<String, Object>> detectAll() {
        Set<File> candidates = new LinkedHashSet<File>();

        addEnvCandidate(candidates, System.getenv("CATALINA_HOME"));
        addEnvCandidate(candidates, System.getenv("CATALINA_BASE"));

        // Common Unix / macOS / Homebrew / Windows installation prefixes
        scanPrefix(candidates, new File("/opt/homebrew/opt"), "tomcat", true);
        scanPrefix(candidates, new File("/usr/local/opt"), "tomcat", true);
        scanPrefix(candidates, new File("/opt"), "tomcat", false);
        scanPrefix(candidates, new File("/opt"), "apache-tomcat", false);
        scanPrefix(candidates, new File("/opt"), "apache-tomee", false);
        scanPrefix(candidates, new File("/usr/local"), "tomcat", false);
        scanPrefix(candidates, new File("/usr/local"), "apache-tomcat", false);
        scanPrefix(candidates, new File("/usr/share"), "tomcat", false);

        String userHome = System.getProperty("user.home", "");
        if (!userHome.isEmpty()) {
            File homeDir = new File(userHome);
            scanPrefix(candidates, homeDir, "tomcat", false);
            scanPrefix(candidates, homeDir, "apache-tomcat", false);
            scanPrefix(candidates, homeDir, "apache-tomee", false);
            scanPrefix(candidates, new File(homeDir, "Library"), "Tomcat", false);
            scanPrefix(candidates, new File(homeDir, "tools"), "tomcat", false);
            scanPrefix(candidates, new File(homeDir, "tools"), "apache-tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Downloads"), "apache-tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Documents"), "tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Documents"), "apache-tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Documents"), "apache-tomee", false);
            scanPrefix(candidates, new File(homeDir, "Documents/tomcat"), "apache-tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Documents/tomcat"), "tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Documents/tomcat"), "apache-tomee", false);
            scanPrefix(candidates, new File(homeDir, "Documents/servers"), "apache-tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Documents/servers"), "tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Applications"), "apache-tomcat", false);
            scanPrefix(candidates, new File(homeDir, "Applications"), "tomcat", false);

            // Import existing IntelliJ IDEA SmartTomcat & AppServers entries
            importIdeaServers(candidates, homeDir);
        }

        // Windows standard roots
        scanPrefix(candidates, new File("C:\\"), "apache-tomcat", false);
        scanPrefix(candidates, new File("C:\\Program Files\\Apache Software Foundation"), "Tomcat", false);

        List<Map<String, Object>> results = new ArrayList<Map<String, Object>>();
        Set<String> seenPaths = new LinkedHashSet<String>();
        for (File dir : candidates) {
            try {
                File canonical = dir.getCanonicalFile();
                if (!seenPaths.add(canonical.getAbsolutePath())) {
                    continue;
                }
                Map<String, Object> probed = probe(canonical);
                results.add(probed);
            } catch (Exception ignored) {
                // Skip invalid or unreadable candidates.
            }
        }
        return results;
    }

    private static void addEnvCandidate(Set<File> out, String raw) {
        if (raw != null && !raw.trim().isEmpty()) {
            File dir = new File(raw.trim());
            if (dir.isDirectory()) {
                out.add(dir);
            }
        }
    }

    private static void scanPrefix(Set<File> out, File parent, String prefix, boolean checkLibexec) {
        if (parent == null || !parent.isDirectory()) {
            return;
        }
        File[] children = parent.listFiles();
        if (children == null) {
            return;
        }
        String lowerPrefix = prefix.toLowerCase(Locale.ROOT);
        for (File child : children) {
            if (!child.isDirectory()) {
                continue;
            }
            String lowerName = child.getName().toLowerCase(Locale.ROOT);
            if (lowerName.startsWith(lowerPrefix)) {
                if (checkLibexec) {
                    File libexec = new File(child, "libexec");
                    if (libexec.isDirectory()) {
                        out.add(libexec);
                    }
                }
                out.add(child);
            }
        }
    }

    private static void importIdeaServers(Set<File> out, File homeDir) {
        List<File> roots = new ArrayList<File>();
        roots.add(new File(homeDir, "Library/Application Support/JetBrains"));
        roots.add(new File(homeDir, ".config/JetBrains"));
        String appData = System.getenv("APPDATA");
        if (appData != null && !appData.isEmpty()) {
            roots.add(new File(appData, "JetBrains"));
        }

        for (File root : roots) {
            if (!root.isDirectory()) {
                continue;
            }
            File[] ides = root.listFiles();
            if (ides == null) {
                continue;
            }
            for (File ideDir : ides) {
                if (!ideDir.isDirectory()) {
                    continue;
                }
                File optionsDir = new File(ideDir, "options");
                parseSmartTomcatXml(out, new File(optionsDir, "smartTomcat.xml"), homeDir);
                parseAppServersXml(out, new File(optionsDir, "appServers.xml"), homeDir);
            }
        }
    }

    private static void parseSmartTomcatXml(Set<File> out, File xmlFile, File homeDir) {
        if (!xmlFile.isFile()) {
            return;
        }
        try {
            DocumentBuilder builder = TomcatXmlUtil.newSafeDocumentBuilder();
            Document doc = builder.parse(new InputSource(new StringReader(TomcatXmlUtil.stripBom(FileUtil.readText(xmlFile)))));
            NodeList options = doc.getElementsByTagName("option");
            for (int i = 0; i < options.getLength(); i++) {
                if (!(options.item(i) instanceof Element)) {
                    continue;
                }
                Element el = (Element) options.item(i);
                String name = el.getAttribute("name");
                String value = el.getAttribute("value");
                if ("path".equals(name) || "tomcatHome".equals(name) || "catalinaHome".equals(name)) {
                    addExpandedPath(out, value, homeDir);
                }
            }
        } catch (Exception ignored) {
        }
    }

    private static void parseAppServersXml(Set<File> out, File xmlFile, File homeDir) {
        if (!xmlFile.isFile()) {
            return;
        }
        try {
            DocumentBuilder builder = TomcatXmlUtil.newSafeDocumentBuilder();
            Document doc = builder.parse(new InputSource(new StringReader(TomcatXmlUtil.stripBom(FileUtil.readText(xmlFile)))));
            NodeList options = doc.getElementsByTagName("option");
            for (int i = 0; i < options.getLength(); i++) {
                if (!(options.item(i) instanceof Element)) {
                    continue;
                }
                Element el = (Element) options.item(i);
                if ("CATALINA_HOME".equals(el.getAttribute("name"))) {
                    addExpandedPath(out, el.getAttribute("value"), homeDir);
                }
            }
        } catch (Exception ignored) {
        }
    }

    private static void addExpandedPath(Set<File> out, String raw, File homeDir) {
        if (raw == null || raw.trim().isEmpty()) {
            return;
        }
        String expanded = raw.trim().replace("$USER_HOME$", homeDir.getAbsolutePath());
        File dir = new File(expanded);
        if (dir.isDirectory()) {
            out.add(dir);
        }
    }

    private static boolean detectTomee(File home) {
        File lib = new File(home, "lib");
        File[] files = lib.listFiles();
        if (files == null) {
            return false;
        }
        for (File f : files) {
            String lower = f.getName().toLowerCase(Locale.ROOT);
            if (lower.endsWith(".jar") && (lower.startsWith("tomee-") || lower.startsWith("openejb-core-"))) {
                return true;
            }
        }
        return false;
    }

    private static String guessVersionFromName(String name) {
        int dash = name.lastIndexOf('-');
        if (dash >= 0 && dash + 1 < name.length()) {
            String tail = name.substring(dash + 1);
            if (!tail.isEmpty() && Character.isDigit(tail.charAt(0))) {
                return tail;
            }
        }
        return "";
    }

    static int parseMajorVersion(String version) {
        if (version == null || version.trim().isEmpty()) {
            return 0;
        }
        String v = version.trim();
        int slash = v.indexOf('/');
        if (slash >= 0) {
            v = v.substring(slash + 1).trim();
        }
        StringBuilder digits = new StringBuilder();
        for (int i = 0; i < v.length(); i++) {
            char c = v.charAt(i);
            if (Character.isDigit(c)) {
                digits.append(c);
            } else {
                break;
            }
        }
        if (digits.length() == 0) {
            return 0;
        }
        try {
            return Integer.parseInt(digits.toString());
        } catch (NumberFormatException ignored) {
            return 0;
        }
    }

    private static String shortVersion(String version) {
        String s = version.trim();
        if (s.toLowerCase(Locale.ROOT).startsWith("apache tomcat/")) {
            s = s.substring("apache tomcat/".length()).trim();
        }
        return s;
    }

    private static String stripFourPartTrailingZero(String number) {
        String s = number.trim();
        String[] parts = s.split("\\.");
        if (parts.length == 4 && "0".equals(parts[3])) {
            return parts[0] + "." + parts[1] + "." + parts[2];
        }
        return s;
    }

    public static List<Map<String, Object>> detectJdks(File projectRoot, File openIdeaDataDir) {
        File resolvedDataDir = resolveOpenIdeaDataDir(openIdeaDataDir);
        Map<String, Map<String, Object>> byCanonicalHome = new LinkedHashMap<String, Map<String, Object>>();

        boolean hasProjectDefault = false;
        if (projectRoot != null && projectRoot.isDirectory()) {
            JavaTomlSettings projSettings = parseJavaSettingsToml(new File(projectRoot, ".openidea/settings.toml"));
            if (!projSettings.jdk.isEmpty()) {
                if (addJdkCandidate(byCanonicalHome, expandHomePath(projSettings.jdk), "project", true)) {
                    hasProjectDefault = true;
                }
            }
            if (!projSettings.jdtlsJdk.isEmpty()) {
                addJdkCandidate(byCanonicalHome, expandHomePath(projSettings.jdtlsJdk), "project", false);
            }
        }

        if (resolvedDataDir != null) {
            JavaTomlSettings globalSettings = parseJavaSettingsToml(new File(resolvedDataDir, "settings.toml"));
            if (!globalSettings.jdk.isEmpty()) {
                addJdkCandidate(
                        byCanonicalHome,
                        expandHomePath(globalSettings.jdk),
                        "openidea-settings",
                        !hasProjectDefault
                );
            }
            for (String added : globalSettings.addedJdks) {
                addJdkCandidate(byCanonicalHome, expandHomePath(added), "openidea-added", false);
            }
            if (!globalSettings.jdtlsJdk.isEmpty()) {
                addJdkCandidate(byCanonicalHome, expandHomePath(globalSettings.jdtlsJdk), "openidea-settings", false);
            }

            scanJdkSubdirs(byCanonicalHome, new File(resolvedDataDir, "tools/jdks"), "openidea-download");
        }

        String javaHomeEnv = System.getenv("JAVA_HOME");
        if (javaHomeEnv != null && !javaHomeEnv.trim().isEmpty()) {
            addJdkCandidate(byCanonicalHome, new File(javaHomeEnv.trim()), "java-home", false);
        }

        String currentJavaHome = System.getProperty("java.home", "");
        if (!currentJavaHome.isEmpty()) {
            File curDir = new File(currentJavaHome);
            if ("jre".equalsIgnoreCase(curDir.getName()) && curDir.getParentFile() != null) {
                if (!addJdkCandidate(byCanonicalHome, curDir.getParentFile(), "system", false)) {
                    addJdkCandidate(byCanonicalHome, curDir, "system", false);
                }
            } else {
                addJdkCandidate(byCanonicalHome, curDir, "system", false);
            }
        }

        String userHome = System.getProperty("user.home", "");
        if (!userHome.isEmpty()) {
            File homeDir = new File(userHome);
            scanJdkSubdirs(byCanonicalHome, new File("/Library/Java/JavaVirtualMachines"), "system");
            scanJdkSubdirs(byCanonicalHome, new File(homeDir, "Library/Java/JavaVirtualMachines"), "system");
            scanJdkSubdirs(byCanonicalHome, new File(homeDir, ".jdks"), "system");
            scanJdkSubdirs(byCanonicalHome, new File(homeDir, ".sdkman/candidates/java"), "system");
            scanHomebrewOpenJdks(byCanonicalHome, new File("/opt/homebrew/opt"), "system");
            scanHomebrewOpenJdks(byCanonicalHome, new File("/usr/local/opt"), "system");
            scanJdkSubdirs(byCanonicalHome, new File(homeDir, ".local/share/mise/installs/java"), "system");
            scanJdkSubdirs(byCanonicalHome, new File(homeDir, ".asdf/installs/java"), "system");
        } else {
            scanJdkSubdirs(byCanonicalHome, new File("/Library/Java/JavaVirtualMachines"), "system");
            scanHomebrewOpenJdks(byCanonicalHome, new File("/opt/homebrew/opt"), "system");
            scanHomebrewOpenJdks(byCanonicalHome, new File("/usr/local/opt"), "system");
        }

        scanJdkSubdirs(byCanonicalHome, new File("/usr/lib/jvm"), "system");

        String[] winVendors = new String[]{
                "Java", "Eclipse Adoptium", "AdoptOpenJDK", "Zulu",
                "Amazon Corretto", "Microsoft", "BellSoft", "Semeru", "SapMachine", "OpenJDK"
        };
        String programFiles = System.getenv("ProgramFiles");
        if (programFiles != null && !programFiles.trim().isEmpty()) {
            File pfDir = new File(programFiles.trim());
            for (String vendorDir : winVendors) {
                scanJdkSubdirs(byCanonicalHome, new File(pfDir, vendorDir), "system");
            }
        }
        String localAppData = System.getenv("LOCALAPPDATA");
        if (localAppData != null && !localAppData.trim().isEmpty()) {
            File programsDir = new File(localAppData.trim(), "Programs");
            for (String vendorDir : winVendors) {
                scanJdkSubdirs(byCanonicalHome, new File(programsDir, vendorDir), "system");
            }
        }

        List<Map<String, Object>> results = new ArrayList<Map<String, Object>>(byCanonicalHome.values());
        Collections.sort(results, new Comparator<Map<String, Object>>() {
            @Override
            public int compare(Map<String, Object> a, Map<String, Object> b) {
                boolean defA = Boolean.TRUE.equals(a.get("isProjectDefault"));
                boolean defB = Boolean.TRUE.equals(b.get("isProjectDefault"));
                if (defA != defB) {
                    return defA ? -1 : 1;
                }
                int rankA = jdkSourceRank((String) a.get("source"));
                int rankB = jdkSourceRank((String) b.get("source"));
                if (rankA != rankB) {
                    return Integer.compare(rankA, rankB);
                }
                int majA = a.get("majorVersion") instanceof Number ? ((Number) a.get("majorVersion")).intValue() : 0;
                int majB = b.get("majorVersion") instanceof Number ? ((Number) b.get("majorVersion")).intValue() : 0;
                if (majA != majB) {
                    return Integer.compare(majB, majA);
                }
                String nameA = String.valueOf(a.get("name"));
                String nameB = String.valueOf(b.get("name"));
                return nameA.compareToIgnoreCase(nameB);
            }
        });
        return results;
    }

    private static int jdkSourceRank(String source) {
        if ("project".equals(source)) {
            return 0;
        }
        if ("openidea-settings".equals(source)) {
            return 1;
        }
        if ("openidea-added".equals(source)) {
            return 2;
        }
        if ("openidea-download".equals(source)) {
            return 3;
        }
        if ("java-home".equals(source)) {
            return 4;
        }
        return 5;
    }

    private static File resolveOpenIdeaDataDir(File explicit) {
        if (explicit != null && explicit.isDirectory()) {
            return explicit;
        }
        String userHome = System.getProperty("user.home", "");
        String os = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
        if (os.contains("mac") && !userHome.isEmpty()) {
            File mac = new File(userHome, "Library/Application Support/ai.l0ng.openidea");
            if (mac.isDirectory()) {
                return mac;
            }
        }
        if (os.contains("win")) {
            String appData = System.getenv("APPDATA");
            if (appData != null && !appData.trim().isEmpty()) {
                File win = new File(appData.trim(), "ai.l0ng.openidea");
                if (win.isDirectory()) {
                    return win;
                }
            }
        }
        String xdg = System.getenv("XDG_DATA_HOME");
        if (xdg != null && !xdg.trim().isEmpty()) {
            File linux = new File(xdg.trim(), "ai.l0ng.openidea");
            if (linux.isDirectory()) {
                return linux;
            }
        }
        if (!userHome.isEmpty()) {
            File linuxDefault = new File(userHome, ".local/share/ai.l0ng.openidea");
            if (linuxDefault.isDirectory()) {
                return linuxDefault;
            }
        }
        return explicit;
    }

    private static File expandHomePath(String raw) {
        String s = raw == null ? "" : raw.trim();
        if (s.equals("~")) {
            return new File(System.getProperty("user.home", ""));
        }
        if (s.startsWith("~/") || s.startsWith("~\\")) {
            return new File(System.getProperty("user.home", ""), s.substring(2));
        }
        return new File(s);
    }

    private static void scanJdkSubdirs(
            Map<String, Map<String, Object>> out,
            File parent,
            String source) {
        if (parent == null || !parent.isDirectory()) {
            return;
        }
        File[] children = parent.listFiles();
        if (children == null) {
            return;
        }
        for (File child : children) {
            if (!child.isDirectory() || "current".equals(child.getName())) {
                continue;
            }
            addJdkCandidate(out, child, source, false);
        }
    }

    private static void scanHomebrewOpenJdks(
            Map<String, Map<String, Object>> out,
            File optDir,
            String source) {
        if (!optDir.isDirectory()) {
            return;
        }
        File[] children = optDir.listFiles();
        if (children == null) {
            return;
        }
        for (File child : children) {
            if (!child.isDirectory()) {
                continue;
            }
            if (child.getName().toLowerCase(Locale.ROOT).startsWith("openjdk")) {
                File brewHome = new File(child, "libexec/openjdk.jdk/Contents/Home");
                if (brewHome.isDirectory()) {
                    addJdkCandidate(out, brewHome, source, false);
                } else {
                    addJdkCandidate(out, child, source, false);
                }
            }
        }
    }

    private static boolean addJdkCandidate(
            Map<String, Map<String, Object>> out,
            File rawDir,
            String source,
            boolean isProjectDefault) {
        File resolved = normalizeJdkHome(rawDir);
        if (resolved == null) {
            return false;
        }
        String canonicalPath;
        try {
            canonicalPath = resolved.getCanonicalPath();
        } catch (Exception ignored) {
            canonicalPath = resolved.getAbsolutePath();
        }

        Map<String, Object> existing = out.get(canonicalPath);
        if (existing != null) {
            if (isProjectDefault) {
                existing.put("isProjectDefault", Boolean.TRUE);
            }
            String curSource = (String) existing.get("source");
            if (jdkSourceRank(source) < jdkSourceRank(curSource)) {
                existing.put("source", source);
            }
            return true;
        }

        Map<String, Object> info = probeJdk(new File(canonicalPath), source, isProjectDefault);
        if (info == null) {
            return false;
        }
        out.put(canonicalPath, info);
        return true;
    }

    static File normalizeJdkHome(File rawDir) {
        if (rawDir == null || !rawDir.isDirectory()) {
            return null;
        }
        String exe = isWindowsOs() ? "java.exe" : "java";
        if (new File(new File(rawDir, "bin"), exe).isFile()) {
            return rawDir;
        }
        File macBundle = new File(rawDir, "Contents/Home");
        if (macBundle.isDirectory() && new File(new File(macBundle, "bin"), exe).isFile()) {
            return macBundle;
        }
        File brewHome = new File(rawDir, "libexec/openjdk.jdk/Contents/Home");
        if (brewHome.isDirectory() && new File(new File(brewHome, "bin"), exe).isFile()) {
            return brewHome;
        }
        return null;
    }

    private static boolean isWindowsOs() {
        return System.getProperty("os.name", "").toLowerCase(Locale.ROOT).contains("win");
    }

    static int probeJdkMajorVersion(File rawDir) {
        File resolved = normalizeJdkHome(rawDir);
        if (resolved == null) {
            return 0;
        }
        File releaseFile = new File(resolved, "release");
        if (!releaseFile.isFile()) {
            return 0;
        }
        try {
            String content = FileUtil.readText(releaseFile);
            for (String rawLine : content.split("\\r?\\n")) {
                String line = rawLine.trim();
                if (line.startsWith("JAVA_VERSION=")) {
                    String ver = unquote(line.substring("JAVA_VERSION=".length()));
                    return parseJavaMajorFromReleaseVersion(ver);
                }
            }
        } catch (Exception ignored) {
        }
        return 0;
    }

    private static Map<String, Object> probeJdk(File home, String source, boolean isProjectDefault) {
        String javaVersion = "";
        String implementor = "";
        File releaseFile = new File(home, "release");
        if (releaseFile.isFile()) {
            try {
                String content = FileUtil.readText(releaseFile);
                for (String rawLine : content.split("\\r?\\n")) {
                    String line = rawLine.trim();
                    if (line.startsWith("JAVA_VERSION=")) {
                        javaVersion = unquote(line.substring("JAVA_VERSION=".length()));
                    } else if (line.startsWith("IMPLEMENTOR=")) {
                        implementor = unquote(line.substring("IMPLEMENTOR=".length()));
                    }
                }
            } catch (Exception ignored) {
            }
        }

        int major = parseJavaMajorFromReleaseVersion(javaVersion);
        if (major <= 0) {
            major = guessJavaMajorFromPath(home);
        }
        String vendor = shortVendorName(implementor);
        String verLabel = !javaVersion.isEmpty() ? javaVersion : (major > 0 ? Integer.toString(major) : home.getName());
        String displayName = vendor + " " + verLabel;

        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("name", displayName);
        out.put("home", home.getAbsolutePath());
        out.put("version", javaVersion);
        out.put("majorVersion", Integer.valueOf(major));
        out.put("vendor", vendor);
        out.put("source", source);
        out.put("isProjectDefault", Boolean.valueOf(isProjectDefault));
        return out;
    }

    private static String unquote(String raw) {
        String s = raw == null ? "" : raw.trim();
        if (s.length() >= 2 && ((s.startsWith("\"") && s.endsWith("\"")) || (s.startsWith("'") && s.endsWith("'")))) {
            return s.substring(1, s.length() - 1).trim();
        }
        return s;
    }

    static int parseJavaMajorFromReleaseVersion(String version) {
        if (version == null || version.trim().isEmpty()) {
            return 0;
        }
        String v = version.trim();
        if (v.startsWith("1.")) {
            v = v.substring(2);
        }
        StringBuilder digits = new StringBuilder();
        for (int i = 0; i < v.length(); i++) {
            char c = v.charAt(i);
            if (Character.isDigit(c)) {
                digits.append(c);
            } else {
                break;
            }
        }
        if (digits.length() == 0) {
            return 0;
        }
        try {
            return Integer.parseInt(digits.toString());
        } catch (NumberFormatException ignored) {
            return 0;
        }
    }

    private static int guessJavaMajorFromPath(File home) {
        String label = home.getName();
        if ("Home".equals(label) && home.getParentFile() != null && home.getParentFile().getParentFile() != null) {
            label = home.getParentFile().getParentFile().getName();
        }
        String lower = label.toLowerCase(Locale.ROOT);
        for (int i = 0; i < lower.length(); i++) {
            if (!Character.isDigit(lower.charAt(i))) {
                continue;
            }
            int j = i;
            while (j < lower.length() && Character.isDigit(lower.charAt(j))) {
                j++;
            }
            int val = Integer.parseInt(lower.substring(i, j));
            if (val == 1 && j + 1 < lower.length() && lower.charAt(j) == '.' && Character.isDigit(lower.charAt(j + 1))) {
                int k = j + 1;
                while (k < lower.length() && Character.isDigit(lower.charAt(k))) {
                    k++;
                }
                val = Integer.parseInt(lower.substring(j + 1, k));
            }
            if (val >= 7 && val <= 99) {
                return val;
            }
            i = j;
        }
        return 0;
    }

    private static String shortVendorName(String implementor) {
        String lower = implementor == null ? "" : implementor.toLowerCase(Locale.ROOT);
        if (lower.contains("adoptium") || lower.contains("temurin") || lower.contains("eclipse")) {
            return "Temurin";
        }
        if (lower.contains("amazon") || lower.contains("corretto")) {
            return "Corretto";
        }
        if (lower.contains("azul") || lower.contains("zulu")) {
            return "Zulu";
        }
        if (lower.contains("jetbrains")) {
            return "JBR";
        }
        if (lower.contains("bellsoft") || lower.contains("liberica")) {
            return "Liberica";
        }
        if (lower.contains("microsoft")) {
            return "Microsoft";
        }
        if (lower.contains("ibm") || lower.contains("semeru")) {
            return "Semeru";
        }
        if (lower.contains("sap")) {
            return "SapMachine";
        }
        if (lower.contains("oracle")) {
            return "Oracle JDK";
        }
        return "OpenJDK";
    }

    static final class JavaTomlSettings {
        String jdk = "";
        String jdtlsJdk = "";
        final List<String> addedJdks = new ArrayList<String>();
    }

    static JavaTomlSettings parseJavaSettingsToml(File tomlFile) {
        JavaTomlSettings out = new JavaTomlSettings();
        if (tomlFile == null || !tomlFile.isFile()) {
            return out;
        }
        try {
            String text = TomcatXmlUtil.stripBom(FileUtil.readText(tomlFile));
            String currentSection = "";
            String pendingArrayKey = null;
            StringBuilder arrayBuf = new StringBuilder();
            String[] lines = text.split("\\r?\\n");
            for (String rawLine : lines) {
                String clean = stripTomlComment(rawLine).trim();
                if (clean.isEmpty()) {
                    continue;
                }
                if (pendingArrayKey != null) {
                    arrayBuf.append(' ').append(clean);
                    if (hasClosingBracketOutsideStrings(arrayBuf.toString())) {
                        extractTomlStringArray(arrayBuf.toString(), out.addedJdks);
                        pendingArrayKey = null;
                        arrayBuf.setLength(0);
                    }
                    continue;
                }
                if (clean.startsWith("[") && clean.endsWith("]")) {
                    currentSection = clean.substring(1, clean.length() - 1).trim();
                    continue;
                }
                if (!"languages.java".equals(currentSection)) {
                    continue;
                }
                int eq = clean.indexOf('=');
                if (eq <= 0) {
                    continue;
                }
                String key = clean.substring(0, eq).trim();
                String val = clean.substring(eq + 1).trim();
                if ("jdk".equals(key)) {
                    String parsed = parseTomlStringValue(val);
                    if (!parsed.isEmpty()) {
                        out.jdk = parsed;
                    }
                } else if ("jdtlsJdk".equals(key) || "jdtls_jdk".equals(key)) {
                    String parsed = parseTomlStringValue(val);
                    if (!parsed.isEmpty()) {
                        out.jdtlsJdk = parsed;
                    }
                } else if ("addedJdks".equals(key) || "added_jdks".equals(key)) {
                    if (val.startsWith("[")) {
                        if (hasClosingBracketOutsideStrings(val)) {
                            extractTomlStringArray(val, out.addedJdks);
                        } else {
                            pendingArrayKey = key;
                            arrayBuf.setLength(0);
                            arrayBuf.append(val);
                        }
                    }
                }
            }
        } catch (Exception ignored) {
        }
        return out;
    }

    private static String stripTomlComment(String line) {
        boolean inDouble = false;
        boolean inSingle = false;
        for (int i = 0; i < line.length(); i++) {
            char c = line.charAt(i);
            if (c == '\\' && inDouble && i + 1 < line.length()) {
                i++;
                continue;
            }
            if (c == '"' && !inSingle) {
                inDouble = !inDouble;
            } else if (c == '\'' && !inDouble) {
                inSingle = !inSingle;
            } else if (c == '#' && !inDouble && !inSingle) {
                return line.substring(0, i);
            }
        }
        return line;
    }

    private static String parseTomlStringValue(String val) {
        if (val.length() >= 2 && val.startsWith("\"")) {
            StringBuilder sb = new StringBuilder();
            for (int i = 1; i < val.length(); i++) {
                char c = val.charAt(i);
                if (c == '\\' && i + 1 < val.length()) {
                    sb.append(val.charAt(++i));
                } else if (c == '"') {
                    return sb.toString().trim();
                } else {
                    sb.append(c);
                }
            }
        } else if (val.length() >= 2 && val.startsWith("'")) {
            int end = val.indexOf('\'', 1);
            if (end > 0) {
                return val.substring(1, end).trim();
            }
        }
        return "";
    }

    private static boolean hasClosingBracketOutsideStrings(String s) {
        boolean inDouble = false;
        boolean inSingle = false;
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '\\' && inDouble && i + 1 < s.length()) {
                i++;
                continue;
            }
            if (c == '"' && !inSingle) {
                inDouble = !inDouble;
            } else if (c == '\'' && !inDouble) {
                inSingle = !inSingle;
            } else if (c == ']' && !inDouble && !inSingle) {
                return true;
            }
        }
        return false;
    }

    private static void extractTomlStringArray(String raw, List<String> out) {
        boolean inDouble = false;
        boolean inSingle = false;
        StringBuilder cur = new StringBuilder();
        for (int i = 0; i < raw.length(); i++) {
            char c = raw.charAt(i);
            if (inDouble) {
                if (c == '\\' && i + 1 < raw.length()) {
                    cur.append(raw.charAt(++i));
                } else if (c == '"') {
                    String item = cur.toString().trim();
                    if (!item.isEmpty()) {
                        out.add(item);
                    }
                    cur.setLength(0);
                    inDouble = false;
                } else {
                    cur.append(c);
                }
            } else if (inSingle) {
                if (c == '\'') {
                    String item = cur.toString().trim();
                    if (!item.isEmpty()) {
                        out.add(item);
                    }
                    cur.setLength(0);
                    inSingle = false;
                } else {
                    cur.append(c);
                }
            } else if (c == '"') {
                inDouble = true;
                cur.setLength(0);
            } else if (c == '\'') {
                inSingle = true;
                cur.setLength(0);
            }
        }
    }
}
