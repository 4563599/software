package com.demo.network;

import java.io.*;
import java.net.*;
import java.nio.file.*;
import java.security.KeyStore;
import javax.net.ssl.*;

/**
 * N04 HTTP 与 HTTPS
 * 场景：在咖啡店连公共 Wi-Fi 登录，旁边有人在偷看网络数据。
 * 看什么：同样发一个密码，偷看的人在 HTTP 里能直接看到，在 HTTPS 里只看到乱码；证书不对时连不上。
 */
public class N04_HttpVsHttps {
    static final InetAddress HOME = InetAddress.getLoopbackAddress();
    // 临时证书用的，运行完就删掉
    static final char[] STORE = "only-for-this-case".toCharArray();

    /** 咖啡店里的路由器：把数据原样转给服务器，顺便偷看手机发出去的内容 */
    static class Wifi implements Closeable {
        final ServerSocket door = new ServerSocket(0, 50, HOME);
        final ByteArrayOutputStream stolen = new ByteArrayOutputStream();

        Wifi(int target) throws IOException {
            run(() -> {
                Socket phone = door.accept(), server = new Socket(HOME, target);
                run(() -> { copy(server.getInputStream(), phone.getOutputStream(), null); phone.close(); });
                copy(phone.getInputStream(), server.getOutputStream(), stolen);
            });
        }

        void copy(InputStream in, OutputStream out, OutputStream peek) throws IOException {
            byte[] data = new byte[4096];
            for (int n; (n = in.read(data)) > 0; ) { if (peek != null) peek.write(data, 0, n); out.write(data, 0, n); out.flush(); }
        }

        @Override public void close() throws IOException { door.close(); }
    }

    interface Work { void run() throws Exception; }
    static void run(Work work) { Thread thread = new Thread(() -> { try { work.run(); } catch (Exception ignored) { } }); thread.setDaemon(true); thread.start(); }

    static void serve(ServerSocket server) {
        run(() -> {
            while (true) {
                try (Socket socket = server.accept()) {
                    BufferedReader in = new BufferedReader(new InputStreamReader(socket.getInputStream()));
                    for (String line; (line = in.readLine()) != null && !line.isEmpty(); ) { }
                    socket.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".getBytes());
                    socket.getOutputStream().flush();
                } catch (SSLException ignored) { }
            }
        });
    }

    static String look(byte[] data) {
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < data.length && out.length() < 150; i++) { char c = (char) (data[i] & 0xff); out.append(c >= 32 && c < 127 ? c : '.'); }
        return out.toString();
    }

    static void send(Socket socket) throws IOException {
        socket.getOutputStream().write("GET /login HTTP/1.1\r\npassword: 123456\r\n\r\n".getBytes());
        socket.getOutputStream().flush();
        socket.getInputStream().read(new byte[100]);
    }

    static void report(String name, byte[] stolen) {
        System.out.println("  偷看到 " + stolen.length + " 个字节：" + look(stolen));
        System.out.println("  里面有密码 123456 吗？" + new String(stolen, java.nio.charset.StandardCharsets.ISO_8859_1).contains("123456"));
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== HTTP ==");
        ServerSocket plain = new ServerSocket(0, 50, HOME);
        serve(plain);
        try (Wifi wifi = new Wifi(plain.getLocalPort()); Socket phone = new Socket(HOME, wifi.door.getLocalPort())) {
            // ① 手机发密码，中间的路由器在偷看
            send(phone);
            report("HTTP", wifi.stolen.toByteArray());
        }

        Path file = Files.createTempDirectory("https-case").resolve("cert.p12");
        try {
            // 用 JDK 自带的 keytool 造一张自己签的证书
            new ProcessBuilder(Path.of(System.getProperty("java.home"), "bin", "keytool").toString(), "-genkeypair", "-alias", "a", "-keyalg", "RSA", "-dname", "CN=localhost",
                    "-ext", "SAN=dns:localhost", "-storetype", "PKCS12", "-keystore", file.toString(), "-storepass", new String(STORE)).redirectErrorStream(true).start().waitFor();
            KeyStore keys = KeyStore.getInstance("PKCS12");
            try (InputStream in = Files.newInputStream(file)) { keys.load(in, STORE); }
            KeyManagerFactory own = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm());
            own.init(keys, STORE);
            TrustManagerFactory trust = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
            // 手机信任这张证书
            trust.init(keys);
            SSLContext context = SSLContext.getInstance("TLS");
            context.init(own.getKeyManagers(), trust.getTrustManagers(), null);
            ServerSocket secure = context.getServerSocketFactory().createServerSocket(0, 50, HOME);
            serve(secure);

            System.out.println("\n== HTTPS：同样的内容，外面套一层加密 ==");
            try (Wifi wifi = new Wifi(secure.getLocalPort());
                 SSLSocket phone = (SSLSocket) context.getSocketFactory().createSocket(HOME, wifi.door.getLocalPort())) {
                long start = System.nanoTime();
                // 关键：先核对证书，再商量出一把只有两个人知道的钥匙
                phone.startHandshake();
                System.out.printf("  握手 %.0f 毫秒，用的是 %s，加密方法 %s%n", (System.nanoTime() - start) / 1e6, phone.getSession().getProtocol(), phone.getSession().getCipherSuite());
                // ② 同样的内容再发一次，这次外面套了一层加密
                send(phone);
                report("HTTPS", wifi.stolen.toByteArray());
            }

            System.out.println("\n== 证书不被信任（比如有人冒充服务器） ==");
            try (SSLSocket phone = (SSLSocket) SSLSocketFactory.getDefault().createSocket(HOME, secure.getLocalPort())) {
                // ③ 换一个不信任这张证书的手机去连
                phone.startHandshake();
                System.out.println("  连上了");
            } catch (SSLException e) { System.out.println("  拒绝连接：证书不是可信的机构发的（" + e.getClass().getSimpleName() + "）"); }
        } finally {
            Files.deleteIfExists(file);
            Files.deleteIfExists(file.getParent());
        }
        System.out.println("\n结论：HTTPS = HTTP + 加密 + 核对身份。端口 443，HTTP 是 80。");
    }
}
