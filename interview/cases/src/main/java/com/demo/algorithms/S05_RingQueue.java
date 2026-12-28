package com.demo.algorithms;

/**
 * S05 循环队列
 * 场景：只保留最近 5 条蓝牙日志，新的来了就盖掉最老的。
 * 看什么：数组一直是 5 格，不用搬动；和每次都整体往前挪一格比，差多少。
 */
public class S05_RingQueue {
    static class Ring {
        // head 是最老的那个在哪一格
        final String[] data; int head, size;
        Ring(int max) { data = new String[max]; }

        void add(String text) {
            // 关键：用取余，走到头就绕回第 0 格
            data[(head + size) % data.length] = text;
            if (size < data.length) size++;
            // 满了：最老的被盖掉，起点往后挪
            else head = (head + 1) % data.length;
        }

        String[] all() {
            String[] out = new String[size];
            for (int i = 0; i < size; i++) out[i] = data[(head + i) % data.length];
            return out;
        }
    }

    public static void main(String[] args) {
        System.out.println("== 只有 5 格，放 8 条 ==");
        // ① 只有 5 格，后面不会再变大
        Ring ring = new Ring(5);
        for (int i = 1; i <= 8; i++) {
            // ② 第 6 条开始，会盖掉最老的
            ring.add("日志" + i);
            StringBuilder boxes = new StringBuilder();
            for (int n = 0; n < 5; n++) boxes.append(n == ring.head ? " >" : "  ").append(ring.data[n] == null ? "[空   ]" : "[" + ring.data[n] + "]");
            System.out.println("  放第 " + i + " 条：" + boxes);
        }
        System.out.println("  （> 是最老的一条）按时间顺序取出：" + String.join(" ", ring.all()));

        System.out.println("\n== 保留最近 5 万条，放 30 万条 ==");
        int max = 50_000, total = 300_000;
        Ring big = new Ring(max);
        long start = System.nanoTime();
        // ③ 循环队列：放 30 万条，什么都不用搬
        for (int i = 0; i < total; i++) big.add("x");
        double fast = (System.nanoTime() - start) / 1e6;
        String[] plain = new String[max];
        start = System.nanoTime();
        int size = 0;
        for (int i = 0; i < total; i++) {
            // 每来一条，所有的都往前挪一格
            if (size == max) System.arraycopy(plain, 1, plain, 0, --size);
            plain[size++] = "x";
        }
        System.out.printf("  循环队列   %8.1f 毫秒%n  整体往前挪 %8.1f 毫秒%n", fast, (System.nanoTime() - start) / 1e6);
        System.out.println("\n用在哪：最近的日志、录音缓冲区、ArrayDeque、ArrayBlockingQueue 内部都是它。");
    }
}
