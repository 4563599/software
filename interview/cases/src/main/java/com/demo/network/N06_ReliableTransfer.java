package com.demo.network;

import java.util.*;

/**
 * N06 HTTP 为什么可靠
 * 场景：路不好走，三成的包会丢，还会乱序和重复，怎样保证收到的内容一个字不差。
 * 看什么：不管它，收到的句子缺字；加上“编号、确认、重发”（TCP 就是这么做的），一定完整。
 */
public class N06_ReliableTransfer {
    static final Random luck = new Random(7);
    static int sent;

    record Packet(int seq, char data) { }

    /** 一条很差的路：可能丢、可能重复、可能乱序 */
    static List<Packet> badRoad(List<Packet> packets, boolean show) {
        List<Packet> arrived = new ArrayList<>();
        for (Packet packet : packets) {
            sent++;
            int dice = luck.nextInt(10);
            if (dice < 3) { if (show) System.out.println("      第 " + packet.seq() + " 个「" + packet.data() + "」丢了"); continue; }
            arrived.add(packet);
            if (dice == 9) arrived.add(packet);             // 重复了
        }
        Collections.shuffle(arrived, luck);                 // 乱序
        return arrived;
    }

    static String unreliable(String text) {
        List<Packet> packets = new ArrayList<>();
        for (int i = 0; i < text.length(); i++) packets.add(new Packet(i, text.charAt(i)));
        StringBuilder got = new StringBuilder();
        for (Packet packet : badRoad(packets, false)) got.append(packet.data());     // 来什么就收什么
        return got.toString();
    }

    static String reliable(String text) {
        Map<Integer, Character> received = new TreeMap<>();             // 关键 1：按编号排好，重复的自动只留一个
        List<Packet> waiting = new ArrayList<>();
        for (int i = 0; i < text.length(); i++) waiting.add(new Packet(i, text.charAt(i)));
        for (int round = 1; !waiting.isEmpty(); round++) {
            System.out.println("    第 " + round + " 轮，发 " + waiting.size() + " 个");
            for (Packet packet : badRoad(waiting, true)) received.put(packet.seq(), packet.data());
            waiting.removeIf(packet -> received.containsKey(packet.seq()));     // 关键 2：对方确认收到的，不用再发
        }                                                                       // 关键 3：没收到确认的，下一轮重发
        StringBuilder got = new StringBuilder();
        received.values().forEach(got::append);
        return got.toString();
    }

    public static void main(String[] args) {
        String text = "订单一二三四已经支付成功";
        System.out.println("要发的内容：" + text);
        System.out.println("\n== 不管它，直接发（像 UDP） ==");
        System.out.println("  收到：" + unreliable(text));

        System.out.println("\n== 编号 + 确认 + 重发（像 TCP） ==");
        sent = 0;
        String got = reliable(text);
        System.out.println("  收到：" + got + "，和原来一样吗？" + got.equals(text));
        System.out.println("  代价：" + text.length() + " 个字发了 " + sent + " 次");

        System.out.println("\nHTTP 自己不管丢包，可靠是因为走在 TCP 上面。");
        System.out.println("但要注意：TCP 只保证送到。订单有没有重复提交，还得自己处理，比如带上唯一的订单号。");
    }
}
