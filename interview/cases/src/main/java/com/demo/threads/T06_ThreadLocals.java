package com.demo.threads;

import java.text.SimpleDateFormat;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * T06 ThreadLocal
 * 场景：八个线程一起处理 2000 个日期；线程池里一个接一个地处理请求；三个窗口一起计数。
 * 看什么：日期工具大家共用会出错，每个线程一份就对了；用完忘了 remove，下一个请求会读到上一个人；要算总数，不能用 ThreadLocal。
 */
public class T06_ThreadLocals {

    public static void main(String[] args) throws Exception {
        formatDates();
        handleRequests();
        countTogether();
    }

    // ---------- 每个线程一个日期工具 ----------

    static final SimpleDateFormat SHARED = new SimpleDateFormat("yyyy-MM-dd");

    // 关键：每个线程第一次 get() 时，自己创建一个，以后都用自己的
    static final ThreadLocal<SimpleDateFormat> FORMAT =
            ThreadLocal.withInitial(() -> new SimpleDateFormat("yyyy-MM-dd"));

    /** 错误：大家共用一个，里面的日历会被别的线程改掉 */
    static String formatWrong(String day) throws Exception {
        return SHARED.format(SHARED.parse(day));
    }

    /** 加锁：还是共用一个，排队用（用时间换安全） */
    static String formatLocked(String day) throws Exception {
        synchronized (SHARED) {
            return SHARED.format(SHARED.parse(day));
        }
    }

    /** ThreadLocal：每个线程用自己的，不用排队（用空间换安全） */
    static String format(String day) throws Exception {
        return FORMAT.get().format(FORMAT.get().parse(day));
    }

    static void formatDates() throws InterruptedException {
        System.out.println("== 2000 个日期，先解析再转回来，应该和原来一样 ==");
        test("大家共用一个", T06_ThreadLocals::formatWrong);
        test("加锁，排队用一个", T06_ThreadLocals::formatLocked);
        test("ThreadLocal，每个线程一个", T06_ThreadLocals::format);
    }

    interface Format { String apply(String day) throws Exception; }

    static void test(String name, Format format) throws InterruptedException {
        String[] days = new String[2000];
        for (int i = 0; i < days.length; i++) days[i] = String.format("20%02d-%02d-%02d", i % 30 + 10, i % 12 + 1, i % 28 + 1);
        AtomicInteger wrong = new AtomicInteger(), error = new AtomicInteger();
        ExecutorService pool = Executors.newFixedThreadPool(8);
        long start = System.nanoTime();
        for (String day : days) {
            pool.execute(() -> {
                try { if (!day.equals(format.apply(day))) wrong.incrementAndGet(); } catch (Exception e) { error.incrementAndGet(); }
            });
        }
        pool.shutdown();
        pool.awaitTermination(1, TimeUnit.MINUTES);
        System.out.printf("  %s %s：结果错误 %d 次，报错 %d 次，%.0f 毫秒%n", wrong.get() + error.get() == 0 ? "√" : "×",
                name, wrong.get(), error.get(), (System.nanoTime() - start) / 1e6);
    }

    // ---------- 一次请求里到处都要用的信息 ----------

    static final ThreadLocal<String> USER = new ThreadLocal<>();

    static class Request {
        final String user;                      // 没登录就是 null

        Request(String user) { this.user = user; }
    }

    /** 错误：用完没有清掉 */
    static void handleWrong(Request request) {
        if (request.user != null) USER.set(request.user);
        service();
    }

    static void handle(Request request) {
        if (request.user != null) USER.set(request.user);
        try {
            service();                          // 里面任何地方都能 USER.get()，不用一层层传参数
        } finally {
            USER.remove();                      // 关键：线程池会重复用线程，不清掉，下一个请求会读到上一个人的
        }
    }

    static void service() { System.out.println("    当前用户：" + USER.get()); }

    static void handleRequests() throws Exception {
        ExecutorService pool = Executors.newFixedThreadPool(1);     // 只有 1 个线程，会被反复使用
        System.out.println("\n== 用完没有 remove（错误） ==");
        pool.submit(() -> handleWrong(new Request("小明"))).get();
        pool.submit(() -> handleWrong(new Request(null))).get();
        System.out.println("  × 第二个请求没有登录，却读到了小明");
        pool.submit(USER::remove).get();
        System.out.println("\n== 在 finally 里 remove ==");
        pool.submit(() -> handle(new Request("小明"))).get();
        pool.submit(() -> handle(new Request(null))).get();
        System.out.println("  √ 第二个请求没有登录，读到的是 null");
        pool.shutdown();
    }

    // ---------- 不能代替 synchronized ----------

    static final ThreadLocal<Integer> OWN = ThreadLocal.withInitial(() -> 0);
    static int total;

    /** 错误：想算总数，却各加各的 */
    static void addWrong() { OWN.set(OWN.get() + 1); }

    static synchronized void add() { total++; }     // 要一起改同一个数，还是得排队

    static void countTogether() throws InterruptedException {
        System.out.println("\n== 三个窗口各加 100 次，要算总数 ==");
        Thread[] windows = new Thread[3];
        for (int i = 0; i < 3; i++) {
            windows[i] = new Thread(() -> { for (int n = 0; n < 100; n++) { addWrong(); add(); } });
            windows[i].start();
        }
        for (Thread window : windows) window.join();
        System.out.println("  × ThreadLocal：主线程读到 " + OWN.get() + "，每个窗口只加了自己那一份");
        System.out.println("  √ synchronized：主线程读到 " + total);
    }
}
