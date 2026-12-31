package com.demo.network;

import java.io.*;
import java.net.*;
import java.util.*;

/**
 * N02 TCP、UDP、Socket
 * 场景：连续发 3000 条消息。
 * 看什么：TCP 一条不少、顺序不乱，但会“粘”在一起；UDP 一条是一条，对方来不及收就丢了。
 */
public class N02_TcpVsUdp {
    static final int COUNT = 3000;
    static final InetAddress HOME = InetAddress.getLoopbackAddress();

    static void tcp() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 50, HOME)) {
            Thread sender = new Thread(() -> {
                try (Socket socket = new Socket(HOME, server.getLocalPort()); DataOutputStream out = new DataOutputStream(socket.getOutputStream())) {
                    for (int i = 0; i < COUNT; i++) { out.writeInt(i); out.write(new byte[996]); }
                } catch (IOException e) { System.out.println(e); }
            });
            sender.start();
            int got = 0; boolean ordered = true;
            try (Socket socket = server.accept(); DataInputStream in = new DataInputStream(socket.getInputStream())) {
                // 对方先忙别的，没有马上收
                Thread.sleep(300);
                while (true) { int n = in.readInt(); in.readFully(new byte[996]); if (n != got) ordered = false; got++; }
            } catch (EOFException end) { /* 对方发完了 */ }
            System.out.printf("  TCP：发 %d 条，收到 %d 条，顺序对吗？%s%n", COUNT, got, ordered);
        }
    }

    static void udp() throws Exception {
        try (DatagramSocket receiver = new DatagramSocket(0, HOME); DatagramSocket sender = new DatagramSocket()) {
            // 接收的缓冲区只有 64KB
            receiver.setReceiveBufferSize(64 * 1024);
            byte[] data = new byte[1000];
            // 关键：不用先连接，直接发
            for (int i = 0; i < COUNT; i++) sender.send(new DatagramPacket(data, data.length, HOME, receiver.getLocalPort()));
            // 对方先忙别的，没有马上收
            Thread.sleep(300);
            receiver.setSoTimeout(300);
            int got = 0;
            try { while (true) { receiver.receive(new DatagramPacket(new byte[1000], 1000)); got++; } } catch (SocketTimeoutException end) { /* 没有了 */ }
            System.out.printf("  UDP：发 %d 条，收到 %d 条，丢了 %d 条，发送的人完全不知道%n", COUNT, got, COUNT - got);
        }
    }

    static void sticky() throws Exception {
        try (ServerSocket server = new ServerSocket(0, 50, HOME); Socket client = new Socket(HOME, server.getLocalPort()); Socket socket = server.accept()) {
            for (String text : new String[]{"开始", "充电", "停止"}) client.getOutputStream().write(text.getBytes("UTF-8"));
            Thread.sleep(100);
            byte[] data = new byte[100];
            int n = socket.getInputStream().read(data);
            System.out.println("  TCP 分 3 次发“开始”“充电”“停止”，对方一次就读到：「" + new String(data, 0, n, "UTF-8") + "」");
        }
        try (DatagramSocket receiver = new DatagramSocket(0, HOME); DatagramSocket sender = new DatagramSocket()) {
            for (String text : new String[]{"开始", "充电", "停止"}) { byte[] data = text.getBytes("UTF-8"); sender.send(new DatagramPacket(data, data.length, HOME, receiver.getLocalPort())); }
            List<String> got = new ArrayList<>();
            for (int i = 0; i < 3; i++) { DatagramPacket packet = new DatagramPacket(new byte[100], 100); receiver.receive(packet); got.add(new String(packet.getData(), 0, packet.getLength(), "UTF-8")); }
            System.out.println("  UDP 分 3 次发，对方收到 3 条：" + got);
        }
        System.out.println("  所以 TCP 上要自己规定“一条有多长”，HTTP 用的是 Content-Length");
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== 每条 1000 字节，发 " + COUNT + " 条，对方 0.3 秒后才开始收 ==");
        // ① 同样发 3000 条，走 TCP
        tcp();
        // ② 同样发 3000 条，走 UDP
        udp();
        System.out.println("\n== 消息之间有没有界限 ==");
        // ③ 分三次发，看对方收到几条
        sticky();
        System.out.println("\n== 没人在听的时候 ==");
        int nobody; try (ServerSocket temp = new ServerSocket(0)) { nobody = temp.getLocalPort(); }
        // ④ 没人在听，TCP 马上知道
        try (Socket socket = new Socket(HOME, nobody)) { System.out.println(socket); } catch (ConnectException e) { System.out.println("  TCP：马上报错，连不上"); }
        // ⑤ 没人在听，UDP 不知道
        try (DatagramSocket sender = new DatagramSocket()) { sender.send(new DatagramPacket(new byte[1], 1, HOME, nobody)); System.out.println("  UDP：照样“发送成功”，其实没人收到"); }
        System.out.println("\nSocket 不是协议，是系统给的一组方法，用它可以走 TCP，也可以走 UDP。HTTPS 走在 TCP 上面。");
    }
}
