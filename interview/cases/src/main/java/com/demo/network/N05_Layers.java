package com.demo.network;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;

/**
 * N05 TCP/IP 分层
 * 场景：寄快递。信（HTTP）装进信封（TCP），再装进箱子（IP），再贴上车牌（以太网）。
 * 看什么：同一段 HTTP 文字，每往下一层就多一个头；收到的人反过来一层层拆开。
 */
public class N05_Layers {
    static void show(String layer, byte[] data, int head, String meaning) {
        StringBuilder hex = new StringBuilder();
        for (int i = 0; i < Math.min(head, 20); i++) hex.append(String.format("%02X ", data[i]));
        System.out.printf("  %s%n      一共 %d 字节，加的头 %d 字节：%s%n      %s%n", layer, data.length, head, hex, meaning);
    }

    static byte[] join(byte[] a, byte[] b) { return ByteBuffer.allocate(a.length + b.length).put(a).put(b).array(); }

    static byte[] tcp(byte[] body, int from, int to, int seq) {
        return join(ByteBuffer.allocate(20).putShort((short) from).putShort((short) to).putInt(seq).putInt(1).put((byte) 0x50).put((byte) 0x18).putShort((short) 8192).array(), body);
    }

    static byte[] ip(byte[] body, String from, String to) {
        ByteBuffer head = ByteBuffer.allocate(20).put((byte) 0x45).put((byte) 0).putShort((short) (20 + body.length)).putInt(0).put((byte) 64).put((byte) 6).putShort((short) 0);
        for (String address : new String[]{from, to}) for (String part : address.split("\\.")) head.put((byte) Integer.parseInt(part));
        return join(head.array(), body);
    }

    static byte[] ethernet(byte[] body) {
        return join(ByteBuffer.allocate(14).put(new byte[]{0x11, 0x22, 0x33, 0x44, 0x55, 0x66}).put(new byte[]{0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F}).putShort((short) 0x0800).array(), body);
    }

    public static void main(String[] args) {
        String text = "GET / HTTP/1.1\r\nHost: a.com\r\n\r\n";
        System.out.println("== 发送：从上往下，一层层包起来 ==");
        byte[] http = text.getBytes(StandardCharsets.UTF_8);
        System.out.println("  应用层 HTTP：要说什么\n      " + http.length + " 字节：" + text.replace("\r\n", "\\r\\n"));
        // ① 传输层：加上端口和序号
        byte[] tcp = tcp(http, 50000, 80, 1001);
        show("传输层 TCP：交给哪个程序，第几段", tcp, 20, "C3 50 = 端口 50000，00 50 = 端口 80，00 00 03 E9 = 序号 1001");
        // ② 网络层：加上两边的 IP
        byte[] ip = ip(tcp, "192.168.1.5", "93.184.216.34");
        show("网络层 IP：送到哪台电脑", ip, 20, "C0 A8 01 05 = 192.168.1.5，5D B8 D8 22 = 93.184.216.34，06 = 里面是 TCP");
        // ③ 网络接口层：加上网卡地址
        byte[] frame = ethernet(ip);
        show("网络接口层：下一站交给谁", frame, 14, "前 12 个字节是两块网卡的地址，08 00 = 里面是 IP");

        System.out.println("\n== 收到：从下往上，一层层拆开 ==");
        ByteBuffer in = ByteBuffer.wrap(frame);
        // ④ 收到以后反过来，一层一层拆开
        in.position(12);
        System.out.println("  网卡：类型 " + String.format("%04X", in.getShort()) + "，是 IP，去掉 14 字节往上交");
        in.position(14 + 9);
        System.out.println("  IP ：协议号 " + in.get() + "，是 TCP，去掉 20 字节往上交");
        in.position(14 + 20 + 2);
        System.out.println("  TCP：端口 " + in.getShort() + "，交给网页服务器，去掉 20 字节往上交");
        System.out.println("  HTTP：「" + new String(frame, 54, frame.length - 54, StandardCharsets.UTF_8).split("\r\n")[0] + "」和发出来的一样");

        System.out.println("\n  为了送 " + http.length + " 字节的内容，实际要传 " + frame.length + " 字节。");
        System.out.println("  所以小请求合并起来发更划算。");
    }
}
