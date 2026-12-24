import java.io.File;
import java.io.IOException;
import java.nio.file.*;
import java.util.*;
import java.util.stream.*;

/**
 * run.bat 的内容：按编号找到案例并运行。
 * J T V S D N K U 开头的在电脑上跑，A 开头的在手机上打开。
 */
public class Run {
    static Path home;
    static final String JAVA = Path.of(System.getProperty("java.home"), "bin", "java.exe").toString();

    record Case(String id, String group, String file, String title, String see, String questions) { }

    public static void main(String[] args) throws Exception {
        home = Path.of(args[0]).toRealPath();
        List<Case> cases = load();
        if (args.length > 1) System.exit(start(cases, String.join(" ", Arrays.copyOfRange(args, 1, args.length))));

        list(cases);
        Scanner in = new Scanner(System.in, System.getProperty("sun.stdin.encoding", System.getProperty("stdin.encoding", "UTF-8")));
        while (true) {
            System.out.print("\n输入编号（例如 J16）或者关键字（例如 Handler），直接回车退出：");
            if (!in.hasNextLine()) return;
            String wanted = in.nextLine().trim();
            if (wanted.isEmpty()) return;
            start(cases, wanted);
        }
    }

    static void list(List<Case> cases) {
        String group = "";
        for (Case item : cases) {
            if (!item.group.equals(group)) System.out.println("\n【" + (group = item.group) + "】");
            System.out.println("  " + item.id + "  " + item.title);
        }
    }

    static List<Case> load() throws IOException {
        // 题目单独放一个文件，不打进手机 App
        Map<String, String> questions = Files.readAllLines(home.resolve("tools/questions.txt")).stream().map(line -> line.split("\t"))
                .collect(Collectors.toMap(part -> part[0], part -> part[1]));
        try (Stream<String> lines = Files.lines(home.resolve("tools/cases.txt"))) {
            return lines.map(line -> line.split("\t")).filter(part -> part.length == 5)
                    .map(part -> new Case(part[0], part[1], part[2], part[3], part[4], questions.getOrDefault(part[0], ""))).collect(Collectors.toList());
        }
    }

    static int start(List<Case> cases, String wanted) throws Exception {
        String word = wanted.trim().toUpperCase(Locale.ROOT);
        if (word.equals("INSTALL")) return install(phone());
        Optional<Case> found = cases.stream().filter(item -> item.id.equals(word)).findFirst();
        if (found.isEmpty()) {
            List<Case> like = cases.stream().filter(item -> (item.title + item.see + item.questions).toUpperCase(Locale.ROOT).contains(word)).collect(Collectors.toList());
            if (like.isEmpty()) System.out.println("没有找到 " + wanted + "。直接运行 run.bat 可以看到全部编号。"); else list(like);
            return like.isEmpty() ? 1 : 0;
        }
        Case item = found.get();
        System.out.println("\n案例 " + item.id + "：" + item.title + "\n题目：" + item.questions + "\n看什么：" + item.see);
        return switch (item.id.charAt(0)) {
            case 'A' -> open(item);
            case 'U' -> gradle(":cases:test", "--rerun");
            default -> computer(item);
        };
    }

    /** Java 文件不用先编译，直接运行；Kotlin 文件编译一次后留着，改了代码才重新编译。 */
    static int computer(Case item) throws Exception {
        Path file = home.resolve("cases/src/main").resolve(item.file);
        System.out.println("代码：" + home.relativize(file) + "\n");
        List<String> command = new ArrayList<>(List.of(JAVA, "-Xmx256m", "-Dfile.encoding=UTF-8",
                "--add-opens=java.base/java.util=ALL-UNNAMED", "--add-opens=java.base/java.lang=ALL-UNNAMED"));
        String name = file.getFileName().toString();
        if (name.endsWith(".java")) {
            command.add(file.toString());
        } else {
            Path studio = studio(), jar = home.resolve("build/kotlin/" + name.replace(".kt", ".jar"));
            String libs = studio + "/plugins/Kotlin/kotlinc/lib/";
            String use = libs + "kotlin-stdlib.jar" + File.pathSeparator + libs + "kotlinx-coroutines-core-jvm.jar";
            if (!Files.exists(jar) || Files.getLastModifiedTime(jar).compareTo(Files.getLastModifiedTime(file)) < 0) {
                System.out.println("第一次运行要先编译，大约 10 秒…\n");
                Files.createDirectories(jar.getParent());
                int code = run(List.of(studio + "/jbr/bin/java.exe", "-Xmx1g", "--sun-misc-unsafe-memory-access=allow", "-Dfile.encoding=UTF-8", "-cp", libs + "*",
                        "org.jetbrains.kotlin.cli.jvm.K2JVMCompiler", "-nowarn", "-no-stdlib", "-no-reflect", "-jvm-target", "17", "-cp", use,
                        "-kotlin-home", studio + "/plugins/Kotlin/kotlinc", "-d", jar.toString(), file.toString()));
                if (code != 0) return code;
            }
            command.addAll(List.of("-cp", jar + File.pathSeparator + use, "com.demo." + item.id.toLowerCase(Locale.ROOT) + "." + name.replace(".kt", "Kt")));
        }
        return run(command);
    }

    static Path studio() {
        for (String path : new String[]{System.getenv("ANDROID_STUDIO"), "D:/tools/android/Android Studio", "C:/Program Files/Android/Android Studio"})
            if (path != null && Files.isDirectory(Path.of(path, "plugins/Kotlin/kotlinc"))) return Path.of(path);
        throw new IllegalStateException("没有找到 Android Studio，请把环境变量 ANDROID_STUDIO 设成它的安装目录。");
    }

    static final String APP = "com.demo.cases";

    /** 有好几台时优先用真的手机；想指定一台，先 set ANDROID_SERIAL=编号 */
    static String phone() throws Exception {
        String wanted = System.getenv("ANDROID_SERIAL");
        if (wanted != null && !wanted.isBlank()) return wanted;
        List<String> all = output(adb(), "devices").lines().filter(line -> line.endsWith("\tdevice")).map(line -> line.split("\t")[0])
                .sorted(Comparator.comparing((String name) -> name.startsWith("emulator-"))).collect(Collectors.toList());
        if (all.isEmpty()) { System.out.println("\n没有连接手机。请插上手机并打开 USB 调试，或者先启动模拟器。"); return null; }
        if (all.size() > 1) System.out.println("\n连着 " + all.size() + " 台 " + all + "，这次用 " + all.get(0));
        return all.get(0);
    }

    static int open(Case item) throws Exception {
        System.out.println("代码：app\\src\\main\\java\\com\\demo\\cases\\" + item.file + ".kt（App 里点右上角“看代码”也能看）");
        String device = phone();
        if (device == null) return 1;
        if (!output(adb(), "-s", device, "shell", "pm", "path", APP).contains("package:")) {
            System.out.println("\n手机上还没有案例 App，先编译并安装，第一次要几分钟…");
            int code = install(device);
            if (code != 0) return code;
        }
        output(adb(), "-s", device, "shell", "am", "start", "-n", APP + "/com.demo.MainActivity", "--activity-clear-top", "-e", "id", item.id);
        System.out.println("\n已在手机上打开，请看手机。改了代码后，先运行 run.bat install 重新安装。");
        return 0;
    }

    static int install(String device) throws Exception {
        if (device == null) return 1;
        int code = gradle("-q", ":app:assembleDebug");
        return code != 0 ? code : run(List.of(adb(), "-s", device, "install", "-r", home.resolve("app/build/outputs/apk/debug/app-debug.apk").toString()));
    }

    static int gradle(String... tasks) throws Exception {
        List<String> command = new ArrayList<>(List.of(home.resolve("gradlew.bat").toString()));
        command.addAll(List.of(tasks));
        return run(command);
    }

    static String adb() {
        String sdk = System.getenv("ANDROID_HOME");
        for (String path : new String[]{sdk, "D:/tools/android/sdk"})
            if (path != null && Files.exists(Path.of(path, "platform-tools", "adb.exe"))) return Path.of(path, "platform-tools", "adb.exe").toString();
        return "adb";
    }

    static int run(List<String> command) throws Exception {
        ProcessBuilder builder = new ProcessBuilder(command).directory(home.toFile()).inheritIO();
        builder.environment().put("JAVA_HOME", System.getProperty("java.home"));
        return builder.start().waitFor();
    }

    static String output(String... command) throws Exception {
        Process process = new ProcessBuilder(command).redirectErrorStream(true).start();
        String text = new String(process.getInputStream().readAllBytes());
        process.waitFor();
        return text;
    }
}
