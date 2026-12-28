package com.demo.collections;

import java.util.*;

/**
 * J14 ArrayList 与 LinkedList
 * 场景：消息列表。滚动时按位置取，新消息插到最前面。
 * 看什么：按位置取，ArrayList 快得多；在最前面插入，LinkedList 快；在中间插入，LinkedList 并不快。
 */
public class J14_ArrayListVsLinkedList {
    static final int SIZE = 60_000;

    interface Work { void run(List<Integer> list); }

    static double time(List<Integer> list, Work work) {
        for (int i = 0; i < SIZE; i++) list.add(i);
        long start = System.nanoTime();
        work.run(list);
        return (System.nanoTime() - start) / 1e6;
    }

    static void compare(String name, Work work) {
        // 先跑一遍预热，再计时
        time(new ArrayList<>(), work);
        time(new LinkedList<>(), work);
        double array = time(new ArrayList<>(), work), linked = time(new LinkedList<>(), work);
        double max = Math.max(array, linked);
        System.out.println(name);
        System.out.printf("  ArrayList  %8.2f 毫秒 %s%n", array, "█".repeat((int) Math.max(1, array / max * 40)));
        System.out.printf("  LinkedList %8.2f 毫秒 %s%n%n", linked, "█".repeat((int) Math.max(1, linked / max * 40)));
    }

    public static void main(String[] args) {
        System.out.println("列表里先放 " + SIZE + " 个元素\n");
        compare("1. 随机按位置取 3000 次：数组直接算出地址；链表要一个个数过去", list -> {
            Random random = new Random(1);
            long sum = 0;
            // ① 按位置取：get(随机位置)
            for (int i = 0; i < 3000; i++) sum += list.get(random.nextInt(SIZE));
            if (sum < 0) System.out.println();
        });
        compare("2. 在最前面插入 3000 次：数组每次要把后面的全部挪一格；链表只改两个指向", list -> {
            // ② 插到最前面：add(0, …)
            for (int i = 0; i < 3000; i++) list.add(0, i);
        });
        compare("3. 在正中间插入 3000 次：链表要先走到中间，反而更慢", list -> {
            // ③ 插到正中间：add(一半的位置, …)
            for (int i = 0; i < 3000; i++) list.add(list.size() / 2, i);
        });
        compare("4. 从头遍历一遍：两个都要走完，数组在内存里挨着放，读得更快", list -> {
            long sum = 0;
            // ④ 从头到尾读一遍
            for (int round = 0; round < 20; round++) for (int value : list) sum += value;
            if (sum < 0) System.out.println();
        });
        System.out.println("结论：绝大多数时候用 ArrayList。需要在两头进出，用 ArrayDeque。");
    }
}
