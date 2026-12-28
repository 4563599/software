package com.demo.algorithms;

import java.util.*;

/**
 * S06 时间复杂度和空间复杂度
 * 场景：判断一批编号里有没有重复的。
 * 看什么：数据变成 10 倍时，各种写法的次数变成多少倍；用空间换时间。
 */
public class S06_Complexity {
    static long steps;

    // O(log n)：每次砍掉一半
    static int binary(int[] a, int value) {
        int low = 0, high = a.length - 1;
        while (low <= high) { steps++; int mid = (low + high) >>> 1; if (a[mid] == value) return mid; if (a[mid] < value) low = mid + 1; else high = mid - 1; }
        return -1;
    }

    // 时间 O(n²)，空间 O(1)
    static boolean twoLoops(int[] a) {
        for (int i = 0; i < a.length; i++) for (int j = i + 1; j < a.length; j++) { steps++; if (a[i] == a[j]) return true; }
        return false;
    }

    // 时间 O(n)，空间 O(n)
    static boolean useSet(int[] a) {
        Set<Integer> seen = new HashSet<>();
        for (int value : a) { steps++; if (!seen.add(value)) return true; }
        return false;
    }

    static long count(Runnable work) { steps = 0; work.run(); return steps; }

    public static void main(String[] args) {
        System.out.println("== 数据变多，要做的次数怎么变 ==");
        System.out.printf("  %-8s %10s %10s %10s %16s%n", "n", "O(1)", "O(log n)", "O(n)", "O(n*n)");
        for (int n : new int[]{100, 1_000, 10_000, 100_000}) {
            int[] a = new int[n];
            for (int i = 0; i < n; i++) a[i] = i;
            // ① 每种写法各跑一遍，数一数做了多少次
            long log = count(() -> binary(a, n - 1)), line = count(() -> useSet(a));
            // 太多了，直接算
            long square = n <= 10_000 ? count(() -> twoLoops(a)) : (long) n * (n - 1) / 2;
            System.out.printf("  %-8d %10d %10d %,10d %,16d%n", n, 1, log, line, square);
        }
        System.out.println("  数据变成 1000 倍：O(log n) 只多了几次，O(n*n) 变成 100 万倍");

        System.out.println("\n== 4 万个编号有没有重复：用空间换时间 ==");
        int[] a = new int[40_000];
        for (int i = 0; i < a.length; i++) a[i] = i;
        long start = System.nanoTime();
        // ② 两层循环：慢，但不多占内存
        twoLoops(a);
        System.out.printf("  两层循环  %8.1f 毫秒，不用额外的内存%n", (System.nanoTime() - start) / 1e6);
        start = System.nanoTime();
        // ③ 用 HashSet 记住见过的：快，但要多占内存
        useSet(a);
        System.out.printf("  HashSet   %8.1f 毫秒，要多存 4 万个数%n", (System.nanoTime() - start) / 1e6);
    }
}
