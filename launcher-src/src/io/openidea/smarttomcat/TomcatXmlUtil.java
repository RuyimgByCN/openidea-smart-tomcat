package io.openidea.smarttomcat;

import org.w3c.dom.Document;
import org.w3c.dom.Element;
import org.w3c.dom.Node;
import org.w3c.dom.NodeList;
import org.xml.sax.InputSource;

import javax.xml.XMLConstants;
import javax.xml.parsers.DocumentBuilder;
import javax.xml.parsers.DocumentBuilderFactory;
import javax.xml.transform.OutputKeys;
import javax.xml.transform.Transformer;
import javax.xml.transform.TransformerFactory;
import javax.xml.transform.dom.DOMSource;
import javax.xml.transform.stream.StreamResult;
import java.io.File;
import java.io.StringReader;
import java.io.StringWriter;
import java.util.ArrayList;
import java.util.List;

/**
 * Safe DOM XML helpers for server.xml port/SSL/AJP patching and Tomcat 7–11 context.xml generation.
 */
public final class TomcatXmlUtil {

    private TomcatXmlUtil() {}

    public static DocumentBuilder newSafeDocumentBuilder() throws Exception {
        DocumentBuilderFactory factory = DocumentBuilderFactory.newInstance();
        try {
            factory.setFeature(XMLConstants.FEATURE_SECURE_PROCESSING, true);
            factory.setFeature("http://apache.org/xml/features/disallow-doctype-decl", true);
            factory.setFeature("http://xml.org/sax/features/external-general-entities", false);
            factory.setFeature("http://xml.org/sax/features/external-parameter-entities", false);
        } catch (Exception ignored) {
            // Best-effort hardening across JDK implementations.
        }
        factory.setXIncludeAware(false);
        factory.setExpandEntityReferences(false);
        return factory.newDocumentBuilder();
    }

    public static String normalizeContextPath(String raw) {
        if (raw == null) {
            return "/";
        }
        String trimmed = raw.trim();
        if (trimmed.isEmpty() || "/".equals(trimmed)) {
            return "/";
        }
        while (trimmed.endsWith("/") && trimmed.length() > 1) {
            trimmed = trimmed.substring(0, trimmed.length() - 1);
        }
        if (!trimmed.startsWith("/")) {
            trimmed = "/" + trimmed;
        }
        return trimmed;
    }

    /**
     * Converts a context path into Tomcat's Catalina/localhost XML filename (without .xml).
     * "/" -> "ROOT", "/app" -> "app", "/a/b" -> "a#b".
     */
    public static String contextXmlBaseName(String contextPath) {
        String norm = normalizeContextPath(contextPath);
        if ("/".equals(norm)) {
            return "ROOT";
        }
        String stripped = norm.substring(1);
        return stripped.replace('/', '#');
    }

    public static String patchServerXml(
            String rawXml,
            int httpPort,
            int adminPort,
            boolean ajpEnabled,
            int ajpPort,
            boolean sslEnabled,
            int sslPort,
            String sslKeystorePath,
            String sslKeystorePass,
            String sslKeystoreType,
            int majorVersion,
            String uriEncoding) throws Exception {
        String cleaned = stripBom(rawXml);
        DocumentBuilder builder = newSafeDocumentBuilder();
        Document doc = builder.parse(new InputSource(new StringReader(cleaned)));
        Element root = doc.getDocumentElement();
        if (root != null && "Server".equals(root.getTagName())) {
            root.setAttribute("port", String.valueOf(adminPort));
            if (root.getAttribute("address") == null || root.getAttribute("address").trim().isEmpty()) {
                root.setAttribute("address", "127.0.0.1");
            }
            if (root.getAttribute("shutdown") == null || root.getAttribute("shutdown").trim().isEmpty()) {
                root.setAttribute("shutdown", "SHUTDOWN");
            }
        }

        NodeList hosts = doc.getElementsByTagName("Host");
        List<Element> hostList = new ArrayList<Element>();
        for (int i = 0; i < hosts.getLength(); i++) {
            Node n = hosts.item(i);
            if (n instanceof Element) {
                hostList.add((Element) n);
            }
        }
        for (Element hostEl : hostList) {
            removeDirectChildren(hostEl, "Context");
        }

        NodeList connectors = doc.getElementsByTagName("Connector");
        boolean patchedHttp = false;
        boolean patchedHttps = false;
        boolean patchedAjp = false;
        Element patchedHttpConn = null;
        List<Element> sslConnectors = new ArrayList<Element>();
        Element firstService = null;
        NodeList services = doc.getElementsByTagName("Service");
        if (services.getLength() > 0 && services.item(0) instanceof Element) {
            firstService = (Element) services.item(0);
        }

        String encoding = (uriEncoding == null || uriEncoding.trim().isEmpty()) ? "UTF-8" : uriEncoding.trim();
        String ksType = (sslKeystoreType == null || sslKeystoreType.trim().isEmpty()) ? "PKCS12" : sslKeystoreType.trim();
        String ksPass = (sslKeystorePass == null || sslKeystorePass.isEmpty()) ? "changeit" : sslKeystorePass;

        for (int i = 0; i < connectors.getLength(); i++) {
            Node node = connectors.item(i);
            if (!(node instanceof Element)) {
                continue;
            }
            Element conn = (Element) node;
            String protocol = conn.getAttribute("protocol");
            String scheme = conn.getAttribute("scheme");
            String sslAttr = conn.getAttribute("SSLEnabled");
            boolean isAjp = protocol != null && protocol.toUpperCase().contains("AJP");
            boolean isSsl = "true".equalsIgnoreCase(sslAttr) || "https".equalsIgnoreCase(scheme);

            if (!isAjp && !isSsl && !patchedHttp) {
                conn.setAttribute("port", String.valueOf(httpPort));
                conn.setAttribute("URIEncoding", encoding);
                if (sslEnabled && sslPort > 0) {
                    conn.setAttribute("redirectPort", String.valueOf(sslPort));
                } else {
                    conn.removeAttribute("redirectPort");
                }
                patchedHttp = true;
                patchedHttpConn = conn;
            } else if (isAjp && ajpEnabled && ajpPort > 0 && !patchedAjp) {
                conn.setAttribute("port", String.valueOf(ajpPort));
                if (sslEnabled && sslPort > 0) {
                    conn.setAttribute("redirectPort", String.valueOf(sslPort));
                } else {
                    conn.removeAttribute("redirectPort");
                }
                patchedAjp = true;
            } else if (isSsl) {
                sslConnectors.add(conn);
                if (sslEnabled && sslPort > 0 && !patchedHttps) {
                    conn.setAttribute("port", String.valueOf(sslPort));
                    conn.setAttribute("URIEncoding", encoding);
                    applyKeystoreToSslConnector(doc, conn, sslKeystorePath, ksPass, ksType, majorVersion);
                    patchedHttps = true;
                }
            }
        }

        if (!sslEnabled || sslPort <= 0) {
            if (patchedHttpConn != null) {
                patchedHttpConn.removeAttribute("redirectPort");
            }
            for (Element sslConn : sslConnectors) {
                Node parent = sslConn.getParentNode();
                if (parent != null) {
                    parent.removeChild(sslConn);
                }
            }
        }

        if (!patchedHttp && firstService != null) {
            Element conn = doc.createElement("Connector");
            conn.setAttribute("port", String.valueOf(httpPort));
            conn.setAttribute("protocol", "HTTP/1.1");
            conn.setAttribute("connectionTimeout", "20000");
            conn.setAttribute("URIEncoding", encoding);
            if (sslEnabled && sslPort > 0) {
                conn.setAttribute("redirectPort", String.valueOf(sslPort));
            }
            firstService.insertBefore(conn, firstService.getFirstChild());
        }

        if (ajpEnabled && ajpPort > 0 && !patchedAjp && firstService != null) {
            Element ajpConn = doc.createElement("Connector");
            ajpConn.setAttribute("protocol", "AJP/1.3");
            ajpConn.setAttribute("address", "127.0.0.1");
            ajpConn.setAttribute("port", String.valueOf(ajpPort));
            ajpConn.setAttribute("redirectPort", String.valueOf(sslEnabled && sslPort > 0 ? sslPort : 8443));
            ajpConn.setAttribute("secretRequired", "false");
            insertConnectorInService(firstService, ajpConn);
        }

        if (sslEnabled && sslPort > 0 && !patchedHttps && firstService != null) {
            Element sslConn = doc.createElement("Connector");
            sslConn.setAttribute("port", String.valueOf(sslPort));
            sslConn.setAttribute("protocol", "org.apache.coyote.http11.Http11NioProtocol");
            sslConn.setAttribute("maxThreads", "150");
            sslConn.setAttribute("SSLEnabled", "true");
            sslConn.setAttribute("scheme", "https");
            sslConn.setAttribute("secure", "true");
            sslConn.setAttribute("bindOnInit", "false");
            sslConn.setAttribute("URIEncoding", encoding);
            applyKeystoreToSslConnector(doc, sslConn, sslKeystorePath, ksPass, ksType, majorVersion);
            insertConnectorInService(firstService, sslConn);
        }

        return serializeDocument(doc);
    }

    private static void applyKeystoreToSslConnector(
            Document doc,
            Element sslConn,
            String keystorePath,
            String keystorePass,
            String keystoreType,
            int majorVersion) {
        if (keystorePath == null || keystorePath.trim().isEmpty()) {
            return;
        }
        String ks = keystorePath.trim();
        if (majorVersion > 0 && majorVersion <= 7) {
            sslConn.setAttribute("clientAuth", "false");
            sslConn.setAttribute("sslProtocol", "TLS");
            sslConn.setAttribute("keystoreFile", ks);
            sslConn.setAttribute("keystorePass", keystorePass);
            sslConn.setAttribute("keystoreType", keystoreType);
            return;
        }
        Element sslHost = findFirstChildElement(sslConn, "SSLHostConfig");
        if (sslHost == null) {
            sslHost = doc.createElement("SSLHostConfig");
            sslConn.appendChild(sslHost);
        }
        Element cert = findFirstChildElement(sslHost, "Certificate");
        if (cert == null) {
            cert = doc.createElement("Certificate");
            sslHost.appendChild(cert);
        }
        cert.setAttribute("certificateKeystoreFile", ks);
        cert.setAttribute("certificateKeystorePassword", keystorePass);
        cert.setAttribute("certificateKeystoreType", keystoreType);
    }

    private static void insertConnectorInService(Element service, Element connector) {
        NodeList children = service.getChildNodes();
        for (int i = 0; i < children.getLength(); i++) {
            Node child = children.item(i);
            if (child instanceof Element && "Engine".equals(((Element) child).getTagName())) {
                service.insertBefore(connector, child);
                return;
            }
        }
        service.appendChild(connector);
    }

    private static Element findFirstChildElement(Element parent, String tagName) {
        NodeList children = parent.getChildNodes();
        for (int i = 0; i < children.getLength(); i++) {
            Node child = children.item(i);
            if (child instanceof Element && tagName.equals(((Element) child).getTagName())) {
                return (Element) child;
            }
        }
        return null;
    }

    public static String buildContextXml(
            int tomcatMajor,
            String contextPath,
            String docBase,
            boolean reloadable,
            boolean allowLinking,
            boolean cachingAllowed,
            int cacheMaxSize,
            List<String> classesDirs,
            List<String> jarFiles,
            File customContextXml) throws Exception {
        DocumentBuilder builder = newSafeDocumentBuilder();
        Document doc;
        Element contextEl;

        if (customContextXml != null && customContextXml.isFile()) {
            String raw = FileUtil.readText(customContextXml);
            doc = builder.parse(new InputSource(new StringReader(stripBom(raw))));
            Element root = doc.getDocumentElement();
            if (root != null && "Context".equals(root.getTagName())) {
                contextEl = root;
            } else {
                doc = builder.newDocument();
                contextEl = doc.createElement("Context");
                doc.appendChild(contextEl);
            }
        } else {
            doc = builder.newDocument();
            contextEl = doc.createElement("Context");
            doc.appendChild(contextEl);
        }

        contextEl.setAttribute("docBase", docBase);
        contextEl.setAttribute("reloadable", String.valueOf(reloadable));
        contextEl.removeAttribute("path");

        int effectiveCacheMax = cacheMaxSize > 0 ? cacheMaxSize : 102400;

        if (tomcatMajor > 0 && tomcatMajor <= 7) {
            removeDirectChildren(contextEl, "Loader");
            removeDirectChildren(contextEl, "Resources");
            if (allowLinking) {
                contextEl.setAttribute("allowLinking", "true");
            }

            StringBuilder cp = new StringBuilder();
            for (String dir : classesDirs) {
                if (cp.length() > 0) {
                    cp.append(';');
                }
                cp.append(dir);
            }
            for (String jar : jarFiles) {
                if (cp.length() > 0) {
                    cp.append(';');
                }
                cp.append(jar);
            }
            if (cp.length() > 0) {
                Element loader = doc.createElement("Loader");
                loader.setAttribute("className", "org.apache.catalina.loader.VirtualWebappLoader");
                loader.setAttribute("virtualClasspath", cp.toString());
                contextEl.appendChild(loader);
            }
            Element resources = doc.createElement("Resources");
            resources.setAttribute("className", "org.apache.naming.resources.VirtualDirContext");
            resources.setAttribute("cachingAllowed", String.valueOf(cachingAllowed));
            resources.setAttribute("cacheMaxSize", String.valueOf(effectiveCacheMax));
            if (!classesDirs.isEmpty()) {
                StringBuilder extraPaths = new StringBuilder();
                for (String dir : classesDirs) {
                    if (extraPaths.length() > 0) {
                        extraPaths.append(',');
                    }
                    extraPaths.append("/WEB-INF/classes=").append(dir);
                }
                resources.setAttribute("extraResourcePaths", extraPaths.toString());
            }
            contextEl.appendChild(resources);
        } else {
            Element resources = findOrCreateResources(doc, contextEl);
            if (!resources.hasAttribute("className")) {
                resources.setAttribute("className", "org.apache.catalina.webresources.StandardRoot");
            }
            resources.setAttribute("cachingAllowed", String.valueOf(cachingAllowed));
            resources.setAttribute("cacheMaxSize", String.valueOf(effectiveCacheMax));
            if (allowLinking) {
                resources.setAttribute("allowLinking", "true");
            }

            for (String dir : classesDirs) {
                Element pre = doc.createElement("PreResources");
                pre.setAttribute("className", "org.apache.catalina.webresources.DirResourceSet");
                pre.setAttribute("base", dir);
                pre.setAttribute("webAppMount", "/WEB-INF/classes");
                resources.appendChild(pre);
            }
            for (String jar : jarFiles) {
                File f = new File(jar);
                Element post = doc.createElement("PostResources");
                post.setAttribute("className", "org.apache.catalina.webresources.FileResourceSet");
                post.setAttribute("base", jar);
                post.setAttribute("webAppMount", "/WEB-INF/lib/" + f.getName());
                resources.appendChild(post);
            }
        }

        return serializeDocument(doc);
    }

    public static PortsSummary readServerXmlPorts(String rawXml) {
        PortsSummary summary = new PortsSummary();
        try {
            DocumentBuilder builder = newSafeDocumentBuilder();
            Document doc = builder.parse(new InputSource(new StringReader(stripBom(rawXml))));
            Element root = doc.getDocumentElement();
            if (root != null && "Server".equals(root.getTagName())) {
                summary.shutdownPort = parsePort(root.getAttribute("port"));
            }
            NodeList connectors = doc.getElementsByTagName("Connector");
            for (int i = 0; i < connectors.getLength(); i++) {
                Node node = connectors.item(i);
                if (!(node instanceof Element)) {
                    continue;
                }
                Element conn = (Element) node;
                Integer port = parsePort(conn.getAttribute("port"));
                if (port == null) {
                    continue;
                }
                String protocol = conn.getAttribute("protocol");
                String scheme = conn.getAttribute("scheme");
                String sslAttr = conn.getAttribute("SSLEnabled");
                boolean isAjp = protocol != null && protocol.toUpperCase().contains("AJP");
                boolean isSsl = "true".equalsIgnoreCase(sslAttr) || "https".equalsIgnoreCase(scheme);
                if (isSsl && summary.httpsPort == null) {
                    summary.httpsPort = port;
                } else if (isAjp && summary.ajpPort == null) {
                    summary.ajpPort = port;
                } else if (!isSsl && !isAjp && summary.httpPort == null) {
                    summary.httpPort = port;
                }
            }
        } catch (Exception ignored) {
            // Fall back to empty ports summary on malformed server.xml.
        }
        return summary;
    }

    private static Element findOrCreateResources(Document doc, Element contextEl) {
        NodeList children = contextEl.getChildNodes();
        for (int i = 0; i < children.getLength(); i++) {
            Node child = children.item(i);
            if (child instanceof Element && "Resources".equals(((Element) child).getTagName())) {
                return (Element) child;
            }
        }
        Element resources = doc.createElement("Resources");
        contextEl.appendChild(resources);
        return resources;
    }

    private static void removeDirectChildren(Element parent, String tagName) {
        NodeList children = parent.getChildNodes();
        for (int i = children.getLength() - 1; i >= 0; i--) {
            Node child = children.item(i);
            if (child instanceof Element && tagName.equals(((Element) child).getTagName())) {
                parent.removeChild(child);
            }
        }
    }

    private static String serializeDocument(Document doc) throws Exception {
        TransformerFactory tf = TransformerFactory.newInstance();
        try {
            tf.setFeature(XMLConstants.FEATURE_SECURE_PROCESSING, true);
        } catch (Exception ignored) {
        }
        Transformer transformer = tf.newTransformer();
        transformer.setOutputProperty(OutputKeys.ENCODING, "UTF-8");
        transformer.setOutputProperty(OutputKeys.INDENT, "yes");
        transformer.setOutputProperty("{http://xml.apache.org/xslt}indent-amount", "2");
        StringWriter writer = new StringWriter();
        transformer.transform(new DOMSource(doc), new StreamResult(writer));
        return writer.toString();
    }

    private static Integer parsePort(String s) {
        if (s == null) {
            return null;
        }
        try {
            int p = Integer.parseInt(s.trim());
            return (p > 0 && p <= 65535) ? Integer.valueOf(p) : null;
        } catch (NumberFormatException ignored) {
            return null;
        }
    }

    static String stripBom(String text) {
        if (text != null && !text.isEmpty() && text.charAt(0) == '\uFEFF') {
            return text.substring(1);
        }
        return text == null ? "" : text;
    }

    public static ServerShutdownInfo readServerShutdownInfo(File serverXmlFile) {
        ServerShutdownInfo info = new ServerShutdownInfo();
        if (serverXmlFile == null || !serverXmlFile.isFile()) {
            return info;
        }
        try {
            String raw = stripBom(FileUtil.readText(serverXmlFile));
            DocumentBuilder builder = newSafeDocumentBuilder();
            Document doc = builder.parse(new InputSource(new StringReader(raw)));
            Element root = doc.getDocumentElement();
            if (root != null && "Server".equals(root.getTagName())) {
                info.port = parsePort(root.getAttribute("port"));
                String addr = root.getAttribute("address");
                if (addr != null && !addr.trim().isEmpty()) {
                    info.address = addr.trim();
                }
                String shut = root.getAttribute("shutdown");
                if (shut != null && !shut.trim().isEmpty()) {
                    info.shutdown = shut;
                }
            }
        } catch (Exception ignored) {
        }
        return info;
    }

    public static final class ServerShutdownInfo {
        public Integer port;
        public String address;
        public String shutdown;
    }

    public static final class PortsSummary {
        public Integer httpPort;
        public Integer httpsPort;
        public Integer ajpPort;
        public Integer shutdownPort;
    }
}
