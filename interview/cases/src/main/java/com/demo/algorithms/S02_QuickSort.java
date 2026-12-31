package com.demo.algorithms;

import java.util.*;

/**
 * S02 快速排序和优化
 * 场景：给 2 万条订单按金额排序。
 * 看什么：每次选一个数，小的放左边、大的放右边；数据本来就有序时，选第一个数会非常慢，随机选就没事。
 */
public class S02_QuickSort {
    static int depth, deepest;
    static final Random random = new Random(1);

    /** 错误示范：总是选第一个 */
    static void first(int[] a, int low, int high, boolean show) {
        if (low >= high) return;
        deepest = Math.max(deepest, ++depth);
        int p = split(a, low, high);
        if (show) print(a, low, high, p);
        first(a, low, p - 1, show);
        first(a, p + 1, high, show);
        depth--;
    }

    /** 优化：随机选，小段用插入排序 */
    static void better(int[] a, int low, int high) {
        // 关键 2：很短时，插入排序更快
        if (high - low < 16) { insertion(a, low, high); return; }
        deepest = Math.max(deepest, ++depth);
        // 关键 1：随机挑一个换到最前面
        swap(a, low, low + random.nextInt(high - low + 1));
        int p = split(a, low, high);
        better(a, low, p - 1);
        better(a, p + 1, high);
        depth--;
    }

    /** 以 a[low] 为准，小的放左边，大的放右边，返回它最后的位置 */
    static int split(int[] a, int low, int high) {
        int pivot = a[low];
        while (low < high) {
            // 从右边找一个小的
            while (low < high && a[high] >= pivot) high--;
            // 填到左边的坑里
            a[low] = a[high];
            // 从左边找一个大的
            while (low < high && a[low] <= pivot) low++;
            // 填到右边的坑里
            a[high] = a[low];
        }
        a[low] = pivot;
        return low;
    }

    static void insertion(int[] a, int low, int high) {
        for (int i = low + 1; i <= high; i++) {
            int value = a[i], j = i - 1;
            while (j >= low && a[j] > value) { a[j + 1] = a[j]; j--; }
            a[j + 1] = value;
        }
    }

    static void swap(int[] a, int i, int j) { int t = a[i]; a[i] = a[j]; a[j] = t; }

    static void print(int[] a, int low, int high, int p) {
        System.out.println("  以 " + a[p] + " 为准：小的 " + Arrays.toString(Arrays.copyOfRange(a, low, p)) + "  [" + a[p] + "]  大的 " + Arrays.toString(Arrays.copyOfRange(a, p + 1, high + 1)));
    }

    static void time(String name, int[] source, java.util.function.Consumer<int[]> sort) {
        int[] a = source.clone();
        depth = deepest = 0;
        long start = System.nanoTime();
        String error = "";
        try { sort.accept(a); } catch (StackOverflowError e) { error = "  ← 递归太深，栈溢出了"; }
        System.out.printf("    %-10s %7.1f 毫秒  递归 %,6d 层%s%n", name, (System.nanoTime() - start) / 1e6, deepest, error);
    }

    static void bubble(int[] a) {
        for (int end = a.length - 1; end > 0; ) { int last = 0; for (int i = 0; i < end; i++) if (a[i] > a[i + 1]) { swap(a, i, i + 1); last = i; } end = last; }
    }

    public static void main(String[] args) {
        int[] small = {5, 2, 8, 1, 9, 3};
        System.out.println("== 排 " + Arrays.toString(small) + " ==");
        // ① 总是选第一个，把每一次怎么分的打印出来
        first(small, 0, small.length - 1, true);
        System.out.println("  结果 " + Arrays.toString(small));

        int[] mixed = random.ints(20_000, 0, 1_000_000).toArray(), sorted = mixed.clone();
        Arrays.sort(sorted);
        // 预热
        better(mixed.clone(), 0, mixed.length - 1);
        System.out.println("\n== 2 万个打乱的数 ==");
        time("冒泡", mixed, S02_QuickSort::bubble);
        // ② 打乱的数，选第一个也很快
        time("快排选第一个", mixed, a -> first(a, 0, a.length - 1, false));
        time("快排随机选", mixed, a -> better(a, 0, a.length - 1));
        System.out.println("\n== 2 万个本来就排好的数 ==");
        // ③ 本来就排好的数，选第一个就糟了
        time("快排选第一个", sorted, a -> first(a, 0, a.length - 1, false));
        // ④ 换成随机选，就没事了
        time("快排随机选", sorted, a -> better(a, 0, a.length - 1));
    }
}
