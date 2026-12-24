package com.demo.network;

import com.sun.net.httpserver.HttpServer;
import java.io.*;
import java.net.*;
import java.security.MessageDigest;
import java.util.*;

/**
 * N07 断点上传
 * 场景：上传 10MB 的日志文件，传到一半断网两次。
 * 看什么：一次性上传每次都从头来；切成小块上传，断了只补没传的；最后核对内容一个字节不差。
 */
public class N07_ResumeUpload {
    static final int PART = 1024 * 1024, PARTS = 10;
    static final byte[] file = new byte[PART * PARTS];
    static final TreeMap<Integer, byte[]> saved = new TreeMap<>();      // 服务器上已经收到的块
    static int traffic;                                                 // 一共上传了多少 MB

    static HttpServer server() throws IOException {
        HttpServer server = HttpServer.create(new InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0);
        server.createContext("/parts", exchange -> {                    // 问：你收到哪些块了
            byte[] body = saved.keySet().toString().getBytes();
            exchange.sendResponseHeaders(200, body.length);
            exchange.getResponseBody().write(body);
            exchange.close();
        });
        server.createContext("/upload", exchange -> {                   // 传一块
            int index = Integer.parseInt(exchange.getRequestURI().getQuery().substring("part=".length()));
            saved.put(index, exchange.getRequestBody().readAllBytes());
            exchange.sendResponseHeaders(204, -1);
            exchange.close();
        });
        server.start();
        return server;
    }

    static int call(String url, byte[] body) throws IOException {
        HttpURLConnection connection = (HttpURLConnection) new URL(url).openConnection();
        connection.setRequestMethod("PUT");
        connection.setDoOutput(true);
        connection.setFixedLengthStreamingMode(body.length);
        connection.getOutputStream().write(body);
        return connection.getResponseCode();
    }

    static Set<Integer> uploaded(String host) throws IOException {
        String text = new String(new URL(host + "/parts").openStream().readAllBytes()).replaceAll("[\\[\\] ]", "");
        Set<Integer> done = new TreeSet<>();
        if (!text.isEmpty()) for (String part : text.split(",")) done.add(Integer.parseInt(part));
        return done;
    }

    static void bar(String text) {
        StringBuilder line = new StringBuilder();
        for (int i = 0; i < PARTS; i++) line.append(saved.containsKey(i) ? "█" : "·");
        System.out.println("    [" + line + "] " + text);
    }

    static String md5(byte[] data) throws Exception { return HexFormat.of().formatHex(MessageDigest.getInstance("MD5").digest(data)); }

    public static void main(String[] args) throws Exception {
        new Random(1).nextBytes(file);
        HttpServer server = server();
        String host = "http://localhost:" + server.getAddress().getPort();
        int[] broken = {4, 7};                                          // 传完第 4 块、第 7 块之后断网

        System.out.println("== 一次性上传：断了就从头来 ==");
        for (int cut : new int[]{4, 7, 10}) { traffic += cut; System.out.println("    传了 " + cut + " MB" + (cut < 10 ? "，断网，前面的都白传了" : "，成功")); }
        System.out.println("  一共用了 " + traffic + " MB 流量\n");

        System.out.println("== 切成 10 块，每块 1MB ==");
        traffic = 0;
        for (int round = 0; saved.size() < PARTS; round++) {
            Set<Integer> done = uploaded(host);                         // 关键：先问服务器，哪些已经有了
            System.out.println("  第 " + (round + 1) + " 次：服务器已经有 " + done.size() + " 块");
            for (int i = 0; i < PARTS; i++) {
                if (done.contains(i)) continue;                         // 关键：有的就跳过
                call(host + "/upload?part=" + i, Arrays.copyOfRange(file, i * PART, (i + 1) * PART));
                traffic++;
                if (round < broken.length && i + 1 == broken[round]) { bar("断网！"); break; }
            }
        }
        bar("传完了");
        System.out.println("  一共用了 " + traffic + " MB 流量");

        ByteArrayOutputStream whole = new ByteArrayOutputStream();
        for (byte[] part : saved.values()) whole.write(part);           // 按编号拼起来
        System.out.println("  核对 MD5：" + (md5(file).equals(md5(whole.toByteArray())) ? "一样，文件没坏" : "不一样"));
        server.stop(0);
        System.out.println("\n实际项目还要：记住传到哪了（数据库）、几块同时传、失败自动重试、传之前先问服务器有没有整个文件（秒传）。");
    }
}
