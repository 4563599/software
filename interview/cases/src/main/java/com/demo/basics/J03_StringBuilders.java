package com.demo.basics;

/**
 * J03 String、StringBuffer、StringBuilder
 * 场景：导出日志，把几万行拼成一段文字。
 * 看什么：用 String 拼慢几十倍；StringBuilder 被多个线程同时用会丢字，StringBuffer 不会。
 */
public class J03_StringBuilders {
    static final int LINES = 20_000;

    public static void main(String[] args) throws Exception {
        System.out.println("== 拼 " + LINES + " 次，看用时 ==");
        long start = System.nanoTime();
        String text = "";
        for (int i = 0; i < LINES; i++) text += "x";    // 每次都新建一个字符串，把前面的全抄一遍
        show("String +=", start);

        start = System.nanoTime();
        StringBuffer buffer = new StringBuffer();
        for (int i = 0; i < LINES; i++) buffer.append("x");     // 每次加锁，但只在后面接着写
        show("StringBuffer", start);

        start = System.nanoTime();
        StringBuilder builder = new StringBuilder();
        for (int i = 0; i < LINES; i++) builder.append("x");    // 关键：不加锁，也不抄前面的
        show("StringBuilder", start);

        System.out.println("\n== 4 个线程往同一个里面写，每个写 5000 个字，应该是 20000 ==");
        StringBuffer safe = new StringBuffer();
        StringBuilder unsafe = new StringBuilder();
        Thread[] threads = new Thread[4];
        for (int i = 0; i < threads.length; i++) {
            threads[i] = new Thread(() -> {
                for (int n = 0; n < 5000; n++) {
                    safe.append('x');
                    try { unsafe.append('x'); } catch (IndexOutOfBoundsException ignored) { }  // 还可能直接报错
                }
            });
            threads[i].start();
        }
        for (Thread thread : threads) thread.join();
        System.out.println("  StringBuffer ：" + safe.length());
        System.out.println("  StringBuilder：" + unsafe.length() + (unsafe.length() < 20_000 ? "（丢字了）" : "（这次碰巧没丢，多运行几次看看）"));

        System.out.println("\n结论：平时用 StringBuilder；多个线程共用同一个才用 StringBuffer；String 不要在循环里 +=。");
    }

    static void show(String name, long start) {
        double ms = (System.nanoTime() - start) / 1e6;
        System.out.printf("  %-14s %8.2f 毫秒  %s%n", name, ms, "█".repeat((int) Math.min(50, Math.ceil(ms / 4))));
    }
}
