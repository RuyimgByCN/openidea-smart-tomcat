package io.openidea.smarttomcat;

import org.w3c.dom.Document;
import org.w3c.dom.NodeList;
import org.xml.sax.InputSource;

import javax.xml.parsers.DocumentBuilder;
import java.io.File;
import java.io.StringReader;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/**
 * Resolves module classes directories and runtime Maven/Gradle/WEB-INF/lib JARs without building a WAR.
 */
public final class ClasspathResolver {

    private ClasspathResolver() {}

    public static Result resolve(Map<String, Object> spec) {
        String projectRoot = JsonUtil.str(spec, "projectRoot", "");
        String modulePath = JsonUtil.str(spec, "modulePath", ".");
        String deploymentDir = JsonUtil.str(spec, "deploymentDir", "");
        boolean includeProvided = JsonUtil.bool(spec, "includeProvided", false);
        List<String> extraClasspath = JsonUtil.stringList(spec, "extraClasspath");
        List<Map<String, Object>> dependencies = JsonUtil.objectList(spec, "dependencies");
        List<String> siblingModules = JsonUtil.stringList(spec, "siblingModules");

        Set<String> classesDirs = new LinkedHashSet<String>();
        Set<String> jarFiles = new LinkedHashSet<String>();
        Set<String> seenJarNames = new LinkedHashSet<String>();
        List<String> missingArtifacts = new ArrayList<String>();

        File rootDir = projectRoot.isEmpty() ? null : new File(projectRoot);
        File modDir = resolveAgainst(rootDir, modulePath);
        File deployDir = resolveAgainst(rootDir, deploymentDir);

        // 1. Primary module output directories (Maven, Gradle, IDEA, exploded WEB-INF/classes)
        collectModuleOutputDirs(modDir, classesDirs);
        if (deployDir != null) {
            addIfDir(new File(deployDir, "WEB-INF/classes"), classesDirs);
        }

        // 2. Sibling reactor / workspace modules
        for (String sibling : siblingModules) {
            File sibDir = resolveAgainst(rootDir, sibling);
            collectModuleOutputDirs(sibDir, classesDirs);
        }

        // 3. Exploded WEB-INF/lib or Gradle build/libs JARs inside deployment/module
        if (deployDir != null) {
            collectJarsInDir(new File(deployDir, "WEB-INF/lib"), jarFiles, seenJarNames);
        }
        if (modDir != null) {
            File targetDir = new File(modDir, "target");
            if (targetDir.isDirectory()) {
                collectJarsInDir(new File(targetDir, "dependency"), jarFiles, seenJarNames);
                File[] targetEntries = targetDir.listFiles();
                if (targetEntries != null) {
                    for (File entry : targetEntries) {
                        if (entry.isDirectory()) {
                            collectJarsInDir(new File(entry, "WEB-INF/lib"), jarFiles, seenJarNames);
                        }
                    }
                }
            }
            File buildInstallDir = new File(modDir, "build/install");
            if (buildInstallDir.isDirectory()) {
                File[] installs = buildInstallDir.listFiles();
                if (installs != null) {
                    for (File entry : installs) {
                        if (entry.isDirectory()) {
                            collectJarsInDir(new File(entry, "lib"), jarFiles, seenJarNames);
                        }
                    }
                }
            }
        }

        // 4. Extra classpath entries (either directories or JAR files)
        for (String rawExtra : extraClasspath) {
            File f = resolveAgainst(rootDir, rawExtra);
            if (f == null || !f.exists()) {
                continue;
            }
            String canonical = canonicalPath(f);
            if (f.isDirectory()) {
                classesDirs.add(canonical);
            } else if (f.isFile() && f.getName().toLowerCase(Locale.ROOT).endsWith(".jar")) {
                if (seenJarNames.add(f.getName())) {
                    jarFiles.add(canonical);
                }
            }
        }

        // 5. Resolved dependency coordinates from OpenIDEA BuildGraph (Maven/Gradle caches)
        if (!dependencies.isEmpty()) {
            File mavenRepo = findMavenLocalRepo();
            File gradleCache = findGradleFilesCache();
            for (Map<String, Object> dep : dependencies) {
                String group = JsonUtil.str(dep, "group", "").trim();
                String artifact = JsonUtil.str(dep, "artifact", "").trim();
                String version = JsonUtil.str(dep, "version", "").trim();
                String scope = JsonUtil.str(dep, "scope", "").trim().toLowerCase(Locale.ROOT);
                if (group.isEmpty() || artifact.isEmpty() || version.isEmpty()) {
                    continue;
                }
                if (isExcludedScope(scope, includeProvided)) {
                    continue;
                }
                File resolved = resolveDependencyJar(mavenRepo, gradleCache, group, artifact, version);
                if (resolved != null && resolved.isFile()) {
                    if (seenJarNames.add(resolved.getName())) {
                        jarFiles.add(canonicalPath(resolved));
                    }
                } else {
                    missingArtifacts.add(group + ":" + artifact + ":" + version);
                }
            }
        }

        Result result = new Result();
        result.classesDirs.addAll(classesDirs);
        result.jarFiles.addAll(jarFiles);
        result.missingArtifacts.addAll(missingArtifacts);
        return result;
    }

    private static boolean isExcludedScope(String scope, boolean includeProvided) {
        if (scope.isEmpty() || "compile".equals(scope) || "runtime".equals(scope)
                || "runtimeclasspath".equals(scope) || "compileclasspath".equals(scope)) {
            return false;
        }
        if (scope.contains("test")) {
            return true;
        }
        if ("provided".equals(scope) || "providedcompile".equals(scope) || "providedruntime".equals(scope)) {
            return !includeProvided;
        }
        if ("system".equals(scope) || "import".equals(scope)) {
            return true;
        }
        return false;
    }

    private static void collectModuleOutputDirs(File modDir, Set<String> classesDirs) {
        if (modDir == null || !modDir.isDirectory()) {
            return;
        }
        List<String> rels = Arrays.asList(
                "target/classes",
                "build/classes/java/main",
                "build/classes/kotlin/main",
                "build/classes/groovy/main",
                "build/resources/main",
                "out/production/" + modDir.getName(),
                "out/production/classes",
                "WebContent/WEB-INF/classes",
                "web/WEB-INF/classes",
                "src/main/webapp/WEB-INF/classes"
        );
        for (String rel : rels) {
            addIfDir(new File(modDir, rel), classesDirs);
        }
    }

    private static void addIfDir(File dir, Set<String> out) {
        if (dir != null && dir.isDirectory()) {
            out.add(canonicalPath(dir));
        }
    }

    private static void collectJarsInDir(File dir, Set<String> jarFiles, Set<String> seenJarNames) {
        if (dir == null || !dir.isDirectory()) {
            return;
        }
        File[] files = dir.listFiles();
        if (files == null) {
            return;
        }
        Arrays.sort(files);
        for (File f : files) {
            if (f.isFile() && f.getName().toLowerCase(Locale.ROOT).endsWith(".jar")) {
                if (seenJarNames.add(f.getName())) {
                    jarFiles.add(canonicalPath(f));
                }
            }
        }
    }

    static File findMavenLocalRepo() {
        String customProp = System.getProperty("maven.repo.local");
        if (customProp != null && !customProp.trim().isEmpty()) {
            File f = new File(customProp.trim());
            if (f.isDirectory()) {
                return f;
            }
        }
        String userHome = System.getProperty("user.home", "");
        if (!userHome.isEmpty()) {
            File settings = new File(userHome, ".m2/settings.xml");
            if (settings.isFile()) {
                String localRepo = parseMavenLocalRepoFromSettings(settings);
                if (localRepo != null) {
                    File f = new File(localRepo);
                    if (f.isDirectory()) {
                        return f;
                    }
                }
            }
            File defaultRepo = new File(userHome, ".m2/repository");
            if (defaultRepo.isDirectory()) {
                return defaultRepo;
            }
        }
        return null;
    }

    private static String parseMavenLocalRepoFromSettings(File settingsXml) {
        try {
            DocumentBuilder builder = TomcatXmlUtil.newSafeDocumentBuilder();
            Document doc = builder.parse(new InputSource(new StringReader(TomcatXmlUtil.stripBom(FileUtil.readText(settingsXml)))));
            NodeList nodes = doc.getElementsByTagName("localRepository");
            if (nodes.getLength() > 0) {
                String text = nodes.item(0).getTextContent();
                if (text != null && !text.trim().isEmpty()) {
                    return text.trim().replace("${user.home}", System.getProperty("user.home", ""));
                }
            }
        } catch (Exception ignored) {
        }
        return null;
    }

    static File findGradleFilesCache() {
        String gradleUserHome = System.getenv("GRADLE_USER_HOME");
        File base = (gradleUserHome != null && !gradleUserHome.trim().isEmpty())
                ? new File(gradleUserHome.trim())
                : new File(System.getProperty("user.home", ""), ".gradle");
        File filesCache = new File(base, "caches/modules-2/files-2.1");
        return filesCache.isDirectory() ? filesCache : null;
    }

    static File resolveDependencyJar(File mavenRepo, File gradleCache, String group, String artifact, String version) {
        String jarName = artifact + "-" + version + ".jar";
        if (mavenRepo != null) {
            String relGroup = group.replace('.', File.separatorChar);
            File mavenJar = new File(new File(new File(new File(mavenRepo, relGroup), artifact), version), jarName);
            if (mavenJar.isFile()) {
                return mavenJar;
            }
        }
        if (gradleCache != null) {
            File versionDir = new File(new File(new File(gradleCache, group), artifact), version);
            if (versionDir.isDirectory()) {
                try (DirectoryStream<Path> stream = Files.newDirectoryStream(versionDir.toPath())) {
                    for (Path hashPath : stream) {
                        if (Files.isDirectory(hashPath)) {
                            File candidate = new File(hashPath.toFile(), jarName);
                            if (candidate.isFile()) {
                                return candidate;
                            }
                        }
                    }
                } catch (Exception ignored) {
                }
            }
        }
        return null;
    }

    private static File resolveAgainst(File root, String path) {
        if (path == null || path.trim().isEmpty()) {
            return null;
        }
        File f = new File(path.trim());
        if (f.isAbsolute() || root == null) {
            return f;
        }
        return new File(root, path.trim());
    }

    private static String canonicalPath(File f) {
        try {
            return f.getCanonicalPath();
        } catch (Exception ignored) {
            return f.getAbsolutePath();
        }
    }

    public static final class Result {
        public final List<String> classesDirs = new ArrayList<String>();
        public final List<String> jarFiles = new ArrayList<String>();
        public final List<String> missingArtifacts = new ArrayList<String>();

        public Map<String, Object> toMap() {
            Map<String, Object> map = new LinkedHashMap<String, Object>();
            map.put("classesDirs", classesDirs);
            map.put("jarFiles", jarFiles);
            map.put("missingArtifacts", missingArtifacts);
            return map;
        }
    }
}
