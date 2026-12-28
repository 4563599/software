package com.demo.algorithms;

import java.util.Arrays;

/**
 * S01 冒泡排序和优化
 * 场景：给 6 个充电桩按距离从近到远排。
 * 看什么：每一轮把最大的“冒”到最后；加两个小优化后，比较次数少了多少。
 */
public class S01_BubbleSort {
    static int compares, swaps;

    static void plain(int[] a, boolean show) {
        for (int round = 0; round < a.length - 1; round++) {
            for (int i = 0; i < a.length - 1; i++) {
                compares++;
                // 前面的大，就交换
                if (a[i] > a[i + 1]) swap(a, i);
            }
            if (show) print("第 " + (round + 1) + " 轮", a, a.length - 1 - round);
        }
    }

    static void better(int[] a, boolean show) {
        int end = a.length - 1;
        for (int round = 1; end > 0; round++) {
            // 这一轮最后一次交换的位置
            int last = 0;
            // 关键 1：后面已经排好的不用再比
            for (int i = 0; i < end; i++) {
                compares++;
                if (a[i] > a[i + 1]) { swap(a, i); last = i; }
            }
            if (show) print("第 " + round + " 轮", a, last + 1);
            // 关键 2：最后交换的位置之后都是好的；一次都没交换就结束
            end = last;
        }
    }

    static void swap(int[] a, int i) { swaps++; int t = a[i]; a[i] = a[i + 1]; a[i + 1] = t; }

    static void print(String name, int[] a, int sortedFrom) {
        StringBuilder line = new StringBuilder();
        for (int i = 0; i < a.length; i++) line.append(i == sortedFrom ? " | " : " ").append(a[i]);
        System.out.println("  " + name + "：" + line + "      （竖线后面已经排好）");
    }

    interface Sort { void run(int[] a, boolean show); }

    static void count(String name, int[] source, Sort sort) {
        compares = swaps = 0;
        sort.run(source.clone(), false);
        System.out.printf("    %s 比较 %,9d 次，交换 %,9d 次%n", name, compares, swaps);
    }

    public static void main(String[] args) {
        int[] a = {5, 1, 4, 2, 8, 9};
        System.out.println("原来的顺序：" + Arrays.toString(a));
        System.out.println("\n== 没优化：总要跑满 5 轮 ==");
        // ① 没优化：不管排没排好，都跑满
        plain(a.clone(), true);
        System.out.println("\n== 优化后：排好了就停 ==");
        // ② 优化后：用同一组数，排好了就停
        better(a.clone(), true);

        System.out.println("\n== 2000 个数 ==");
        int[] random = new java.util.Random(1).ints(2000, 0, 10_000).toArray(), almost = random.clone();
        Arrays.sort(almost);
        // 差不多排好了，只有一个位置不对
        almost[0] = 5000;
        System.out.println("  完全打乱：");
        // ③ 2000 个数，全打乱
        count("没优化", random, S01_BubbleSort::plain);
        count("优化后", random, S01_BubbleSort::better);
        System.out.println("  差不多排好：");
        // ④ 2000 个数，差不多已经排好
        count("没优化", almost, S01_BubbleSort::plain);
        count("优化后", almost, S01_BubbleSort::better);
    }
}
