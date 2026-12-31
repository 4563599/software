package com.demo.jvm;

import java.lang.ref.*;
import java.util.*;

/**
 * V02 强、软、弱、虚引用
 * 场景：图片缓存。内存够就留着，不够就扔掉，不能让 App 崩。
 * 看什么：同一次回收，四种引用谁还在、谁没了；内存快满时软引用才被清掉。
 */
public class V02_References {
    static class Picture { final byte[] data = new byte[2 * 1024 * 1024]; }

    static String state(Object value) { return value == null ? "没了" : "还在"; }

    public static void main(String[] args) throws Exception {
        ReferenceQueue<Picture> queue = new ReferenceQueue<>();
        // ① 四张图片，用四种引用拿着
        Picture strong = new Picture();
        SoftReference<Picture> soft = new SoftReference<>(new Picture());
        // 被回收时，会进入 queue
        WeakReference<Picture> weak = new WeakReference<>(new Picture(), queue);
        PhantomReference<Picture> phantom = new PhantomReference<>(new Picture(), queue);

        System.out.println("== 刚创建 ==");
        System.out.println("  强 " + state(strong) + "  软 " + state(soft.get()) + "  弱 " + state(weak.get()) + "  虚 " + (phantom.get() == null ? "永远取不到" : ""));

        // ② 内存还够用，回收一次
        Runtime.getRuntime().gc();
        Thread.sleep(200);
        System.out.println("\n== 内存够用时，回收一次 ==");
        System.out.println("  强 " + state(strong) + "  软 " + state(soft.get()) + "  弱 " + state(weak.get()) + "   ← 弱引用见到回收就没了");

        System.out.println("\n== 从队列里得知谁被回收了 ==");
        // ③ 去队列里看，谁被回收了
        for (Reference<?> gone; (gone = queue.remove(300)) != null; )
            System.out.println("  收到通知：" + (gone == weak ? "弱引用的图片没了" : "虚引用的图片没了，可以去清理它占的文件等资源"));
        System.out.println("  LeakCanary 就是这样判断页面有没有泄漏：该没的却没进队列，就是泄漏");

        System.out.println("\n== 内存快满时 ==");
        List<byte[]> fill = new ArrayList<>();
        // ④ 不停地占内存，直到软引用也被清掉
        try { while (true) { fill.add(new byte[4 * 1024 * 1024]); if (soft.get() == null) break; } }
        catch (OutOfMemoryError e) { /* 抛出内存不足之前，一定会先清掉所有软引用 */ }
        int used = fill.size() * 4;
        fill.clear();
        System.out.println("  又占了 " + used + " MB 之后：强 " + state(strong) + "  软 " + state(soft.get()) + "   ← 软引用撑到最后才没");

        System.out.println("\n== 用在哪 ==");
        System.out.println("  强引用  平时写的变量，不会自动没，忘了放开就泄漏");
        System.out.println("  软引用  以前做图片缓存；Android 上清得太早或太晚，现在用 LruCache（案例 J18）");
        System.out.println("  弱引用  Handler 里拿着 Activity、WeakHashMap、LeakCanary");
        System.out.println("  虚引用  对象没了之后，做收尾工作");
        Reference.reachabilityFence(strong);
        Reference.reachabilityFence(phantom);
    }
}
