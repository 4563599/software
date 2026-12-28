package com.demo.collections;

import java.util.*;
import java.util.concurrent.*;

/**
 * J19 线程安全的集合
 * 场景：监听器列表。一边通知所有监听器，一边有人取消监听。
 * 看什么：普通列表边遍历边删会崩；CopyOnWriteArrayList 不会，但每次写都要抄一份，写多了很慢。
 */
public class J19_SafeCollections {

    static void notifyAndRemove(String name, List<String> listeners) {
        Collections.addAll(listeners, "页面", "通知栏", "日志");
        StringBuilder called = new StringBuilder();
        try {
            for (String listener : listeners) {
                called.append(listener).append(' ');
                // 收到通知后就取消自己
                if (listener.equals("页面")) listeners.remove(listener);
            }
            System.out.printf("  %-22s 通知到：%s，剩下 %s%n", name, called, listeners);
        } catch (ConcurrentModificationException e) {
            System.out.printf("  %-22s 通知到：%s，然后崩溃 ConcurrentModificationException%n", name, called);
        }
    }

    static double write(Collection<Integer> list) {
        long start = System.nanoTime();
        for (int i = 0; i < 20_000; i++) list.add(i);
        return (System.nanoTime() - start) / 1e6;
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== 边通知边删 ==");
        // ① 同样的“一边通知一边删”，换 3 种列表
        notifyAndRemove("ArrayList", new ArrayList<>());
        // ② 单个方法安全，遍历还得自己加锁
        notifyAndRemove("synchronizedList", Collections.synchronizedList(new ArrayList<>()));
        // ③ 关键：遍历的是旧的那一份
        notifyAndRemove("CopyOnWriteArrayList", new CopyOnWriteArrayList<>());

        System.out.println("\n== 代价：连续写 2 万次 ==");
        write(new ArrayList<>());
        // ④ 同样连续写 2 万次，看代价
        System.out.printf("  synchronizedList      %7.1f 毫秒%n", write(Collections.synchronizedList(new ArrayList<>())));
        System.out.printf("  ConcurrentLinkedQueue %7.1f 毫秒%n", write(new ConcurrentLinkedQueue<>()));
        System.out.printf("  CopyOnWriteArrayList  %7.1f 毫秒  ← 每写一次抄一遍%n", write(new CopyOnWriteArrayList<>()));

        System.out.println("\n== 怎么选 ==");
        System.out.println("  读多写少（监听器）      CopyOnWriteArrayList");
        System.out.println("  按 key 存取             ConcurrentHashMap（案例 J17）");
        System.out.println("  一边放一边取            BlockingQueue（案例 T09）");
        System.out.println("  需要排好序              ConcurrentSkipListMap " + new ConcurrentSkipListMap<>(Map.of(3, "丙", 1, "甲", 2, "乙")));
    }
}
