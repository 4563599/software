package com.demo.network;

import java.io.*;
import java.net.*;
import java.util.concurrent.TimeUnit;

/**
 * N03 三次握手、四次挥手
 * 场景：真的建立一个连接，再一步步关掉，每一步都问系统“这个连接现在是什么状态”。
 * 看什么：LISTENING → ESTABLISHED → CLOSE_WAIT / FIN_WAIT_2 → TIME_WAIT，和书上画的一样。
 */
public class N03_Handshake {
    static int port;

    /** 用系统的 netstat 命令查真实状态 */
    static void show(String when) throws Exception {
        System.out.println("  " + when);
        Process process = new ProcessBuilder("netstat", "-an", "-p", "TCP").redirectErrorStream(true).start();
        int found = 0;
        try (BufferedReader reader = new BufferedReader(new InputStreamReader(process.getInputStream()))) {
            for (String line; (line = reader.readLine()) != null; ) {
                String[] part = line.trim().split("\\s+");
                if (part.length < 4 || !(part[1].endsWith(":" + port) || part[2].endsWith(":" + port))) continue;
                found++;
                String who = part[3].startsWith("LISTEN") ? "服务器（等人来）" : part[1].endsWith(":" + port) ? "服务器这一端  " : "手机这一端    ";
                System.out.printf("      %s  %s%n", who, part[3]);
            }
        }
        process.waitFor(5, TimeUnit.SECONDS);
        if (found == 0) System.out.println("      （没有连接）");
    }

    public static void main(String[] args) throws Exception {
        ServerSocket server = new ServerSocket(0, 50, InetAddress.getLoopbackAddress());
        port = server.getLocalPort();
        System.out.println("== 建立连接 ==");
        show("服务器打开端口");

        Socket phone = new Socket(server.getInetAddress(), port);           // 关键：这一行返回时，三次握手已经完成
        Socket desk = server.accept();
        System.out.println("  手机 → 服务器：SYN      我想连你");
        System.out.println("  服务器 → 手机：SYN+ACK  收到，我也想连你");
        System.out.println("  手机 → 服务器：ACK      收到，开始吧");
        show("握手之后");

        System.out.println("\n== 断开连接 ==");
        phone.getOutputStream().write("最后一句".getBytes("UTF-8"));
        phone.shutdownOutput();                                             // 关键：只关“我要说的”，还能继续听
        System.out.println("  手机 → 服务器：FIN      我说完了");
        System.out.println("  服务器 → 手机：ACK      知道了，但我还没说完");
        System.out.println("  服务器读到：" + new String(desk.getInputStream().readAllBytes(), "UTF-8") + "，然后读到结尾");
        show("前两次挥手之后，一边关了，另一边还开着");

        desk.getOutputStream().write("我还有话说".getBytes("UTF-8"));         // 所以挥手要四次：中间可能还有话没说完
        desk.close();
        System.out.println("  手机还能收到：" + new String(phone.getInputStream().readAllBytes(), "UTF-8"));
        System.out.println("  服务器 → 手机：FIN      我也说完了");
        System.out.println("  手机 → 服务器：ACK      知道了，再见");
        phone.close();
        show("四次挥手之后");
        System.out.println("  TIME_WAIT：先关的一方再等一会儿，万一最后那句“再见”丢了，还能补发");
        server.close();
    }
}
