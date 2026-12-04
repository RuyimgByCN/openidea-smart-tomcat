# SmartTomcat for OpenIDEA

IntelliJ IDEA-aligned **SmartTomcat** plugin for OpenIDEA:

- **Zero-WAR Virtual Classpath & Resources Mounting**: Mounts compiled classes, Maven/Gradle dependencies, and webapp resources directly into an isolated `CATALINA_BASE` (Tomcat 7–11 & TomEE).
- **Native Run/Debug Configurations**: Full `Run | Edit Configurations… → Servers → SmartTomcat` integration, custom JDK & isolated-env JDWP debugging (`javaDebug`), live HotSwap, and `Run Anything` (`tomcat ...`).
- **IDE SDK & Artifact Discovery**: Uses OpenIDEA's installed JDKs (`build.sdks`), Project Structure artifacts (`build.artifacts`), and IntelliJ `.idea` SmartTomcat configuration import.
- **Services & Console Integration**: Services tool window tree & detail tabs, Run/Debug console toolbar actions, and live-tailed Catalina/Localhost/Access log tabs.
