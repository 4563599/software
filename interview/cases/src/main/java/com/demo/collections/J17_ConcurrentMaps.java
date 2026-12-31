package com.demo.collections;

import java.util.*;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * J17 HashMap、Hashtable、ConcurrentHashMap
 * 场景：8 个线程同时统计充电记录。
 * 看什么：HashMap 会丢数据；另外两个不丢，但 ConcurrentHashMap 快；“先查再放”两步合起来仍然会算错。
 */
public class J17_ConcurrentMaps {
    static final int THREADS = 8, EACH = 40_000;

    static void together(Runnable work) throws InterruptedException {
        Thread[] threads = new Thread[THREADS];
        for (int i = 0; i < THREADS; i++) (threads[i] = new Thread(work)).start();
        for (Thread thread : threads) thread.join();
    }

    /** 开始，等它们做完。几个线程会把 HashMap 弄坏，偶尔有线程在里面转圈出不来，所以最多等 10 秒 */
    static boolean finish(Thread... threads) throws InterruptedException {
        for (Thread thread : threads) { thread.setDaemon(true); thread.start(); }
        long end = System.currentTimeMillis() + 10_000;
        for (Thread thread : threads) thread.join(Math.max(1, end - System.currentTimeMillis()));
        return Arrays.stream(threads).noneMatch(Thread::isAlive);
    }

    static void fill(String name, Map<Integer, Integer> map) throws InterruptedException {
        Thread[] threads = new Thread[THREADS];
        for (int i = 0; i < THREADS; i++) {
            // 每个线程放不同的 key，理论上互不影响
            int from = i * EACH;
            threads[i] = new Thread(() -> {
                try { for (int n = 0; n < EACH; n++) map.put(from + n, n); }
                catch (RuntimeException e) { System.out.println("    " + name + " 里有线程直接报错：" + e.getClass().getSimpleName()); }
            });
        }
        int all = THREADS * EACH;
        AtomicInteger real = new AtomicInteger();
        boolean done = finish(threads) && finish(new Thread(() -> { for (int i = 0; i < all; i++) if (map.get(i) != null) real.incrementAndGet(); }));
        if (!done) System.out.printf("  %-18s 有线程在里面转圈，出不来了%n", name);
        else System.out.printf("  %-18s 找得到 %,d / %,d 个%s%n", name, real.get(), all, real.get() < all ? "  ← 丢了 " + (all - real.get()) + " 个" : "");
    }

    static double read(Map<Integer, Integer> map) throws InterruptedException {
        for (int i = 0; i < 1000; i++) map.put(i, i);
        long start = System.nanoTime();
        together(() -> { for (int i = 0; i < 100_000; i++) map.get(i % 1000); });
        return (System.nanoTime() - start) / 1e6;
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== " + THREADS + " 个线程同时放 ==");
        // ① 三种表，用同样的办法让很多线程一起放
        fill("HashMap", new HashMap<>());
        // 每个方法都锁住整张表
        fill("Hashtable", new Hashtable<>());
        // 关键：放的时候只锁那一格，查的时候不用锁
        fill("ConcurrentHashMap", new ConcurrentHashMap<>());

        System.out.println("\n== " + THREADS + " 个线程同时查，每个查 10 万次 ==");
        // ② 先跑一遍预热，再让很多线程一起查
        read(new Hashtable<>()); read(new ConcurrentHashMap<>());
        System.out.printf("  Hashtable          %6.1f 毫秒，查也要排队%n", read(new Hashtable<>()));
        System.out.printf("  ConcurrentHashMap  %6.1f 毫秒，查不用排队%n", read(new ConcurrentHashMap<>()));

        System.out.println("\n== 能不能放 null ==");
        List<Map<String, String>> maps = List.of(new HashMap<>(), new Hashtable<>(), new ConcurrentHashMap<>());
        for (Map<String, String> map : maps) {
            String result;
            // ③ 试着放一个 null 的 key
            try { map.put(null, "x"); result = "可以"; } catch (NullPointerException e) { result = "空指针异常"; }
            System.out.printf("  %-18s %s%n", map.getClass().getSimpleName(), result);
        }

        System.out.println("\n== 线程安全的集合，也会被用错：8 个线程各加 1 万次 ==");
        Map<String, Integer> wrong = new ConcurrentHashMap<>(Map.of("次数", 0)), right = new ConcurrentHashMap<>(Map.of("次数", 0));
        together(() -> {
            for (int i = 0; i < 10_000; i++) {
                // ④ 错：查和放是两步，中间会被插队
                wrong.put("次数", wrong.get("次数") + 1);
                // ⑤ 关键：一步完成
                right.merge("次数", 1, Integer::sum);
            }
        });
        System.out.println("  get 再 put：" + wrong.get("次数"));
        System.out.println("  merge     ：" + right.get("次数"));
    }
}
