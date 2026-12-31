package com.demo.network;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;

/**
 * N01 一次 HTTP 请求的全过程、POST 的参数放在哪
 * 场景：不用任何框架，自己用 Socket 写一个小服务器和客户端，直接看线上传的文字。
 * 看什么：HTTP 其实就是一段有格式的文字；GET 参数在地址里，POST 参数在空行后面的请求体里。
 */
public class N01_HttpByHand {
    static final StringBuilder seen = new StringBuilder();

    static void serve(ServerSocket server) {
        while (!server.isClosed()) {
            try (Socket socket = server.accept()) {
                InputStream in = socket.getInputStream();
                StringBuilder head = new StringBuilder();
                // 读到空行，头就结束了
                while (head.indexOf("\r\n\r\n") < 0) { int b = in.read(); if (b < 0) break; head.append((char) b); }
                int length = 0;
                for (String line : head.toString().split("\r\n")) if (line.toLowerCase().startsWith("content-length:")) length = Integer.parseInt(line.substring(15).trim());
                // 关键：靠 Content-Length 知道请求体有多长
                String body = new String(in.readNBytes(length), StandardCharsets.UTF_8);
                seen.setLength(0);
                seen.append(head).append(body);
                String answer = "{\"ok\":true}";
                socket.getOutputStream().write(("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: " + answer.length() + "\r\nConnection: close\r\n\r\n" + answer).getBytes());
            } catch (IOException ignored) { }
        }
    }

    static void print(String title, String text) {
        System.out.println("  --- " + title + " ---");
        int end = text.indexOf("\r\n\r\n");
        for (String line : text.substring(0, end).split("\r\n")) System.out.println("  | " + line);
        System.out.println("  | （空行：头到这里结束）");
        if (text.length() > end + 4) System.out.println("  | " + text.substring(end + 4));
    }

    static String byHand(int port, String request) throws IOException {
        long start = System.nanoTime();
        // 1. 把名字变成 IP（DNS）
        InetAddress address = InetAddress.getByName("localhost");
        long dns = System.nanoTime();
        // 2. 建立 TCP 连接（三次握手）
        try (Socket socket = new Socket(address, port)) {
            long connected = System.nanoTime();
            // 3. 发送请求
            socket.getOutputStream().write(request.getBytes(StandardCharsets.UTF_8));
            // 4. 5. 服务器处理，返回结果
            String response = new String(socket.getInputStream().readAllBytes(), StandardCharsets.UTF_8);
            System.out.printf("  域名解析 %.1f 毫秒，建立连接 %.1f 毫秒，发送并收到结果 %.1f 毫秒%n",
                    (dns - start) / 1e6, (connected - dns) / 1e6, (System.nanoTime() - connected) / 1e6);
            // 6. 关闭连接（四次挥手）
            return response;
        }
    }

    public static void main(String[] args) throws Exception {
        ServerSocket server = new ServerSocket(0, 50, InetAddress.getByName("localhost"));
        Thread thread = new Thread(() -> serve(server));
        thread.setDaemon(true);
        thread.start();
        int port = server.getLocalPort();

        System.out.println("== 自己拼一段文字发出去 ==");
        // ① 自己拼一段文字发出去，这就是一次 GET 请求
        String response = byHand(port, "GET /chargers?city=shenzhen HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        print("服务器收到的请求（GET，参数在第一行的地址里）", seen.toString());
        print("浏览器收到的响应", response);

        System.out.println("\n== 用系统自带的 HttpURLConnection 发 POST ==");
        HttpURLConnection connection = (HttpURLConnection) new URL("http://localhost:" + port + "/login").openConnection();
        // ② 换成现成的工具发 POST，参数写进请求体
        connection.setRequestMethod("POST");
        connection.setDoOutput(true);
        connection.setRequestProperty("Content-Type", "application/x-www-form-urlencoded");
        connection.getOutputStream().write("name=xiaoming&password=123".getBytes());
        System.out.println("  返回码 " + connection.getResponseCode());
        print("服务器收到的请求（POST，参数在空行后面）", seen.toString());

        System.out.println("\n  看，密码是明文的！POST 只是不显示在地址栏里，并不安全，要用 HTTPS（案例 N04）。");
        server.close();
    }
}
