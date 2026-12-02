package io.openidea.smarttomcat;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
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
                copyDirectory(child, target);
            } else if (child.isFile()) {
                copyFile(child, target);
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
        File parent = dst.getParentFile();
        if (parent != null && !parent.exists() && !parent.mkdirs()) {
            throw new IOException("Failed to create directory: " + parent);
        }
        try (FileInputStream in = new FileInputStream(src);
             FileOutputStream out = new FileOutputStream(dst)) {
            byte[] buf = new byte[8192];
            int n;
            while ((n = in.read(buf)) >= 0) {
                if (n > 0) {
                    out.write(buf, 0, n);
                }
            }
        }
    }

    public static void deleteContents(File dir) throws IOException {
        if (dir == null || !dir.isDirectory()) {
            return;
        }
        File[] children = dir.listFiles();
        if (children == null) {
            return;
        }
        for (File child : children) {
            deleteRecursively(child);
        }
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
