package com.demo.jvm;

import java.lang.management.*;
import java.lang.ref.WeakReference;
import java.util.*;

/**
 * V01 垃圾回收
 * 场景：App 不停地加载图片，内存会涨，又会自己降下来。
 * 看什么：内存先涨后降；互相引用的两个对象照样能回收；被列表拿着的，怎么回收都降不下来。
 */
public class V01_GarbageCollection {
    static class Node { Node friend; final byte[] data = new byte[1024 * 1024]; }

    static void bar(String when) {
        long used = (Runtime.getRuntime().totalMemory() - Runtime.getRuntime().freeMemory()) / 1024 / 1024;
        System.out.printf("  %3d MB %s %s%n", used, "█".repeat((int) (used / 4)), when);
    }

    static long times() { long n = 0; for (GarbageCollectorMXBean gc : ManagementFactory.getGarbageCollectorMXBeans()) n += gc.getCollectionCount(); return n; }

    static boolean gone(WeakReference<?> reference) throws InterruptedException {
        for (int i = 0; i < 20 && reference.get() != null; i++) { System.gc(); Thread.sleep(20); }
        return reference.get() == null;
    }

    public static void main(String[] args) throws Exception {
        System.gc();
        System.out.println("== 不停创建 1MB 的临时对象，最多能用 " + Runtime.getRuntime().maxMemory() / 1024 / 1024 + " MB ==");
        long before = times();
        for (int i = 1; i <= 1000; i++) {
            // ① 用完就没人要了，下一圈又建新的
            byte[] picture = new byte[1024 * 1024];
            if (i % 125 == 0) bar("已经创建 " + i + " MB");
        }
        System.out.println("  一共创建了 1000 MB，没有崩，因为中间自动回收了 " + (times() - before) + " 次");

        System.out.println("\n== 两个对象互相拿着对方，能回收吗 ==");
        Node a = new Node(), b = new Node();
        // ② 让它们互相拿着对方
        a.friend = b; b.friend = a;
        WeakReference<Node> watch = new WeakReference<>(a);
        // ③ 关键：从外面再也走不到它们了
        a = null; b = null;
        System.out.println("  回收了吗？" + gone(watch) + "。Java 看的是“从根能不能走到”，不是数有几个人拿着");

        System.out.println("\n== 一直被列表拿着，就回收不了 ==");
        List<byte[]> keep = new ArrayList<>();
        System.gc(); bar("开始");
        // ④ 都放进列表，列表还在，就都收不回来
        for (int i = 0; i < 240; i++) keep.add(new byte[256 * 1024]);
        System.gc(); bar("放进列表 60MB，主动回收之后");
        // ⑤ 关键：不用了就清掉
        keep.clear();
        System.gc(); bar("清空列表，再回收之后");

        System.out.println("\n== 新对象和老对象分开放（分代） ==");
        for (MemoryPoolMXBean pool : ManagementFactory.getMemoryPoolMXBeans())
            if (pool.getType() == MemoryType.HEAP) System.out.printf("  %-22s 正在用 %d MB%n", pool.getName(), pool.getUsage().getUsed() / 1024 / 1024);
        System.out.println("  Eden 放新对象，Survivor 放活过几轮的，Old 放老的");
    }
}
