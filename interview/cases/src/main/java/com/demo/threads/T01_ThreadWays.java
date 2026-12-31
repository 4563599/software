package com.demo.threads;

import java.util.concurrent.*;

/**
 * T01 使用多线程的方式、run() 与 start()
 * 场景：查充电桩的状态，每查一个要等 300 毫秒。
 * 看什么：四种方式各在哪个线程里查；调 run() 是一个个查，要 900 毫秒，调 start() 是同时查，只要 300 毫秒。
 */
public class T01_ThreadWays {

    public static void main(String[] args) throws Exception {
        // ① 四种方式，各查一次
        extendThread();
        useRunnable();
        useCallable();
        usePool();
        // ② 只差一个方法名：run() 和 start()
        runWrong();
        startRight();
        // ③ 同一个线程启动两次
        startTwice();
    }

    static String query(String sn) {
        // 等充电桩回话
        pause(300);
        System.out.println("  " + sn + " 空闲，在线程 " + Thread.currentThread().getName() + " 里查的");
        return sn + " 空闲";
    }

    // ---------- 方式 1：继承 Thread ----------

    static class QueryThread extends Thread {
        private final String sn;

        QueryThread(String sn) { this.sn = sn; }

        @Override
        public void run() { query(sn); }
    }

    static void extendThread() throws InterruptedException {
        begin("方式 1：继承 Thread");
        Thread thread = new QueryThread("桩1");
        // 关键：start 才会开新线程，新线程去执行 run()
        thread.start();
        thread.join();   // 等它查完
    }

    // ---------- 方式 2：实现 Runnable ----------

    static class QueryTask implements Runnable {
        private final String sn;

        QueryTask(String sn) { this.sn = sn; }

        @Override
        public void run() { query(sn); }
    }

    static void useRunnable() throws InterruptedException {
        begin("方式 2：实现 Runnable，任务和线程分开");
        Thread thread = new Thread(new QueryTask("桩2"), "我的线程");
        // 任务是 QueryTask，做事的是“我的线程”
        thread.start();
        thread.join();
    }

    // ---------- 方式 3：实现 Callable ----------

    static class QueryCall implements Callable<String> {
        private final String sn;

        QueryCall(String sn) { this.sn = sn; }

        @Override
        // 可以返回结果，也可以抛异常
        public String call() { return query(sn); }
    }

    static void useCallable() throws Exception {
        begin("方式 3：实现 Callable，能拿到结果");
        FutureTask<String> task = new FutureTask<>(new QueryCall("桩3"));
        new Thread(task).start();
        // 会等到查完为止
        System.out.println("  结果：" + task.get());
    }

    // ---------- 方式 4：线程池 ----------

    static void usePool() throws Exception {
        begin("方式 4：线程池，4 个桩只用 2 个线程");
        ExecutorService pool = Executors.newFixedThreadPool(2);
        // execute：不要结果
        for (int i = 4; i <= 6; i++) pool.execute(new QueryTask("桩" + i));
        // submit：要结果
        Future<String> future = pool.submit(new QueryCall("桩7"));
        // 不再接新任务，做完手里的就下班
        pool.shutdown();
        pool.awaitTermination(5, TimeUnit.SECONDS);
        System.out.println("  结果：" + future.get());
    }

    // ---------- run() 与 start() ----------

    /** 错误：调 run() 只是普通的方法调用，还在当前线程里跑 */
    static void runWrong() {
        begin("调 run()（错误）");
        // 错：这里没有开新线程，三个桩一个接一个查
        for (int i = 1; i <= 3; i++) new QueryThread("桩" + i).run();
        System.out.println("  × 一个个查，用了 " + used() + " 毫秒");
    }

    static void startRight() throws InterruptedException {
        begin("调 start()");
        Thread[] threads = new Thread[3];
        for (int i = 0; i < 3; i++) {
            threads[i] = new QueryThread("桩" + (i + 1));
            // 关键：start 才会开新线程，不等它做完就往下走
            threads[i].start();
        }
        for (Thread thread : threads) thread.join();
        System.out.println("  √ 同时查，用了 " + used() + " 毫秒");
    }

    static void startTwice() throws InterruptedException {
        begin("同一个线程 start 两次（错误）");
        Thread thread = new QueryThread("桩1");
        thread.start();
        thread.join();
        try {
            // 做完了也不能再 start，要重新 new 一个
            thread.start();
        } catch (IllegalThreadStateException e) {
            System.out.println("  × 报错 " + e.getClass().getSimpleName());
        }
    }

    // ---------- 打印和等待 ----------

    static long start;

    static void begin(String title) {
        System.out.println((start == 0 ? "" : "\n") + "== " + title + " ==");
        start = System.currentTimeMillis();
    }

    static long used() { return System.currentTimeMillis() - start; }

    static void pause(int time) {
        try { Thread.sleep(time); } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }
}
