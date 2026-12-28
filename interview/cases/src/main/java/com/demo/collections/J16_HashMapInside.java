package com.demo.collections;

import java.lang.reflect.Field;
import java.util.*;


/**
 * J16 HashMap 内部长什么样
 * 场景：用编号找充电桩。
 * 看什么：直接打印出 16 个格子里各放了谁；第 13 个放进去时变成 32 格；哈希值全都一样时有多慢。
 */
public class J16_HashMapInside {

    static Object[] table(Map<?, ?> map) throws Exception {
        Field field = HashMap.class.getDeclaredField("table");
        field.setAccessible(true);
        return (Object[]) field.get(map);
    }

    /** 一个 key 该在第几格，和 HashMap 自己算的一样 */
    static int place(Object key, int size) {
        int h = key.hashCode();
        return (h ^ (h >>> 16)) & (size - 1);
    }

    static void print(Map<?, ?> map) throws Exception {
        int size = table(map).length;
        // 第几格 → 里面有谁
        Map<Integer, List<Object>> places = new TreeMap<>();
        for (Object key : map.keySet()) places.computeIfAbsent(place(key, size), i -> new ArrayList<>()).add(key);
        places.forEach((i, keys) -> {
            StringBuilder line = new StringBuilder();
            for (Object key : keys) line.append(line.length() > 0 ? " → " : "").append(key);
            String more = keys.size() > 1 ? "   ← 撞到同一格，排成链表" : "";
            System.out.printf("  第 %2d 格：%s%s%n", i, line, more);
        });
    }

    /** 哈希值写得很差：所有对象都一样 */
    static class Bad implements Comparable<Bad> {
        final int id;
        Bad(int id) { this.id = id; }
        @Override public int hashCode() { return 1; }
        @Override public boolean equals(Object other) { return other instanceof Bad && ((Bad) other).id == id; }
        @Override public int compareTo(Bad other) { return Integer.compare(id, other.id); }
    }

    public static void main(String[] args) throws Exception {
        System.out.println("== 放 12 个，看它们在哪一格 ==");
        Map<String, Integer> map = new HashMap<>();
        // ① 放 12 个，正好没超过 16 × 0.75
        for (int i = 1; i <= 12; i++) map.put("桩" + i, i);
        print(map);
        String key = "桩1";
        // 关键：高位和低位混一下，减少撞到一起
        int h = key.hashCode(), hash = h ^ (h >>> 16);
        System.out.println("  “桩1”的位置 = (16 - 1) & hash = " + (15 & hash));

        System.out.println("\n== 再放一个，超过 16 × 0.75 = 12，格子翻倍 ==");
        System.out.print("  放第 13 个：" + table(map).length + " 格 → ");
        // ② 放第 13 个，格子翻倍
        map.put("桩13", 13);
        System.out.println(table(map).length + " 格，所有元素重新排位置：");
        print(map);

        System.out.println("\n== 全撞在一格：链表变成红黑树 ==");
        Map<Bad, Integer> same = new HashMap<>();
        for (int i = 1; i <= 11; i++) {
            // ③ 每个 Bad 的 hashCode 都是 1，全放进同一格
            same.put(new Bad(i), i);
            Object[] table = table(same);
            if (i >= 8) System.out.printf("  放了 %2d 个：%d 格，这一格里是 %s%n", i, table.length, table[1].getClass().getSimpleName().equals("TreeNode") ? "红黑树" : "链表");
        }
        System.out.println("  链表超过 8 个时，格子不到 64 就先扩容；到了 64 格才变成树。");

        System.out.println("\n== 哈希写得好不好，差多少：放 2 万个再全部找一遍 ==");
        long start = System.nanoTime();
        Map<Integer, Integer> good = new HashMap<>();
        // ④ 正常的 key，分散在很多格里
        for (int i = 0; i < 20_000; i++) good.put(i, i);
        for (int i = 0; i < 20_000; i++) good.get(i);
        System.out.printf("  正常的 hashCode   %7.1f 毫秒%n", (System.nanoTime() - start) / 1e6);
        start = System.nanoTime();
        Map<Bad, Integer> bad = new HashMap<>();
        // ⑤ 哈希值全一样的 key，全挤在一格
        for (int i = 0; i < 20_000; i++) bad.put(new Bad(i), i);
        for (int i = 0; i < 20_000; i++) bad.get(new Bad(i));
        System.out.printf("  全部返回 1        %7.1f 毫秒（多亏有红黑树，不然更慢）%n", (System.nanoTime() - start) / 1e6);
    }
}
