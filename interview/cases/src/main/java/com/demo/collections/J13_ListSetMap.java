package com.demo.collections;

import java.util.*;

/**
 * J13 List、Set、Map
 * 场景：同一批扫码记录，分别要“按顺序看”“去掉重复”“按编号查名字”。
 * 看什么：同样的数据放进不同的集合，结果和顺序都不同；查找时速度差很多。
 */
public class J13_ListSetMap {
    public static void main(String[] args) {
        String[] scans = {"SN3", "SN1", "SN3", "SN2"};
        System.out.println("扫码顺序：" + Arrays.toString(scans) + "\n");

        System.out.println("== 放进不同的集合 ==");
        // ① 同一批编号，放进 5 种集合
        System.out.println("  ArrayList      " + new ArrayList<>(List.of(scans)) + "  有顺序，能重复");
        System.out.println("  HashSet        " + new HashSet<>(List.of("SN3", "SN1", "SN2")) + "       去重，不保证顺序");
        System.out.println("  LinkedHashSet  " + new LinkedHashSet<>(Arrays.asList(scans)) + "       去重，保留扫码顺序");
        System.out.println("  TreeSet        " + new TreeSet<>(Arrays.asList(scans)) + "       去重，自动排序");

        Map<String, Integer> times = new LinkedHashMap<>();
        // ② 有就加一，没有就放 1
        for (String sn : scans) times.merge(sn, 1, Integer::sum);
        System.out.println("  LinkedHashMap  " + times + " 一个编号对应一个值：扫了几次");

        System.out.println("\n== 10 万个编号里找 2000 个 ==");
        List<Integer> list = new ArrayList<>();
        for (int i = 0; i < 100_000; i++) list.add(i);
        Set<Integer> set = new HashSet<>(list);
        long start = System.nanoTime();
        int found = 0;
        // ③ List：从头一个个比
        for (int i = 0; i < 2000; i++) if (list.contains(i * 50)) found++;
        double slow = (System.nanoTime() - start) / 1e6;
        start = System.nanoTime();
        // ④ 关键：Set 先算出在哪一格，直接看
        for (int i = 0; i < 2000; i++) if (set.contains(i * 50)) found++;
        double fast = (System.nanoTime() - start) / 1e6;
        System.out.printf("  List.contains %8.2f 毫秒%n  Set.contains  %8.2f 毫秒%n", slow, fast);
        System.out.println("\n结论：要顺序用 List，要去重或经常判断“有没有”用 Set，要按 key 找用 Map。（共找到 " + found + " 次）");
    }
}
