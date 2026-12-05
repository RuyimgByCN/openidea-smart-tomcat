package io.openidea.smarttomcat;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/**
 * Java 8 file I/O utilities for the SmartTomcat launcher.
 */
public final class FileUtil {

    private FileUtil() {}

    public static Path resolveRealOrCanonical(File file) throws IOException {
        if (file == null) {
            throw new IOException("Path is null");
        }
        Path current = file.toPath().toAbsolutePath().normalize();
        if (Files.exists(current)) {
            return current.toRealPath();
        }
        List<Path> tail = new ArrayList<Path>();
        while (current != null && !Files.exists(current)) {
            Path name = current.getFileName();
            if (name != null) {
                tail.add(name);
            }
            current = current.getParent();
        }
        Path base = current != null ? current.toRealPath() : file.toPath().toAbsolutePath().normalize();
        for (int i = tail.size() - 1; i >= 0; i--) {
            base = base.resolve(tail.get(i));
        }
        return base.normalize();
    }

    public static boolean isSamePath(File a, File b) throws IOException {
        if (a == null || b == null) {
            return false;
        }
        Path pa = a.toPath();
        Path pb = b.toPath();
        if (Files.exists(pa) && Files.exists(pb) && Files.isSameFile(pa, pb)) {
            return true;
        }
        return resolveRealOrCanonical(a).equals(resolveRealOrCanonical(b));
    }

    public static String readText(File file) throws IOException {
        byte[] bytes = readAllBytes(file);
        return new String(bytes, StandardCharsets.UTF_8);
    }

    public static byte[] readAllBytes(File file) throws IOException {
        try (InputStream in = new FileInputStream(file)) {
            return readAllBytes(in);
        }
    }

    public static byte[] readAllBytes(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buf = new byte[8192];
        int n;
        while ((n = in.read(buf)) >= 0) {
            if (n > 0) {
                out.write(buf, 0, n);
            }
        }
        return out.toByteArray();
    }

    public static void writeText(File file, String content) throws IOException {
        File parent = file.getParentFile();
        if (parent != null && !parent.exists() && !parent.mkdirs()) {
            throw new IOException("Failed to create directory: " + parent);
        }
        try (FileOutputStream out = new FileOutputStream(file)) {
            out.write(content.getBytes(StandardCharsets.UTF_8));
        }
    }

    public static boolean writeTextIfChanged(File file, String content) throws IOException {
        byte[] bytes = content.getBytes(StandardCharsets.UTF_8);
        if (file.isFile() && file.length() == bytes.length && Arrays.equals(readAllBytes(file), bytes)) {
            return false;
        }
        File parent = file.getParentFile();
        if (parent != null && !parent.exists() && !parent.mkdirs()) {
            throw new IOException("Failed to create directory: " + parent);
        }
        try (FileOutputStream out = new FileOutputStream(file)) {
            out.write(bytes);
        }
        return true;
    }

    public static void copyDirectory(File src, File dst) throws IOException {
        if (src == null || !src.isDirectory()) {
            return;
        }
        if (dst == null) {
            throw new IOException("Destination directory is null");
        }
        Path realSrc = resolveRealOrCanonical(src);
        Path realDst = resolveRealOrCanonical(dst);
        if (isSamePath(src, dst) || realDst.startsWith(realSrc)) {
            throw new IOException("Refusing to copy directory into itself or an alias: " + src + " -> " + dst);
        }
        copyDirectoryInternal(src, dst);
    }

    private static void copyDirectoryInternal(File src, File dst) throws IOException {
        if (!dst.exists() && !dst.mkdirs()) {
            throw new IOException("Failed to create directory: " + dst);
        }
        File[] children = src.listFiles();
        if (children == null) {
            return;
        }
        for (File child : children) {
            File target = new File(dst, child.getName());
            if (child.isDirectory()) {
                copyDirectoryInternal(child, target);
            } else if (child.isFile()) {
                copyFileInternal(child, target);
            }
        }
    }

    public static void copyFile(File src, File dst) throws IOException {
        if (src == null || !src.isFile()) {
            throw new IOException("Source file does not exist: " + src);
        }
        if (dst == null) {
            throw new IOException("Destination file is null");
        }
        if (isSamePath(src, dst)) {
            throw new IOException("Refusing to copy file onto itself or an alias: " + src + " -> " + dst);
        }
        copyFileInternal(src, dst);
    }

    private static void copyFileInternal(File src, File dst) throws IOException {
        long srcLen = src.length();
        long srcMtime = src.lastModified();
        if (dst.isFile() && dst.length() == srcLen && dst.lastModified() == srcMtime) {
            return;
        }
        File parent = dst.getParentFile();
        if (parent != null && !parent.exists() && !parent.mkdirs()) {
            throw new IOException("Failed to create directory: " + parent);
        }
        Path srcPath = src.toPath();
        Path dstPath = dst.toPath();
        try {
            Files.copy(srcPath, dstPath, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.COPY_ATTRIBUTES);
        } catch (IOException ignored) {
            Files.copy(srcPath, dstPath, StandardCopyOption.REPLACE_EXISTING);
            if (srcMtime > 0L) {
                dst.setLastModified(srcMtime);
            }
        }
    }

    public static boolean isPathStrictlyInsideBoundary(Path boundaryRoot, Path candidate) {
        return boundaryRoot != null && candidate != null && candidate.startsWith(boundaryRoot);
    }

    public static Path resolveSafeSubdirectory(File boundaryRoot, String... segments) throws IOException {
        if (boundaryRoot == null) {
            return null;
        }
        Path basePath = boundaryRoot.toPath();
        if (!Files.exists(basePath, LinkOption.NOFOLLOW_LINKS)
                || Files.isSymbolicLink(basePath)
                || !Files.isDirectory(basePath, LinkOption.NOFOLLOW_LINKS)) {
            return null;
        }
        Path realBase = basePath.toRealPath();
        Path current = realBase;
        if (segments != null) {
            for (String seg : segments) {
                if (seg == null || seg.isEmpty()) {
                    continue;
                }
                Path next = current.resolve(seg);
                if (!Files.exists(next, LinkOption.NOFOLLOW_LINKS)
                        || Files.isSymbolicLink(next)
                        || !Files.isDirectory(next, LinkOption.NOFOLLOW_LINKS)) {
                    return null;
                }
                Path realNext = next.toRealPath();
                if (!isPathStrictlyInsideBoundary(realBase, realNext)) {
                    return null;
                }
                current = realNext;
            }
        }
        return current;
    }

    public static void deleteContentsWithin(File boundaryRoot, String... segments) throws IOException {
        Path safeDir = resolveSafeSubdirectory(boundaryRoot, segments);
        if (safeDir != null) {
            deleteContents(safeDir.toFile());
        }
    }

    public static void deleteContents(File dir) throws IOException {
        if (dir == null) {
            return;
        }
        Path dirPath = dir.toPath();
        if (!Files.exists(dirPath, LinkOption.NOFOLLOW_LINKS)
                || Files.isSymbolicLink(dirPath)
                || !Files.isDirectory(dirPath, LinkOption.NOFOLLOW_LINKS)) {
            return;
        }
        Path realDir = dirPath.toRealPath();
        try (DirectoryStream<Path> stream = Files.newDirectoryStream(realDir)) {
            for (Path child : stream) {
                deleteRecursivelyWithin(child, realDir);
            }
        }
    }

    private static void deleteRecursivelyWithin(Path target, Path boundaryRoot) throws IOException {
        if (target == null || !Files.exists(target, LinkOption.NOFOLLOW_LINKS)) {
            return;
        }
        Path parent = target.getParent();
        if (parent == null || !isPathStrictlyInsideBoundary(boundaryRoot, parent.toRealPath())) {
            return;
        }
        BasicFileAttributes attrs = Files.readAttributes(target, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
        if (attrs.isSymbolicLink()) {
            Files.deleteIfExists(target);
            return;
        }
        Path realTarget = target.toRealPath();
        if (!isPathStrictlyInsideBoundary(boundaryRoot, realTarget)) {
            return;
        }
        if (attrs.isDirectory()) {
            try (DirectoryStream<Path> stream = Files.newDirectoryStream(realTarget)) {
                for (Path child : stream) {
                    deleteRecursivelyWithin(child, boundaryRoot);
                }
            }
        }
        Files.deleteIfExists(realTarget);
    }

    public static void deleteRecursively(File target) throws IOException {
        if (target == null || !Files.exists(target.toPath(), java.nio.file.LinkOption.NOFOLLOW_LINKS)) {
            return;
        }
        if (target.isDirectory() && !Files.isSymbolicLink(target.toPath())) {
            File[] children = target.listFiles();
            if (children != null) {
                for (File child : children) {
                    deleteRecursively(child);
                }
            }
        }
        if (!target.delete()) {
            throw new IOException("Failed to delete: " + target);
        }
    }
}
