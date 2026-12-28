package com.demo.collections;

import java.util.*;

/**
 * J18 LinkedHashMap 与 LRU 缓存
 * 场景：图片缓存最多放 3 张，满了就扔掉最久没看的那张。
 * 看什么：每一步之后缓存里是谁；和“先进先出”比，常看的图片不会被扔掉。
 */
public class J18_LruCache {

    static class Cache<K, V> extends LinkedHashMap<K, V> {
        private final int max;

        Cache(int max, boolean recent) {
            // 关键：第三个参数 true = 按“最近用过”排，false = 按放进去的顺序排
            super(16, 0.75f, recent);
            this.max = max;
        }

        @Override protected boolean removeEldestEntry(Map.Entry<K, V> eldest) {
            // 关键：返回 true，就自动删掉排在最前面的
            return size() > max;
        }
    }

    static int run(String name, boolean recent, String[] views) {
        System.out.println("== " + name + " ==");
        Cache<String, String> cache = new Cache<>(3, recent);
        int hits = 0;
        for (String picture : views) {
            boolean hit = cache.get(picture) != null;
            if (hit) hits++; else cache.put(picture, picture);
            System.out.printf("  看 %s：%s  缓存 %s%n", picture, hit ? "命中，不用下载" : "没有，去下载  ", cache.keySet());
        }
        System.out.println("  命中 " + hits + " / " + views.length + " 次\n");
        return hits;
    }

    public static void main(String[] args) {
        // A 是首页图，会反复看到
        String[] views = {"A", "B", "C", "A", "D", "A", "E", "A", "F", "A"};
        System.out.println("看图顺序 " + String.join(" ", views) + "，最左边的最先被扔掉\n");
        // ① 第二个参数是 false：看过的图位置不动
        int old = run("先进先出（accessOrder = false）", false, views);
        // ② 第二个参数是 true：看过的图挪到最后
        int lru = run("LRU（accessOrder = true）", true, views);
        System.out.println("结论：同样大小的缓存，LRU 命中 " + lru + " 次，先进先出只有 " + old + " 次。Android 的 LruCache 就是这个原理。");
    }
}
