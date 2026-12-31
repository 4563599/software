package com.demo.basics;

import java.util.*;

/**
 * J04 ==、equals、hashCode
 * 场景：扫码添加充电桩，同一个桩扫了两次，列表里应该只有一条。
 * 看什么：三种写法放进 HashSet 的结果不同；对象放进去之后再改字段，就找不到了。
 */
public class J04_EqualsHashCode {

    static class NoEquals {
        final String sn;
        NoEquals(String sn) { this.sn = sn; }
    }

    static class OnlyEquals {
        final String sn;
        OnlyEquals(String sn) { this.sn = sn; }
        @Override public boolean equals(Object other) { return other instanceof OnlyEquals && ((OnlyEquals) other).sn.equals(sn); }
        // 忘了写 hashCode：内容一样，却被放进不同的格子，HashSet 根本不会拿它们来比
    }

    static class Device {
        String sn;
        Device(String sn) { this.sn = sn; }

        @Override public boolean equals(Object other) {
            // 同一个对象，不用比了
            if (this == other) return true;
            if (other == null || getClass() != other.getClass()) return false;
            // 比关键字段
            return sn.equals(((Device) other).sn);
        }

        // 关键：用同样的字段算
        @Override public int hashCode() { return Objects.hash(sn); }
    }

    public static void main(String[] args) {
        System.out.println("== 比字符串 ==");
        // ① 两个直接写的字符串，一个 new 出来的
        String a = "SN001", b = "SN001", c = new String("SN001");
        System.out.println("  a == b      " + (a == b) + "   两个都指向常量池里同一个");
        System.out.println("  a == c      " + (a == c) + "  new 出来的是另一个对象");
        System.out.println("  a.equals(c) " + a.equals(c) + "   内容一样");

        System.out.println("\n== 同一个桩扫两次，HashSet 里有几个 ==");
        // ② 没写 equals、hashCode 的类，放两个一样的
        System.out.println("  什么都没写            " + new HashSet<>(List.of(new NoEquals("SN001"), new NoEquals("SN001"))).size() + " 个");
        Set<OnlyEquals> half = new HashSet<>();
        // ③ 只写了 equals 的类，放两个一样的
        half.add(new OnlyEquals("SN001"));
        half.add(new OnlyEquals("SN001"));
        System.out.println("  只写 equals           " + half.size() + " 个  ← 最容易犯的错");
        Set<Device> right = new HashSet<>();
        // ④ 两个都写了的类，放两个一样的
        right.add(new Device("SN001"));
        right.add(new Device("SN001"));
        System.out.println("  equals 和 hashCode 都写 " + right.size() + " 个");

        System.out.println("\n== 放进去之后再改字段 ==");
        Device device = right.iterator().next();
        // ⑤ 先找一次，改掉字段，再找一次
        System.out.println("  改之前找得到吗？" + right.contains(device));
        // 哈希值变了，但它还待在旧格子里
        device.sn = "SN999";
        System.out.println("  改之后找得到吗？" + right.contains(device) + "，可是集合里还有 " + right.size() + " 个");
        System.out.println("  所以做 key 的字段最好是 final 的。");

        System.out.println("\n== 哈希值一样，不代表相等 ==");
        System.out.println("  \"Aa\".hashCode()=" + "Aa".hashCode() + "，\"BB\".hashCode()=" + "BB".hashCode() + "，equals=" + "Aa".equals("BB"));
    }
}
